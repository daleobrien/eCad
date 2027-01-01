//! A text DXF's lines in twos: a code that says what the value under it is.

use anyhow::{bail, Result};

/// A code and its value.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tag {
    pub code: i32,
    pub text: String,
}

impl Tag {
    pub fn number(&self) -> Option<f64> {
        self.text.parse().ok().filter(|v: &f64| v.is_finite())
    }
}

/// The codes and values of `bytes`.
pub(super) fn read(bytes: &[u8]) -> Result<Vec<Tag>> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        bail!("It's a binary DXF; save it from your CAD as a text (ASCII) one");
    }
    if bytes.starts_with(b"AC10") {
        bail!("It's a DWG; save it from your CAD as a DXF");
    }
    // Names may be in any old encoding; the rest is plain.
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let mut tags = Vec::new();
    while let Some(code) = lines.next() {
        let code = code.trim();
        // A blank line at the end, as some leave.
        if code.is_empty() && tags.last().is_some_and(|t: &Tag| t.text == "EOF") {
            break;
        }
        let (Ok(code), Some(value)) = (code.parse::<i32>(), lines.next()) else {
            bail!(
                "It isn't a DXF, or is damaged (line {})",
                tags.len() * 2 + 1
            );
        };
        tags.push(Tag {
            code,
            text: value.trim().to_string(),
        });
    }
    if !tags.iter().any(|t| t.code == 0 && t.text == "SECTION") {
        bail!("It isn't a DXF: it has no sections");
    }
    Ok(tags)
}
