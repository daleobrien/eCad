//! The lists' text: a block starts at the margin (`part ICs/Timers/NE555`)
//! and its lines are indented under it (`pin 1 GND ground`). A line starting
//! with `#` is a note.

use anyhow::{bail, Context, Result};

/// A block: what it is, what it's called, and its lines.
#[derive(Debug, PartialEq)]
pub struct Block {
    pub kind: String,
    pub name: String,
    /// Where it starts, from 1.
    pub line: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, PartialEq)]
pub struct Line {
    pub key: String,
    pub value: String,
}

pub fn read(text: &str) -> Result<Vec<Block>> {
    let mut blocks: Vec<Block> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let words = line.trim();
        if words.is_empty() || words.starts_with('#') {
            continue;
        }
        let (key, value) = words
            .split_once(' ')
            .with_context(|| format!("line {}: \"{words}\" says nothing", i + 1))?;
        let (key, value) = (key.to_string(), value.trim().to_string());
        if line.starts_with(' ') {
            let Some(block) = blocks.last_mut() else {
                bail!("line {}: \"{words}\" is under nothing", i + 1);
            };
            block.lines.push(Line { key, value });
        } else {
            blocks.push(Block {
                kind: key,
                name: value,
                line: i + 1,
                lines: Vec::new(),
            });
        }
    }
    Ok(blocks)
}

impl Block {
    /// Fail on a line whose key isn't one of `keys`, so a slip in typing
    /// isn't passed over, or on one of `once` given twice.
    pub fn allow(&self, once: &[&str], many: &[&str]) -> Result<()> {
        for line in &self.lines {
            let key = line.key.as_str();
            if many.contains(&key) {
                continue;
            }
            if !once.contains(&key) {
                bail!("{}: \"{key}\" isn't known", self.name);
            }
            if self.all(key).count() > 1 {
                bail!("{}: more than one {key}", self.name);
            }
        }
        Ok(())
    }

    pub fn all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> {
        let lines = self.lines.iter().filter(move |l| l.key == key);
        lines.map(|l| l.value.as_str())
    }

    pub fn get<'a>(&'a self, key: &'a str) -> Option<&'a str> {
        self.all(key).next()
    }

    pub fn need<'a>(&'a self, key: &'a str) -> Result<&'a str> {
        self.get(key)
            .with_context(|| format!("{} has no {key}", self.name))
    }

    /// The numbers of the line `key`, `count` of them.
    pub fn numbers(&self, key: &str, count: usize) -> Result<Vec<f64>> {
        let value = self.need(key)?;
        let numbers: Result<Vec<f64>, _> = value.split_whitespace().map(str::parse).collect();
        let numbers = numbers.with_context(|| format!("{}: {key} {value}", self.name))?;
        if numbers.len() != count || numbers.iter().any(|n| !(n.is_finite() && *n > 0.0)) {
            bail!("{}: {key} takes {count} sizes, not \"{value}\"", self.name);
        }
        Ok(numbers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_hold_the_lines_under_them() {
        let blocks = read("# note\nthing A b\n  size 1 2\n\n  size 3\nthing C\n").unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!((blocks[0].name.as_str(), blocks[0].line), ("A b", 2));
        assert_eq!(blocks[0].all("size").collect::<Vec<_>>(), ["1 2", "3"]);
        assert!(blocks[1].lines.is_empty());
    }

    #[test]
    fn slips_are_caught() {
        assert!(read("  size 1\n").is_err());
        let block = &read("thing A\n  sise 1\n  pad 1 -2\n  in x\n  in y\n").unwrap()[0];
        assert!(block.allow(&["size", "pad"], &["in"]).is_err());
        assert!(block.allow(&["sise", "pad", "in"], &[]).is_err());
        assert!(block.allow(&["sise", "pad"], &["in"]).is_ok());
        assert!(block.numbers("pad", 2).is_err());
        assert!(block.numbers("sise", 2).is_err());
    }
}
