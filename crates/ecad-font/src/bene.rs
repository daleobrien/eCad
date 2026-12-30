//! Reads a FontoBene 1.0 font: a header in sections, then glyphs made of
//! polylines, whose pieces may bulge into arcs, and of other glyphs.

use std::collections::{HashMap, HashSet};

use anyhow::{bail, ensure, Context, Result};

/// A polyline's point, and the bulge of the piece leaving it, if it says.
pub type Point = (f64, f64, Option<f64>);

pub struct Glyph {
    pub letter: char,
    /// The glyphs it's drawn on top of.
    pub refs: Vec<char>,
    pub polylines: Vec<Vec<Point>>,
    /// The room after it, if it says.
    pub space: Option<f64>,
}

pub struct Font {
    /// What the header says, by section and key; a key can be there twice.
    headers: HashMap<(String, String), Vec<String>>,
    /// In the file's order.
    pub glyphs: Vec<Glyph>,
}

impl Font {
    /// Every value `key` has in the header's `[font]`.
    pub fn about(&self, key: &str) -> &[String] {
        let place = ("font".to_string(), key.to_string());
        self.headers.get(&place).map_or(&[], Vec::as_slice)
    }
}

pub fn parse(text: &str) -> Result<Font> {
    let mut font = Font {
        headers: HashMap::new(),
        glyphs: Vec::new(),
    };
    let mut section = None;
    let mut in_glyphs = false;
    let mut seen = HashSet::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let read = if line == "---" && !in_glyphs {
            in_glyphs = true;
            Ok(())
        } else if in_glyphs {
            glyph_line(line, &mut font.glyphs, &mut seen)
        } else {
            header_line(line, &mut section, &mut font.headers)
        };
        read.with_context(|| format!("line {}: {line}", index + 1))?;
    }
    ensure!(in_glyphs, "no '---' between the header and the glyphs");
    Ok(font)
}

fn header_line(
    line: &str,
    section: &mut Option<String>,
    headers: &mut HashMap<(String, String), Vec<String>>,
) -> Result<()> {
    if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        *section = Some(name.trim().to_lowercase());
        return Ok(());
    }
    let section = section.clone().context("it's in no section")?;
    let (key, value) = line.split_once('=').context("expected a header entry")?;
    let values = headers.entry((section, key.trim().to_string()));
    values.or_default().push(value.trim().to_string());
    Ok(())
}

fn glyph_line(line: &str, glyphs: &mut Vec<Glyph>, seen: &mut HashSet<char>) -> Result<()> {
    if let Some((code, _)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
        let letter = letter(code)?;
        ensure!(seen.insert(letter), "that glyph is there twice");
        glyphs.push(Glyph {
            letter,
            refs: Vec::new(),
            polylines: Vec::new(),
            space: None,
        });
        return Ok(());
    }
    let glyph = glyphs.last_mut().context("it's before the first glyph")?;
    if let Some(code) = line.strip_prefix('@') {
        glyph.refs.push(letter(code.trim())?);
    } else if let Some(space) = line.strip_prefix('~') {
        ensure!(glyph.space.is_none(), "the glyph's room is there twice");
        glyph.space = Some(number(space.trim())?);
    } else {
        let points = line.split(';').map(point).collect::<Result<_>>()?;
        glyph.polylines.push(points);
    }
    Ok(())
}

fn letter(code: &str) -> Result<char> {
    let hex = code.bytes().all(|b| b.is_ascii_hexdigit());
    ensure!(
        hex && (4..=6).contains(&code.len()),
        "{code:?} isn't a character's code"
    );
    char::from_u32(u32::from_str_radix(code, 16)?).context("there's no such character")
}

fn point(text: &str) -> Result<Point> {
    let numbers = text.split(',').map(number).collect::<Result<Vec<f64>>>()?;
    match numbers[..] {
        [x, y] => Ok((x, y, None)),
        [x, y, bulge] => {
            ensure!((-9.0..=9.0).contains(&bulge), "a bulge is from -9 to 9");
            Ok((x, y, Some(bulge)))
        }
        _ => bail!("{text:?} isn't a point"),
    }
}

/// A plain number: no exponents, nor the words Rust takes too.
fn number(text: &str) -> Result<f64> {
    let plain = |b: u8| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-');
    ensure!(text.bytes().all(plain), "{text:?} isn't a number");
    text.parse()
        .with_context(|| format!("{text:?} isn't a number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "[format]\nformat = FontoBene\n[font]\nauthor = A\nauthor = B\n---\n";

    #[test]
    fn a_font_is_read_and_a_wrong_line_is_named() {
        let text = format!("# note\n{HEAD}[0041] A\n0,0;.5,9,-4.5\n~1.8\n[00C1]\n@0041\n");
        let font = parse(&text).unwrap();
        assert_eq!(font.about("author"), ["A", "B"]);
        assert!(font.about("format").is_empty());
        let [a, accented] = &font.glyphs[..] else {
            panic!("two glyphs");
        };
        assert_eq!((a.letter, a.space), ('A', Some(1.8)));
        assert_eq!(a.polylines, [[(0.0, 0.0, None), (0.5, 9.0, Some(-4.5))]]);
        assert_eq!((accented.letter, &accented.refs[..]), ('Á', &['A'][..]));

        for wrong in [
            "0,0",
            "[0041]\n0",
            "[0041]\n0,1e3",
            "[0041]\n0,0,9.5",
            "[D800]",
            "[41]",
            "[0041]\n[0041]",
            "[0041]\n~1\n~2",
        ] {
            let error = parse(&format!("{HEAD}{wrong}")).err().expect(wrong);
            assert!(error.to_string().starts_with("line "), "{error}");
        }
        assert!(parse("[font]\n").is_err());
    }
}
