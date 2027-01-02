//! The `export` command: the same files the app's Export menu writes, made
//! by the same core calls, written into a folder under the roots or given
//! back in the reply (a PDF as base64).

use ecad_core::fsutil::write_atomic;
use ecad_core::{gerber, kicad, step, Bom, Netlist, Pdf, Svg};

use crate::command::{ExportArgs, ExportKind};
use crate::error::{ApiError, ApiResult};
use crate::paths::Roots;
use crate::reply::{Exported, ExportedFile};
use crate::session::Session;

/// A file's contents before it's written or sent.
enum Content {
    Text(String),
    Bytes(Vec<u8>),
}

pub(crate) fn export(
    session: &mut Session,
    roots: &Roots,
    args: &ExportArgs,
) -> ApiResult<Exported> {
    // The folder first, so a bad one is refused before any work.
    let folder = match &args.to {
        Some(to) => {
            let folder = roots.resolve(to, true)?;
            if !folder.is_dir() {
                return Err(ApiError::bad_argument(format!("{to} isn't a folder")));
            }
            Some(folder)
        }
        None => None,
    };
    if args.page.is_some() && args.kind != ExportKind::Svg {
        return Err(ApiError::bad_argument("`page` is for an svg export"));
    }
    if args.files.is_some() && args.kind != ExportKind::Manufacturing {
        return Err(ApiError::bad_argument(
            "`files` is for a manufacturing export",
        ));
    }
    let name = match &args.name {
        Some(name) => plain_name(name)?.to_string(),
        None => session.name.clone(),
    };
    let drawing = session.drawing.clone();
    let mut notes = Vec::new();
    let files: Vec<(String, Content)> = match args.kind {
        ExportKind::Manufacturing => {
            let footprints = session.found_footprints();
            let output = gerber::manufacturing(&drawing, &footprints, &name)
                .ok_or_else(|| ApiError::not_found("the drawing has no board"))?;
            notes = output.notes;
            let mut files = output.files;
            if let Some(wanted) = &args.files {
                let unknown: Vec<&String> = wanted
                    .iter()
                    .filter(|w| !files.iter().any(|(n, _)| n == *w))
                    .collect();
                if !unknown.is_empty() {
                    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
                    return Err(ApiError::bad_argument(format!(
                        "no file {} (there are {})",
                        join(&unknown),
                        names.join(", ")
                    )));
                }
                files.retain(|(n, _)| wanted.contains(n));
            }
            files
                .into_iter()
                .map(|(n, text)| (n, Content::Text(text)))
                .collect()
        }
        ExportKind::Pdf => vec![(
            format!("{name}.pdf"),
            Content::Bytes(Pdf::drawing(&drawing)),
        )],
        ExportKind::Svg => {
            let page = args.page.unwrap_or(0);
            let svg = Svg::drawing_page(&drawing, page)
                .ok_or_else(|| ApiError::not_found(format!("no page {page}")))?;
            vec![(format!("{name}.svg"), Content::Text(svg))]
        }
        ExportKind::Bom => vec![(format!("{name}.csv"), Content::Text(Bom::csv(&drawing)))],
        ExportKind::Netlist => {
            let text = Netlist::new(&drawing).kicad_netlist(&drawing, &name);
            vec![(format!("{name}.net"), Content::Text(text))]
        }
        ExportKind::Step => {
            let footprints = session.found_footprints();
            let made = step::board(&drawing, &footprints, &name)
                .map_err(|e| ApiError::not_found(format!("{e:#}")))?;
            notes = made.notes;
            vec![(format!("{name}.step"), Content::Text(made.text))]
        }
        ExportKind::KicadBoard => {
            let footprints = session.found_footprints();
            let made = kicad::export_board(&drawing, &footprints)
                .map_err(|e| ApiError::not_found(format!("{e:#}")))?;
            notes = made.notes;
            vec![
                (format!("{name}.kicad_pcb"), Content::Text(made.text)),
                (format!("{name}.kicad_pro"), Content::Text(made.project)),
            ]
        }
    };
    // Where each goes, all looked at before any is written. Each is checked
    // to be under a root itself: it may be a link out of the folder.
    let mut places = Vec::new();
    if let Some(folder) = &folder {
        for (file, _) in &files {
            let place = roots.resolve(&folder.join(file).display().to_string(), false)?;
            if !args.overwrite && place.exists() {
                return Err(ApiError::conflict(format!(
                    "there's a file at {} already: pass `overwrite` to replace it",
                    roots.show(&place)
                )));
            }
            places.push(place);
        }
    }
    let mut places = places.into_iter();
    let mut out = Vec::new();
    for (file, content) in files {
        let bytes = match &content {
            Content::Text(text) => text.len(),
            Content::Bytes(bytes) => bytes.len(),
        };
        let mut row = ExportedFile {
            name: file.clone(),
            bytes,
            written: None,
            text: None,
            base64: None,
        };
        match places.next() {
            Some(path) => {
                let data: &[u8] = match &content {
                    Content::Text(text) => text.as_bytes(),
                    Content::Bytes(bytes) => bytes,
                };
                write_atomic(&path, data)
                    .map_err(|e| ApiError::failed(format!("could not write {file}: {e}")))?;
                row.written = Some(roots.show(&path));
            }
            None => match content {
                Content::Text(text) => row.text = Some(text),
                Content::Bytes(bytes) => row.base64 = Some(base64(&bytes)),
            },
        }
        out.push(row);
    }
    Ok(Exported { files: out, notes })
}

/// `name` if it can start a file's name: one with a folder in it could put
/// the files outside the one asked for.
fn plain_name(name: &str) -> ApiResult<&str> {
    let bad = |c: char| matches!(c, '/' | '\\') || c.is_control();
    if name.trim().is_empty() || name.contains(bad) {
        return Err(ApiError::bad_argument(
            "`name` is what the files are named after, with no folder in it: use `to` for that",
        ));
    }
    Ok(name)
}

fn join(names: &[&String]) -> String {
    names
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Standard base64, padded.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_pads_as_the_standard_does() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
