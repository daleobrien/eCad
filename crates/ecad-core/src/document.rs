//! Reading and writing eCad files.
//!
//! Every file is a small versioned envelope around the data:
//!
//! ```json
//! {"format": "ecad.drawing", "version": 2, "body": { ... }}
//! ```
//!
//! gzip-compressed. The loader also accepts a bare body (no envelope) so hand
//! written or pre-converter files still open.

use std::path::Path;

use anyhow::Result;
use serde::{de::DeserializeOwned, Serialize};

use crate::board::Footprint;
use crate::gzip;
use crate::model::{Drawing, Part};

pub const FORMAT_DRAWING: &str = "ecad.drawing";
pub const FORMAT_PART: &str = "ecad.part";
pub const FORMAT_FOOTPRINT: &str = "ecad.footprint";
pub const FORMAT_VERSION: u32 = 2;

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let raw = gzip::unwrap(bytes)?;
    let value: serde_json::Value = serde_json::from_slice(&raw)?;
    let body = value.get("body").cloned().unwrap_or(value);
    Ok(serde_json::from_value(body)?)
}

fn encode<T: Serialize>(value: &T, format: &str) -> Result<Vec<u8>> {
    let envelope = serde_json::json!({
        "format": format,
        "version": FORMAT_VERSION,
        "body": value,
    });
    let raw = serde_json::to_vec(&envelope)?;
    Ok(gzip::compress(&raw)?)
}

// MARK: - Drawings

pub fn read_drawing(bytes: &[u8]) -> Result<Drawing> {
    decode(bytes)
}

pub fn write_drawing(drawing: &Drawing) -> Result<Vec<u8>> {
    encode(drawing, FORMAT_DRAWING)
}

pub fn load_drawing(path: impl AsRef<Path>) -> Result<Drawing> {
    read_drawing(&std::fs::read(path)?)
}

pub fn save_drawing(drawing: &Drawing, path: impl AsRef<Path>) -> Result<()> {
    std::fs::write(path, write_drawing(drawing)?)?;
    Ok(())
}

// MARK: - Parts

pub fn read_part(bytes: &[u8]) -> Result<Part> {
    decode(bytes)
}

pub fn write_part(part: &Part) -> Result<Vec<u8>> {
    encode(part, FORMAT_PART)
}

pub fn load_part(path: impl AsRef<Path>) -> Result<Part> {
    read_part(&std::fs::read(path)?)
}

pub fn save_part(part: &Part, path: impl AsRef<Path>) -> Result<()> {
    std::fs::write(path, write_part(part)?)?;
    Ok(())
}

// MARK: - Footprints

pub fn read_footprint(bytes: &[u8]) -> Result<Footprint> {
    decode(bytes)
}

pub fn write_footprint(footprint: &Footprint) -> Result<Vec<u8>> {
    encode(footprint, FORMAT_FOOTPRINT)
}

pub fn load_footprint(path: impl AsRef<Path>) -> Result<Footprint> {
    read_footprint(&std::fs::read(path)?)
}

pub fn save_footprint(footprint: &Footprint, path: impl AsRef<Path>) -> Result<()> {
    std::fs::write(path, write_footprint(footprint)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;
    use crate::model::{Page, PartInfo, Primitive, PrimitiveKind};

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
            }],
            ..Drawing::default()
        };
        let bytes = write_drawing(&drawing).unwrap();
        assert!(gzip::is_gzip(&bytes));
        let back = read_drawing(&bytes).unwrap();
        assert_eq!(back, drawing);
    }

    #[test]
    fn a_bare_body_still_opens() {
        let json = br#"{"sheet_size":[420,297],"pages":[{"name":"Page 1","parts":[]}]}"#;
        let drawing = read_drawing(json).unwrap();
        assert_eq!(drawing.pages.len(), 1);
        assert!(drawing.title_block.is_none());
        assert!(drawing.pages[0].board.is_none());
    }
}
