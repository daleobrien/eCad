//! Reading and writing eCad files.
//!
//! Every file is a small versioned envelope around the data:
//!
//! ```json
//! {"format": "ecad.drawing", "version": 2, "body": { ... }}
//! ```
//!
//! gzip-compressed. Each kind of file has its own current version, so they can
//! change independently. On load, a file that is **older** than the current
//! version is migrated up (see [`migrate`]); a file that is **newer** is
//! refused with a message, so an old app never silently mangles a new file.
//!
//! Alongside the version, the envelope carries a **revision**: additive
//! changes (new fields with defaults) count up the revision, not the version,
//! and need no migration. A file from a newer revision still opens (see
//! [`load_drawing_noted`]): fields this app doesn't know are kept on the
//! data they came with ([`crate::model::Extra`]) and written back as they
//! were, so an older app never drops what a newer one saved.
//!
//! A bare body (no envelope) still opens: its version comes from an in-body
//! `"version"` key (the old Swift files carried `version: 1`), or is assumed
//! current. The old Swift format used camelCase keys, so version 1 is upgraded
//! by snake-casing the keys (the same change the one-off converter made).

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

use crate::board::Footprint;
use crate::disk;
use crate::file_mark::FileMark;
use crate::fsutil;
use crate::gzip;
use crate::model::{Drawing, Part};

pub const FORMAT_DRAWING: &str = "ecad.drawing";
pub const FORMAT_PART: &str = "ecad.part";
pub const FORMAT_FOOTPRINT: &str = "ecad.footprint";

/// Current on-disk version of each file kind. Bump one when its shape changes,
/// and add the matching step to [`migrate`].
pub const DRAWING_VERSION: u32 = 3;
pub const PART_VERSION: u32 = 2;
pub const FOOTPRINT_VERSION: u32 = 3;

/// Current revision of each file kind: the additive changes since its
/// version, listed in `docs/file-formats.md`. Bump one when a kind gains
/// fields an older app wouldn't show.
pub const DRAWING_REVISION: u32 = 14;
pub const PART_REVISION: u32 = 5;
pub const FOOTPRINT_REVISION: u32 = 3;

/// The version and format found in a file, without decoding the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub format: Option<String>,
    pub version: u32,
    /// 0 for files from before revisions were written.
    pub revision: u32,
}

/// Read a file's format and version without decoding the body.
pub fn inspect(bytes: &[u8]) -> Result<FileInfo> {
    let raw = gzip::unwrap(bytes)?;
    let value: Value = serde_json::from_slice(&raw)?;
    let (format, version) = envelope(&value, 0);
    let revision = value
        .get("revision")
        .and_then(Value::as_u64)
        .map_or(0, |r| r as u32);
    Ok(FileInfo {
        format,
        version,
        revision,
    })
}

/// A note for a file from a newer revision than `current` of the
/// `version` this app writes: it opens, and what this app doesn't know is
/// kept, but doesn't show. (An older version's revisions count apart.)
fn newer_note(bytes: &[u8], version: u32, current: u32) -> Option<String> {
    let info = inspect(bytes).ok()?;
    (info.version == version && info.revision > current).then(|| {
        format!(
            "made by a newer eCad (revision {}; this one knows up to {current}): \
             what this app doesn't know is kept when saving, but doesn't show",
            info.revision
        )
    })
}

/// Split a decoded JSON value into (format, version, body).
fn envelope(value: &Value, default_version: u32) -> (Option<String>, u32) {
    if let Value::Object(map) = value {
        if let Some(Value::String(format)) = map.get("format") {
            if let Some(version) = map.get("version").and_then(Value::as_u64) {
                return (Some(format.clone()), version as u32);
            }
        }
    }
    // Legacy / bare body: the old files carried a `version` key in the body.
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(default_version);
    (None, version)
}

fn decode<T: DeserializeOwned>(bytes: &[u8], format: &str, current: u32) -> Result<T> {
    Ok(serde_json::from_value(decode_value(
        bytes, format, current,
    )?)?)
}

/// Decode a file's body after checking and migrating its envelope, without
/// assuming the body's shape.
fn decode_value(bytes: &[u8], format: &str, current: u32) -> Result<Value> {
    let raw = gzip::unwrap(bytes)?;
    let value: Value = serde_json::from_slice(&raw)?;

    let (found_format, version) = envelope(&value, current);
    if let Some(found) = &found_format {
        if found != format {
            bail!("expected a {format} file, found {found}");
        }
    }
    if version > current {
        bail!(
            "this file is version {version}, newer than this app supports ({current}); \
             please update eCad"
        );
    }

    let mut body = if found_format.is_some() {
        value.get("body").cloned().unwrap_or(Value::Null)
    } else {
        // A bare body's version number isn't part of the data.
        let mut body = value;
        if let Value::Object(map) = &mut body {
            map.remove("version");
        }
        body
    };
    if version < current {
        migrate(format, version, current, &mut body)?;
    }
    Ok(body)
}

fn encode<T: Serialize>(value: &T, format: &str, version: u32, revision: u32) -> Result<Vec<u8>> {
    let envelope = serde_json::json!({
        "format": format,
        "version": version,
        "revision": revision,
        "body": value,
    });
    let raw = serde_json::to_vec(&envelope)?;
    gzip::compress(&raw)
}

/// Upgrade a `format` body from on-disk `from` to the current `to` version.
fn migrate(format: &str, from: u32, to: u32, body: &mut Value) -> Result<()> {
    let mut version = from;
    while version < to {
        match (format, version) {
            // v1 was the Swift camelCase format; v2 is snake_case keys.
            (_, 1) => snake_case_keys(body),
            // Footprints v3: the one silkscreen list became drawing on
            // layers, tagged with its layer and face.
            (FORMAT_FOOTPRINT, 2) => silk_to_graphics(body),
            // Drawings v3: copies may share a shape (`part_store`); a
            // version 2 drawing has every part's items, so nothing to do.
            (FORMAT_DRAWING, 2) => {}
            (_, other) => bail!("no way to upgrade a version {other} {format} file"),
        }
        version += 1;
    }
    Ok(())
}

/// A version 2 footprint's `silk` becomes front silkscreen in `graphics`.
fn silk_to_graphics(body: &mut Value) {
    let Value::Object(map) = body else {
        return;
    };
    let Some(Value::Array(silk)) = map.remove("silk") else {
        return;
    };
    let mut graphics: Vec<Value> = silk
        .into_iter()
        .map(|item| serde_json::json!({"layer": "silk", "item": item}))
        .collect();
    if let Some(Value::Array(existing)) = map.remove("graphics") {
        graphics.extend(existing);
    }
    map.insert("graphics".to_string(), Value::Array(graphics));
}

/// Recursively rename object keys from camelCase to snake_case. Idempotent.
fn snake_case_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let old = std::mem::take(map);
            for (key, mut child) in old {
                snake_case_keys(&mut child);
                map.insert(to_snake(&key), child);
            }
        }
        Value::Array(items) => {
            for item in items {
                snake_case_keys(item);
            }
        }
        _ => {}
    }
}

fn to_snake(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 2);
    for (i, ch) in key.char_indices() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

// MARK: - Drawings

pub fn read_drawing(bytes: &[u8]) -> Result<Drawing> {
    let mut body = decode_value(bytes, FORMAT_DRAWING, DRAWING_VERSION)?;
    crate::part_store::expand(&mut body)?;
    Ok(serde_json::from_value(body)?)
}

/// The drawing's body as saved: each shape copies share saved once
/// ([`crate::part_store::reduce`]).
fn drawing_body(drawing: &Drawing) -> Result<Value> {
    let mut body = serde_json::to_value(drawing)?;
    crate::part_store::reduce(drawing, &mut body)?;
    Ok(body)
}

pub fn write_drawing(drawing: &Drawing) -> Result<Vec<u8>> {
    encode(
        &drawing_body(drawing)?,
        FORMAT_DRAWING,
        DRAWING_VERSION,
        DRAWING_REVISION,
    )
}

pub fn load_drawing(path: impl AsRef<Path>) -> Result<Drawing> {
    read_drawing(&disk::read(path)?)
}

/// [`load_drawing`], with a note when the file is from a newer eCad.
pub fn load_drawing_noted(path: impl AsRef<Path>) -> Result<(Drawing, Option<String>)> {
    let bytes = disk::read(path)?;
    let drawing = read_drawing(&bytes)?;
    Ok((
        drawing,
        newer_note(&bytes, DRAWING_VERSION, DRAWING_REVISION),
    ))
}

pub fn save_drawing(drawing: &Drawing, path: impl AsRef<Path>) -> Result<()> {
    fsutil::write_atomic(path, write_drawing(drawing)?)?;
    Ok(())
}

/// The drawing in its text form ([`crate::text_form`]): the same envelope
/// and body, as readable, stable-ordered JSON, not compressed.
pub fn write_drawing_text(drawing: &Drawing) -> Result<Vec<u8>> {
    let envelope = serde_json::json!({
        "format": FORMAT_DRAWING,
        "version": DRAWING_VERSION,
        "revision": DRAWING_REVISION,
        "body": drawing_body(drawing)?,
    });
    Ok(crate::text_form::to_text(&envelope).into_bytes())
}

/// The drawing as a file has it: as text ([`write_drawing_text`]) or
/// compressed.
pub fn drawing_bytes(drawing: &Drawing, text: bool) -> Result<Vec<u8>> {
    if text {
        write_drawing_text(drawing)
    } else {
        write_drawing(drawing)
    }
}

/// Save the drawing, as text or compressed ([`drawing_bytes`]). What the
/// file now holds, to tell later whether something else changed it.
pub fn save_drawing_as(drawing: &Drawing, path: impl AsRef<Path>, text: bool) -> Result<FileMark> {
    save_bytes(&drawing_bytes(drawing, text)?, path)
}

/// [`save_drawing_as`], with the file's bytes ready.
pub fn save_bytes(bytes: &[u8], path: impl AsRef<Path>) -> Result<FileMark> {
    fsutil::write_atomic(path, bytes)?;
    Ok(FileMark::of(bytes))
}

/// Whether the file at `path` is in the text form (not compressed).
pub fn is_text_file(path: impl AsRef<Path>) -> bool {
    disk::read(path).is_ok_and(|bytes| bytes.len() >= 2 && !gzip::is_gzip(&bytes))
}

// MARK: - Parts

pub fn read_part(bytes: &[u8]) -> Result<Part> {
    // A part file holds an array of parts (as the Swift app stored them); take
    // the first. A single object is also accepted.
    let body = decode_value(bytes, FORMAT_PART, PART_VERSION)?;
    let body = match body {
        Value::Array(mut parts) => {
            if parts.is_empty() {
                bail!("part file contains no parts");
            }
            parts.remove(0)
        }
        other => other,
    };
    Ok(serde_json::from_value(body)?)
}

pub fn write_part(part: &Part) -> Result<Vec<u8>> {
    encode(&[part], FORMAT_PART, PART_VERSION, PART_REVISION)
}

pub fn load_part(path: impl AsRef<Path>) -> Result<Part> {
    read_part(&disk::read(path)?)
}

pub fn save_part(part: &Part, path: impl AsRef<Path>) -> Result<()> {
    fsutil::write_atomic(path, write_part(part)?)?;
    Ok(())
}

// MARK: - Footprints

pub fn read_footprint(bytes: &[u8]) -> Result<Footprint> {
    decode(bytes, FORMAT_FOOTPRINT, FOOTPRINT_VERSION)
}

pub fn write_footprint(footprint: &Footprint) -> Result<Vec<u8>> {
    encode(
        footprint,
        FORMAT_FOOTPRINT,
        FOOTPRINT_VERSION,
        FOOTPRINT_REVISION,
    )
}

pub fn load_footprint(path: impl AsRef<Path>) -> Result<Footprint> {
    read_footprint(&disk::read(path)?)
}

pub fn save_footprint(footprint: &Footprint, path: impl AsRef<Path>) -> Result<()> {
    fsutil::write_atomic(path, write_footprint(footprint)?)?;
    Ok(())
}

/// What [`upgrade_library`] did.
#[derive(Default, Debug)]
pub struct UpgradeReport {
    /// Part files re-saved.
    pub parts: usize,
    /// Footprint files re-saved.
    pub footprints: usize,
    /// Drawing files re-saved.
    pub drawings: usize,
    /// Files whose bytes actually changed.
    pub changed: usize,
    pub failed: Vec<(PathBuf, String)>,
}

impl UpgradeReport {
    pub fn total(&self) -> usize {
        self.parts + self.footprints + self.drawings
    }
}

/// Re-save every `.ecad`, `.ecadpart` and `.ecadfoot` beneath `root` in the
/// current format and version. Files already on the current version are
/// rewritten unchanged; older or bare files are migrated as they are read.
pub fn upgrade_library(root: &Path) -> Result<UpgradeReport> {
    if !disk::is_dir(root) {
        bail!("{} is not a folder", root.display());
    }
    let mut report = UpgradeReport::default();
    upgrade_dir(root, &mut report);
    Ok(report)
}

enum Kind {
    Part,
    Footprint,
    Drawing,
}

fn upgrade_dir(dir: &Path, report: &mut UpgradeReport) {
    let Ok(paths) = disk::list(dir) else {
        return;
    };
    for path in paths {
        if disk::is_dir(&path) {
            upgrade_dir(&path, report);
            continue;
        }
        match path.extension().and_then(|e| e.to_str()) {
            Some("ecad") => re_save(&path, Kind::Drawing, report),
            Some("ecadpart") => re_save(&path, Kind::Part, report),
            Some("ecadfoot") => re_save(&path, Kind::Footprint, report),
            _ => {}
        }
    }
}

fn re_save(path: &Path, kind: Kind, report: &mut UpgradeReport) {
    let bytes = match disk::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            report.failed.push((path.to_path_buf(), error.to_string()));
            return;
        }
    };
    let upgraded = match kind {
        Kind::Part => read_part(&bytes).and_then(|part| write_part(&part)),
        Kind::Footprint => read_footprint(&bytes).and_then(|footprint| write_footprint(&footprint)),
        Kind::Drawing => read_drawing(&bytes).and_then(|drawing| write_drawing(&drawing)),
    };
    let out = match upgraded {
        Ok(out) => out,
        Err(error) => {
            report
                .failed
                .push((path.to_path_buf(), format!("{error:#}")));
            return;
        }
    };
    let changed = out != bytes;
    if let Err(error) = fsutil::write_atomic(path, &out) {
        report.failed.push((path.to_path_buf(), error.to_string()));
        return;
    }
    match kind {
        Kind::Part => report.parts += 1,
        Kind::Footprint => report.footprints += 1,
        Kind::Drawing => report.drawings += 1,
    }
    if changed {
        report.changed += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;
    use crate::model::{
        InspectorTab, Page, PageView, PartInfo, Primitive, PrimitiveKind, ViewState,
    };
    use uuid::Uuid;

    #[test]
    fn drawing_round_trips_through_the_envelope() {
        let mut part = Part::new(
            vec![Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)])],
            Some(PartInfo {
                prefix: "U".into(),
                index: Some(1),
                ..PartInfo::default()
            }),
        );
        part.sync_labels();
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![part],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let bytes = write_drawing(&drawing).unwrap();
        assert!(gzip::is_gzip(&bytes));
        let back = read_drawing(&bytes).unwrap();
        assert_eq!(back, drawing);

        let info = inspect(&bytes).unwrap();
        assert_eq!(info.format.as_deref(), Some(FORMAT_DRAWING));
        assert_eq!(info.version, DRAWING_VERSION);
    }

    #[test]
    fn a_bare_body_still_opens() {
        let json = br#"{"sheet_size":[420,297],"pages":[{"name":"Page 1","parts":[]}]}"#;
        let drawing = read_drawing(json).unwrap();
        assert_eq!(drawing.pages.len(), 1);
        assert!(drawing.title_block.is_none());
        assert!(drawing.pages[0].board.is_none());
    }

    #[test]
    fn a_newer_version_is_refused() {
        let json = br#"{"format":"ecad.drawing","version":999,"body":{"pages":[]}}"#;
        let error = read_drawing(json).unwrap_err().to_string();
        assert!(error.contains("newer"), "message was: {error}");
    }

    #[test]
    fn a_drawing_without_a_view_opens_with_no_view() {
        // Older drawings simply have no `view` key; the field defaults to none.
        let json =
            br#"{"format":"ecad.drawing","version":2,"body":{"pages":[{"name":"1","parts":[]}]}}"#;
        let drawing = read_drawing(json).unwrap();
        assert!(drawing.view.is_none());
        assert_eq!(drawing.pages.len(), 1);
    }

    #[test]
    fn the_saved_view_round_trips() {
        use crate::footprint::FootprintLayer;
        use crate::layer_view::{BoardLayer, LayerMode};
        let mut drawing = Drawing::new_drawing();
        drawing.view = Some(ViewState {
            page: 0,
            centre: [120.0, 80.0],
            zoom: 2.5,
            show_library: true,
            show_inspector: false,
            inspector_tab: InspectorTab::Board,
            activity: Some("route".into()),
            library_list: crate::model::LibraryList::Footprints,
            library_collapsed: vec!["Connectors".into()],
            selection: vec![Uuid::nil()],
            pages: vec![PageView {
                centre: [120.0, 80.0],
                zoom: 2.5,
            }],
            board_layers: Vec::new(),
            hidden_layers: Some(vec![BoardLayer::Back(FootprintLayer::Silk)]),
            layer_mode: LayerMode::Dim,
            layer_grey: true,
            board: crate::model::BoardShow {
                congestion: true,
                pour_shade: crate::model::PourShade::Solid,
                ..Default::default()
            },
            cards: crate::model::Cards {
                connections: false,
                ..Default::default()
            },
        });

        let bytes = write_drawing(&drawing).unwrap();
        assert_eq!(read_drawing(&bytes).unwrap(), drawing);

        let info = inspect(&bytes).unwrap();
        assert_eq!(info.version, DRAWING_VERSION);

        // The view lives in the body, not in the envelope.
        let raw = gzip::unwrap(&bytes).unwrap();
        let value: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(value["body"]["view"]["inspector_tab"], "board");
        assert_eq!(value["body"]["view"]["zoom"], 2.5);
        assert_eq!(value["body"]["view"]["library_collapsed"][0], "Connectors");
    }

    #[test]
    fn a_drawing_without_a_view_omits_it() {
        let bytes = write_drawing(&Drawing::new_drawing()).unwrap();
        let raw = gzip::unwrap(&bytes).unwrap();
        let value: Value = serde_json::from_slice(&raw).unwrap();
        assert!(value["body"].get("view").is_none());
    }

    #[test]
    fn the_wrong_format_is_refused() {
        let json = br#"{"format":"ecad.part","version":2,"body":{"items":[]}}"#;
        let error = read_drawing(json).unwrap_err().to_string();
        assert!(error.contains("ecad.drawing"), "message was: {error}");
    }

    #[test]
    fn a_version_two_footprints_silk_moves_onto_the_silk_layer() {
        let old = serde_json::json!({
            "format": FORMAT_FOOTPRINT,
            "version": 2,
            "body": {
                "name": "0603",
                "pads": [],
                "silk": [{"kind": "line", "points": [[0, 0], [1, 0]]}],
            },
        });
        let bytes = gzip::compress(&serde_json::to_vec(&old).unwrap()).unwrap();
        let footprint = read_footprint(&bytes).unwrap();
        assert_eq!(footprint.name, "0603");
        assert_eq!(footprint.silk().count(), 1);
        assert_eq!(
            inspect(&write_footprint(&footprint).unwrap())
                .unwrap()
                .version,
            FOOTPRINT_VERSION
        );
    }

    #[test]
    fn version_one_camel_case_keys_migrate() {
        // The old Swift format: camelCase keys and an in-body `version`.
        let json =
            br#"{"version":1,"sheetSize":[120,80],"titleBlock":null,"pages":[{"name":"1","parts":[]}]}"#;
        let drawing = read_drawing(json).unwrap();
        assert_eq!(drawing.sheet_size, crate::model::Size(120.0, 80.0));
        assert_eq!(drawing.pages.len(), 1);
    }

    #[test]
    fn snake_case_conversion_handles_lists_and_values() {
        let mut value = serde_json::json!({
            "lineWidth": 0.5,
            "items": [{ "roundRect": 1, "nestedKey": [ {"innerKey": 2} ] }],
            "kind": "netLabel"
        });
        snake_case_keys(&mut value);
        assert_eq!(value["line_width"], 0.5);
        assert_eq!(value["items"][0]["round_rect"], 1);
        assert_eq!(value["items"][0]["nested_key"][0]["inner_key"], 2);
        // String values are left alone.
        assert_eq!(value["kind"], "netLabel");
    }

    #[test]
    fn upgrade_library_resaves_and_upgrades() {
        let dir = std::env::temp_dir().join(format!("ecad_upgrade_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let part = Part::new(Vec::new(), None);
        std::fs::write(dir.join("current.ecadpart"), write_part(&part).unwrap()).unwrap();

        // A bare (unversioned) copy of the same part.
        let bytes = write_part(&part).unwrap();
        let raw = gzip::unwrap(&bytes).unwrap();
        let value: Value = serde_json::from_slice(&raw).unwrap();
        let bare = serde_json::to_vec(&value["body"]).unwrap();
        std::fs::write(dir.join("bare.ecadpart"), &bare).unwrap();

        // An old (v1 camelCase) drawing.
        std::fs::write(
            dir.join("old.ecad"),
            br#"{"version":1,"sheetSize":[100,50],"pages":[]}"#,
        )
        .unwrap();

        let report = upgrade_library(&dir).unwrap();
        assert_eq!(report.parts, 2);
        assert_eq!(report.drawings, 1);
        assert!(report.failed.is_empty());

        // The old drawing is now a current envelope.
        let drawing_info = inspect(&std::fs::read(dir.join("old.ecad")).unwrap()).unwrap();
        assert_eq!(drawing_info.format.as_deref(), Some(FORMAT_DRAWING));
        assert_eq!(drawing_info.version, DRAWING_VERSION);

        // The bare file is now a proper versioned envelope.
        let info = inspect(&std::fs::read(dir.join("bare.ecadpart")).unwrap()).unwrap();
        assert_eq!(info.format.as_deref(), Some(FORMAT_PART));
        assert_eq!(info.version, PART_VERSION);

        // A second pass changes nothing.
        let again = upgrade_library(&dir).unwrap();
        assert_eq!(again.changed, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn part_array_round_trips() {
        let part = Part::new(Vec::new(), None);
        let bytes = write_part(&part).unwrap();
        let raw = gzip::unwrap(&bytes).unwrap();
        let value: Value = serde_json::from_slice(&raw).unwrap();
        assert!(value["body"].is_array());
        assert_eq!(read_part(&bytes).unwrap(), part);
    }

    #[test]
    fn a_multi_unit_part_round_trips() {
        use crate::model::{PartInfo, UnitDrawing};

        let pin = |number| {
            let mut pin = crate::model::Primitive::new(
                crate::model::PrimitiveKind::Pin,
                vec![crate::geometry::Pt::new(0.0, 0.0)],
            );
            pin.number = number;
            pin
        };
        let mut part = Part::new(
            vec![pin(1)],
            Some(PartInfo {
                prefix: "U".into(),
                name: "Dual".into(),
                ..PartInfo::default()
            }),
        );
        part.units = vec![
            UnitDrawing {
                name: "A".into(),
                items: vec![pin(1)],
            },
            UnitDrawing {
                name: "B".into(),
                items: vec![pin(2)],
            },
        ];
        let bytes = write_part(&part).unwrap();
        let back = read_part(&bytes).unwrap();
        assert_eq!(back, part);
        assert_eq!(back.unit_count(), 2);
        assert_eq!(back.unit_name(2), "B");
    }
}
