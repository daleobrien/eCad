//! The example boards' list (`index.json` in the ecad-examples repo): what
//! each is, and where its files are. `ecad-examples` writes it; the app
//! reads it from the web, so nothing in it is trusted: an entry that isn't
//! right, or names a file anywhere but below the list, is left out.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::document::{DRAWING_REVISION, DRAWING_VERSION};

/// The list's name, in the folder with the examples'.
pub const INDEX: &str = "index.json";
/// The version of the list. A new one is only for what an older eCad would
/// read wrongly: fields it doesn't know are passed over.
pub const INDEX_VERSION: u32 = 1;
/// The most examples taken from a list.
const MOST: usize = 500;

/// One example.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// Its folder's name.
    pub id: String,
    pub title: String,
    /// A sentence on what it is and what it shows.
    pub summary: String,
    /// The heading it's listed under ("Home and Wi-Fi").
    pub group: String,
    /// Other words it's found by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Whether one has been made and works.
    #[serde(default)]
    pub built: bool,
    /// The drawing and its picture (SVG), from the list's folder.
    pub file: String,
    pub picture: String,
    /// The drawing's format.
    pub version: u32,
    pub revision: u32,
}

/// The list, as it's written.
#[derive(Debug, Serialize)]
struct Written<'a> {
    version: u32,
    examples: &'a [Example],
}

/// The list, before its examples are looked at.
#[derive(Deserialize)]
struct Read {
    version: u32,
    examples: Vec<serde_json::Value>,
}

impl Example {
    /// Whether this eCad knows all that's in its drawing.
    pub fn opens_here(&self) -> bool {
        (self.version, self.revision) <= (DRAWING_VERSION, DRAWING_REVISION)
    }

    /// Whether every word of `query` is in it somewhere, ignoring case.
    pub fn matches(&self, query: &str) -> bool {
        let all = [
            &self.title,
            &self.summary,
            &self.group,
            &self.tags.join(" "),
        ]
        .map(|text| text.to_lowercase())
        .join("\n");
        let query = query.to_lowercase();
        query.split_whitespace().all(|word| all.contains(word))
    }

    fn is_right(&self) -> bool {
        let named = [&self.id, &self.title, &self.group];
        named.iter().all(|text| !text.trim().is_empty())
            && is_below(&self.file)
            && self.file.ends_with(".ecad")
            && is_below(&self.picture)
            && self.picture.ends_with(".svg")
    }
}

/// Whether `path` is a plain one to a file below the list: as it's put on
/// the end of an address, nothing in it may mean anything there.
fn is_below(path: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    path.split('/')
        .all(|part| !part.is_empty() && !part.starts_with('.') && part.chars().all(plain))
}

/// The examples in `bytes`, in the list's order.
pub fn read_index(bytes: &[u8]) -> Result<Vec<Example>> {
    let read: Read = serde_json::from_slice(bytes)?;
    if read.version > INDEX_VERSION {
        bail!("the list of examples needs a newer eCad");
    }
    let mut examples: Vec<Example> = Vec::new();
    for value in read.examples.into_iter().take(MOST) {
        let Ok(example) = serde_json::from_value::<Example>(value) else {
            continue;
        };
        if example.is_right() && examples.iter().all(|e| e.id != example.id) {
            examples.push(example);
        }
    }
    Ok(examples)
}

/// The list of `examples`, as it's saved.
pub fn write_index(examples: &[Example]) -> Result<String> {
    let list = Written {
        version: INDEX_VERSION,
        examples,
    };
    Ok(serde_json::to_string_pretty(&list)? + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(id: &str) -> Example {
        Example {
            id: id.into(),
            title: "555 Blinker".into(),
            summary: "A light that blinks.".into(),
            group: "First boards".into(),
            tags: vec!["timer".into()],
            built: false,
            file: format!("{id}/{id}.ecad"),
            picture: format!("{id}/{id}.svg"),
            version: DRAWING_VERSION,
            revision: DRAWING_REVISION,
        }
    }

    #[test]
    fn a_list_reads_as_written() {
        let examples = [example("a"), example("b")];
        let text = write_index(&examples).unwrap();
        assert_eq!(read_index(text.as_bytes()).unwrap(), examples);
    }

    #[test]
    fn a_file_must_be_below_the_list() {
        for file in [
            "../a.ecad",
            "/a.ecad",
            "a//b.ecad",
            "https://example.com/a.ecad",
            "a/%2e%2e/b.ecad",
            "a/b.ecad?x=.ecad",
            "a\\b.ecad",
            "a/b.txt",
            "",
        ] {
            let bad = Example {
                file: file.into(),
                ..example("a")
            };
            let text = write_index(&[bad, example("b")]).unwrap();
            let read = read_index(text.as_bytes()).unwrap();
            assert_eq!(read, [example("b")], "{file}");
        }
    }

    #[test]
    fn one_entry_that_is_wrong_leaves_the_rest() {
        let text = write_index(&[example("a"), example("a")]).unwrap();
        let text = text.replacen("[", "[{\"id\": 3}, ", 1);
        assert_eq!(read_index(text.as_bytes()).unwrap(), [example("a")]);
    }

    #[test]
    fn a_list_from_a_newer_ecad_is_refused_but_new_fields_are_not() {
        assert!(read_index(br#"{"version": 2, "examples": []}"#).is_err());
        let text = write_index(&[example("a")]).unwrap();
        let text = text.replace("\"built\"", "\"new\": 1, \"built\"");
        assert_eq!(read_index(text.as_bytes()).unwrap().len(), 1);
    }

    #[test]
    fn it_says_when_a_drawing_is_too_new() {
        let mut one = example("a");
        assert!(one.opens_here());
        one.revision += 1;
        assert!(!one.opens_here());
    }

    #[test]
    fn it_is_found_by_any_of_its_words() {
        let one = example("a");
        assert!(one.matches("") && one.matches("TIMER blink") && one.matches("first"));
        assert!(!one.matches("timer motor"));
    }
}
