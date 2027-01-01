//! The layers of `ecad-core`: every module is in a folder of `src`, one for
//! each layer, and uses its own layer and those above it in [`LAYERS`], never
//! those below. Links that go the wrong way would be in [`EXCEPTIONS`]. It's
//! empty, and should stay so: put what's used in an earlier layer instead. One
//! that's no longer needed fails the test too.
//!
//! The source is read, not compiled: `crate::…`, and `super::…` where it
//! climbs out of its module, outside comments, text and test code. `lib.rs`
//! passes every folder's modules on, so `crate::geometry` and
//! `crate::base::geometry` are one. A method called on a value names no
//! module, so one that a later layer adds to an earlier layer's type isn't
//! seen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The layers, each a folder, the first using nothing of the rest.
const LAYERS: [&str; 7] = [
    "base", "data", "reading", "finish", "routing", "checking", "jobs",
];

/// Links to a later layer not yet put right: the module, and what it uses.
/// None are left.
const EXCEPTIONS: &[(&str, &str)] = &[];

#[test]
fn modules_use_only_their_own_layer_and_those_before() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let source = read(&|file| std::fs::read_to_string(root.join(file)).ok());
    let wrong = problems(&source, &LAYERS, EXCEPTIONS);
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

/// One module in a layer naming another.
#[derive(Debug, Clone, PartialEq)]
struct Link {
    from: String,
    to: String,
    /// The file it's in, from `src`, and the line.
    file: String,
    line: usize,
}

/// What the crate's source says: its modules, and how they use each other.
#[derive(Debug, Default)]
struct Source {
    /// The folders `lib.rs` has.
    layers: BTreeSet<String>,
    /// Each module, and the folder it's in.
    modules: BTreeMap<String, String>,
    links: Vec<Link>,
    /// What couldn't be followed to a module, or is in no one layer.
    unclear: Vec<String>,
}

/// Everything wrong with `source` by these layers, a line each.
fn problems(source: &Source, layers: &[&str], exceptions: &[(&str, &str)]) -> Vec<String> {
    let mut wrong = source.unclear.clone();
    for (n, layer) in layers.iter().enumerate() {
        if layers[..n].contains(layer) {
            wrong.push(format!("the layer `{layer}` is in LAYERS twice"));
        }
        if !source.layers.contains(*layer) {
            wrong.push(format!("the layer `{layer}` has no folder in lib.rs"));
        }
    }
    for layer in &source.layers {
        if !layers.contains(&layer.as_str()) {
            wrong.push(format!(
                "`{layer}` is in lib.rs, but is no layer: put it in a layer's folder"
            ));
        }
    }
    let place = |module: &str| {
        let layer = source.modules.get(module)?;
        layers.iter().position(|l| l == layer)
    };

    let mut needed = BTreeSet::new();
    for link in &source.links {
        let (from, to) = (link.from.as_str(), link.to.as_str());
        let (Some(a), Some(b)) = (place(from), place(to)) else {
            continue;
        };
        if b <= a {
            continue;
        }
        needed.insert((from, to));
        if !exceptions.contains(&(from, to)) {
            wrong.push(format!(
                "src/{}:{}: `{from}` ({}) uses `{to}` ({}), a later layer",
                link.file, link.line, layers[a], layers[b]
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for &(from, to) in exceptions {
        if !seen.insert((from, to)) {
            wrong.push(format!("the exception `{from}` to `{to}` is there twice"));
        } else if !needed.contains(&(from, to)) {
            wrong.push(format!(
                "the exception `{from}` to `{to}` is no longer needed: take it out"
            ));
        }
    }
    wrong
}

/// Reads the crate from its `lib.rs`, `file` giving a file's text by its path
/// from `src`. Files only tests use are never reached.
fn read(file: &dyn Fn(&str) -> Option<String>) -> Source {
    let lib = file("lib.rs").expect("lib.rs");
    let tokens = without_tests(tokens(&lib));
    let mut reader = Reader {
        file,
        names: BTreeMap::new(),
        source: Source::default(),
    };
    for (i, token) in tokens.iter().enumerate() {
        let next = tokens.get(i + 1).map_or("", |t| t.text);
        match token.text {
            "mod" => {
                reader.source.layers.insert(next.to_string());
                reader.folder(next);
            }
            "const" | "static" | "fn" | "struct" | "enum" | "trait" | "type" => {
                reader.names.insert(next.to_string(), None);
            }
            _ => {}
        }
    }
    for (i, token) in tokens.iter().enumerate() {
        if token.text == "use" {
            reader.reexports(&tokens[i + 1..]);
        }
    }
    reader.scan(&tokens, &[], "lib.rs");
    reader.source
}

struct Reader<'f> {
    file: &'f dyn Fn(&str) -> Option<String>,
    /// What each name at the top of the crate stands for: a module, or
    /// something from one that `lib.rs` passes on. None is `lib.rs`'s own.
    names: BTreeMap<String, Option<String>>,
    source: Source,
}

impl Reader<'_> {
    /// Notes the modules in a layer's folder, from its `mod.rs`, which may
    /// hold nothing else: what's there would be in no module.
    fn folder(&mut self, layer: &str) {
        let file = format!("{layer}/mod.rs");
        let Some(source) = (self.file)(&file) else {
            return; // `scan_file` says so.
        };
        let mut only_modules = true;
        for item in without_tests(tokens(&source)).split_inclusive(|t| t.text == ";") {
            let words: Vec<&str> = item.iter().map(|t| t.text).collect();
            let (["mod", module, ";"]
            | ["pub", "mod", module, ";"]
            | ["pub", "(", "crate", ")", "mod", module, ";"]) = words[..]
            else {
                only_modules = false;
                continue;
            };
            let name = module.to_string();
            self.names.insert(name.clone(), Some(name.clone()));
            if let Some(before) = self.source.modules.insert(name, layer.to_string()) {
                self.source
                    .unclear
                    .push(format!("`{module}` is in two layers, {before} and {layer}"));
            }
        }
        if !only_modules {
            self.source.unclear.push(format!(
                "src/{file} holds more than `mod` lines: put it in a module"
            ));
        }
    }

    /// Notes the names a `use` in `lib.rs` brings to the top, from the token
    /// after `use`.
    fn reexports(&mut self, tokens: &[Token]) {
        let end = tokens.iter().position(|t| t.text == ";");
        let tokens = &tokens[..end.unwrap_or(tokens.len())];
        let start = tokens
            .iter()
            .position(|t| !matches!(t.text, "crate" | "self" | "::"));
        let Some(start) = start else { return };
        let module = tokens[start].text;
        if !self.source.modules.contains_key(module) {
            return;
        }
        for (i, token) in tokens.iter().enumerate().skip(start + 1) {
            let last = matches!(tokens.get(i + 1).map(|t| t.text), None | Some("," | "}"));
            if last && is_word(token.text) {
                self.names
                    .insert(token.text.to_string(), Some(module.to_string()));
            }
        }
    }

    /// Notes the links in `tokens`, the inside of the module at `path`, and
    /// goes on into the modules it has.
    fn scan(&mut self, tokens: &[Token], path: &[String], file: &str) {
        let text = |i: usize| tokens.get(i).map_or("", |t: &Token| t.text);
        let mut i = 0;
        while i < tokens.len() {
            if text(i) == "mod" && matches!(text(i + 2), ";" | "{") {
                let mut inside = path.to_vec();
                inside.push(text(i + 1).to_string());
                if text(i + 2) == ";" {
                    self.scan_file(&inside);
                    i += 3;
                } else {
                    let end = after_group(tokens, i + 2);
                    self.scan(&tokens[i + 3..end - 1], &inside, file);
                    i = end;
                }
                continue;
            }
            let begins = i == 0 || text(i - 1) != "::";
            if begins && matches!(text(i), "crate" | "self" | "super") && path.len() > 1 {
                self.follow(tokens, i, path, file);
            }
            i += 1;
        }
    }

    fn scan_file(&mut self, path: &[String]) {
        let stem = path.join("/");
        let found = [format!("{stem}.rs"), format!("{stem}/mod.rs")]
            .into_iter()
            .find_map(|file| Some(((self.file)(&file)?, file)));
        match found {
            Some((source, file)) => self.scan(&without_tests(tokens(&source)), path, &file),
            None => self.source.unclear.push(format!(
                "no file found for the module `{}`",
                path.join("::")
            )),
        }
    }

    /// Notes the modules that the path starting at `i` leads to, in the module
    /// at `path`: one, or several from a group in braces. None if it stays
    /// inside that module.
    fn follow(&mut self, tokens: &[Token], mut i: usize, path: &[String], file: &str) {
        let text = |i: usize| tokens.get(i).map_or("", |t| t.text);
        let mut depth = path.len();
        while matches!(text(i), "crate" | "self" | "super") {
            match text(i) {
                "crate" => depth = 0,
                "super" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if text(i + 1) != "::" {
                return;
            }
            i += 2;
        }
        match depth {
            0 => self.names_at(tokens, i, None, path, file),
            1 => self.names_at(tokens, i, Some(&path[0]), path, file),
            _ => {}
        }
    }

    /// Notes what's named at `i`, which is in the folder `layer`, or at the
    /// top of the crate: a module, a group, or a folder to go on into.
    fn names_at(
        &mut self,
        tokens: &[Token],
        i: usize,
        layer: Option<&str>,
        path: &[String],
        file: &str,
    ) {
        let text = |i: usize| tokens.get(i).map_or("", |t| t.text);
        if text(i) == "{" {
            let mut nested = 0;
            for j in i..after_group(tokens, i) {
                match text(j) {
                    "{" => nested += 1,
                    "}" => nested -= 1,
                    _ => {}
                }
                let first = nested == 1 && matches!(text(j), "{" | ",");
                let whole_crate = layer.is_none() && text(j + 1) == "self";
                if first && text(j + 1) != "}" && !whole_crate {
                    self.names_at(tokens, j + 1, layer, path, file);
                }
            }
        } else if layer.is_none() && self.source.layers.contains(text(i)) && text(i + 1) == "::" {
            self.names_at(tokens, i + 2, Some(text(i)), path, file);
        } else if let Some(name) = tokens.get(i) {
            self.link(name, layer, path, file);
        }
    }

    /// Notes that the module at `path` names `name`, in the folder `layer` or
    /// at the top of the crate.
    fn link(&mut self, name: &Token, layer: Option<&str>, path: &[String], file: &str) {
        let (from, modules) = (&path[1], &self.source.modules);
        let found = match layer {
            None => self.names.get(name.text).cloned(),
            Some(layer) => modules
                .get(name.text)
                .filter(|folder| *folder == layer)
                .map(|_| Some(name.text.to_string())),
        };
        match found {
            Some(Some(to)) if to != *from => self.source.links.push(Link {
                from: from.clone(),
                to,
                file: file.to_string(),
                line: name.line,
            }),
            Some(_) => {}
            None => {
                let within = layer.map_or(String::new(), |layer| format!("{layer}::"));
                self.source.unclear.push(format!(
                    "src/{file}:{}: can't tell what module `crate::{within}{}` is from",
                    name.line, name.text
                ));
            }
        }
    }
}

/// A word or a mark in the source, and its line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Token<'a> {
    text: &'a str,
    line: usize,
}

fn is_word(text: &str) -> bool {
    text.bytes().next().is_some_and(in_word)
}

fn in_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

/// The source in words and marks, with no comments, text or lifetimes.
fn tokens(source: &str) -> Vec<Token<'_>> {
    let bytes = source.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let mut found = Vec::new();
    let (mut i, mut line) = (0, 1);
    while i < bytes.len() {
        let start = i;
        let rest = &source[i..];
        if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            i = after_comment(bytes, i);
        } else if at(i) == b'"' {
            i = after_text(bytes, i);
        } else if at(i) == b'\'' {
            i = after_quote(source, i);
        } else if in_word(at(i)) {
            while in_word(at(i)) && i < bytes.len() {
                i += 1;
            }
            let word = &source[start..i];
            let hashes = bytes[i..].iter().take_while(|b| **b == b'#').count();
            if matches!(word, "r" | "br" | "cr") && at(i + hashes) == b'"' {
                let close = format!("\"{}", "#".repeat(hashes));
                let inside = i + hashes + 1;
                let length = source[inside..].find(&close);
                i = length.map_or(bytes.len(), |n| inside + n + close.len());
            } else if !(matches!(word, "b" | "c") && matches!(at(i), b'"' | b'\'')) {
                found.push(Token { text: word, line });
            }
        } else {
            i += if rest.starts_with("::") { 2 } else { 1 };
            if !at(start).is_ascii_whitespace() {
                found.push(Token {
                    text: &source[start..i],
                    line,
                });
            }
        }
        line += bytes[start..i].iter().filter(|b| **b == b'\n').count();
    }
    found
}

/// Past the block comment starting at `i`, and those inside it.
fn after_comment(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                break;
            }
        } else {
            i += 1;
        }
    }
    i.min(bytes.len())
}

/// Past the text in quotes starting at `i`.
fn after_text(bytes: &[u8], mut i: usize) -> usize {
    let quote = bytes[i];
    i += 1;
    while i < bytes.len() && bytes[i] != quote {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(bytes.len())
}

/// Past the character (`'a'`) or the lifetime (`'a`) starting at `i`.
fn after_quote(source: &str, i: usize) -> usize {
    let mut rest = source[i + 1..].chars();
    let first = rest.next();
    if first == Some('\\') || rest.next() == Some('\'') {
        return after_text(source.as_bytes(), i);
    }
    let name = source[i + 1..].bytes().take_while(|b| in_word(*b)).count();
    i + 1 + name
}

/// Past the brackets opened at `open`, with all that's in them.
fn after_group(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return i + 1;
        }
    }
    panic!("line {}: brackets never closed", tokens[open].line);
}

/// `tokens` without what's only built for tests: each thing marked
/// `#[cfg(test)]`, to its `;` or the end of its braces.
fn without_tests(tokens: Vec<Token<'_>>) -> Vec<Token<'_>> {
    let text = |i: usize| tokens.get(i).map_or("", |t| t.text);
    let attribute = |i: usize| text(i) == "#" && text(i + 1) == "[";
    let mut kept = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let marked =
            attribute(i) && (2..=6).map(|n| text(i + n)).collect::<String>() == "cfg(test)]";
        if !marked {
            kept.push(tokens[i]);
            i += 1;
            continue;
        }
        while attribute(i) {
            i = after_group(&tokens, i + 1);
        }
        while i < tokens.len() {
            match text(i) {
                ";" => {
                    i += 1;
                    break;
                }
                "{" => {
                    i = after_group(&tokens, i);
                    break;
                }
                "(" | "[" => i = after_group(&tokens, i),
                _ => i += 1,
            }
        }
    }
    kept
}

/// Reads a crate given as files and their text.
fn read_files(files: &[(&str, &str)]) -> Source {
    read(&|file| {
        let found = files.iter().find(|(name, _)| *name == file);
        found.map(|(_, text)| text.to_string())
    })
}

/// The links of module `a`, which holds `text`, beside `b` in its own layer
/// and `c` and `d` in another, as `module:line`. `lib.rs` passes on `Bee` and
/// `Sea` from `b` and `c`.
fn links_of(text: &str) -> Vec<String> {
    let lib = "mod one; mod two;\npub use one::*;\npub use two::*;\n\
               pub use b::{inner::Bee, Long as Short};\npub use c::Sea;\n\
               pub const PITCH: f64 = 1.0;";
    let source = read_files(&[
        ("lib.rs", lib),
        ("one/mod.rs", "//! One.\n\npub mod a; pub(crate) mod b;"),
        ("two/mod.rs", "pub(crate) mod c; mod d;"),
        ("one/a.rs", text),
        ("one/b.rs", ""),
        ("two/c.rs", ""),
        ("two/d/mod.rs", ""),
    ]);
    assert_eq!(source.unclear, Vec::<String>::new());
    let of_a = source.links.iter().filter(|link| link.from == "a");
    of_a.map(|link| format!("{}:{}", link.to, link.line))
        .collect()
}

#[test]
fn reads_paths_and_uses() {
    assert_eq!(
        links_of("use crate::b::X;\npub use crate::c;"),
        ["b:1", "c:2"]
    );
    assert_eq!(
        links_of("fn f(x: &crate::b::X) { crate::c::g(x) }"),
        ["b:1", "c:1"]
    );
    assert_eq!(links_of("use crate::a::X;\nuse std::d::Y;"), [""; 0]);
    assert_eq!(
        links_of("pub(crate) fn f() { self::d::g(); self.b }"),
        [""; 0]
    );
}

#[test]
fn reads_groups_over_lines() {
    let text = "use crate::{\n    a::{b, d},\n    b::{c::{X, Y}, Z},\n    c,\n};";
    assert_eq!(links_of(text), ["b:3", "c:4"]);
}

#[test]
fn reads_names_passed_on_by_lib() {
    assert_eq!(links_of("use crate::{Bee, PITCH, Sea};"), ["b:1", "c:1"]);
    assert_eq!(links_of("type T = crate::Short;"), ["b:1"]);
}

#[test]
fn reads_super_only_where_it_leaves_the_module() {
    assert_eq!(links_of("use super::b::X;"), ["b:1"]);
    assert_eq!(links_of("use super::{a::Y, b::X};"), ["b:1"]);
    assert_eq!(links_of("use super::super::{b, c::X};"), ["b:1", "c:1"]);
    assert_eq!(links_of("use super::super::two::c;"), ["c:1"]);
    let inner = "mod inner {\n    use super::b;\n    use super::super::b;\n    \
                 use super::super::super::c;\n}\nuse super::super::d;";
    assert_eq!(links_of(inner), ["b:3", "c:4", "d:6"]);
}

#[test]
fn reads_through_the_folders() {
    assert_eq!(
        links_of("use crate::two::c::X;\npub(in crate::one::b) fn f() {}"),
        ["c:1", "b:2"]
    );
    let text =
        "use crate::{\n    one::{a::X, b},\n    two::{\n        c::{X, Y},\n        d,\n    },\n};";
    assert_eq!(links_of(text), ["b:2", "c:4", "d:5"]);
}

#[test]
fn leaves_out_comments_text_and_tests() {
    assert_eq!(
        links_of("//! [`crate::b`]\n/* crate::b /* x */ crate::b */"),
        [""; 0]
    );
    let text = r###"const A: &str = "\" crate::b";
const B: &str = r#"" crate::b"#;
const C: (char, char, u8) = ('"', '\'', b'"');
fn f<'a>(x: &'a crate::c::X) {}"###;
    assert_eq!(links_of(text), ["c:4"]);
    let tests = "#[cfg(test)]\n#[allow(x)]\nmod tests { fn f() { crate::b::g() } }\n\
                 #[cfg(test)]\nuse crate::b;\n#[cfg(not(test))]\nuse crate::c;";
    assert_eq!(links_of(tests), ["c:7"]);
}

#[test]
fn follows_files_but_not_those_of_tests() {
    let source = read_files(&[
        ("lib.rs", "mod one;\npub use one::*;"),
        ("one/mod.rs", "mod a;\nmod b;\n#[cfg(test)]\nmod help;"),
        ("one/a/mod.rs", "mod deep;\n#[cfg(test)]\nmod tests;"),
        ("one/a/deep.rs", "\nuse super::super::b;"),
        ("one/a/tests.rs", "use crate::help;"),
        ("one/b.rs", ""),
    ]);
    let one = |module: &str| (module.to_string(), "one".to_string());
    assert_eq!(source.modules, BTreeMap::from([one("a"), one("b")]));
    assert_eq!(source.unclear, Vec::<String>::new());
    let link = Link {
        from: "a".into(),
        to: "b".into(),
        file: "one/a/deep.rs".into(),
        line: 2,
    };
    assert_eq!(source.links, [link]);
}

#[test]
fn says_what_it_cannot_follow() {
    let text = "use crate::*;\nuse crate::one;\nuse crate::one::*;\nuse crate::two::b;";
    let source = read_files(&[
        ("lib.rs", "mod one; mod two; mod gone;"),
        ("one/mod.rs", "mod a; mod b;"),
        ("two/mod.rs", ""),
        ("one/a.rs", text),
    ]);
    assert_eq!(
        source.unclear,
        [
            "src/one/a.rs:1: can't tell what module `crate::*` is from",
            "src/one/a.rs:2: can't tell what module `crate::one` is from",
            "src/one/a.rs:3: can't tell what module `crate::one::*` is from",
            "src/one/a.rs:4: can't tell what module `crate::two::b` is from",
            "no file found for the module `one::b`",
            "no file found for the module `gone`",
        ]
    );
}

#[test]
fn says_what_is_in_no_one_layer() {
    let source = read_files(&[
        ("lib.rs", "mod one; mod two;"),
        ("one/mod.rs", "mod a; use a::X;\nfn f() {}"),
        ("two/mod.rs", "mod a;"),
        ("one/a.rs", ""),
        ("two/a.rs", ""),
    ]);
    assert_eq!(
        source.unclear,
        [
            "src/one/mod.rs holds more than `mod` lines: put it in a module",
            "`a` is in two layers, one and two",
        ]
    );
}

#[test]
fn says_what_is_wrong_with_the_layers() {
    let source = read_files(&[
        ("lib.rs", "mod first; mod second;"),
        ("first/mod.rs", "mod low; mod new;"),
        ("second/mod.rs", "mod high;"),
        ("first/low.rs", "\nuse crate::high::X;"),
        ("first/new.rs", ""),
        ("second/high.rs", "use crate::low;"),
    ]);
    let layers = ["first", "second"];
    assert_eq!(
        problems(&source, &layers, &[]),
        ["src/first/low.rs:2: `low` (first) uses `high` (second), a later layer"]
    );
    assert_eq!(problems(&source, &layers, &[("low", "high")]), [""; 0]);
    assert_eq!(
        problems(&source, &layers, &[("low", "high"), ("new", "high")]),
        ["the exception `new` to `high` is no longer needed: take it out"]
    );
    assert_eq!(
        problems(&source, &["first", "gone", "first"], &[]),
        [
            "the layer `gone` has no folder in lib.rs",
            "the layer `first` is in LAYERS twice",
            "`second` is in lib.rs, but is no layer: put it in a layer's folder",
        ]
    );
}
