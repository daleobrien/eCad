//! The layers of `ecad-core` (`docs/refactor_plan.md`, F2): every module at
//! the top of the crate is in one of seven, and uses its own and those above
//! it in [`LAYERS`], never those below. Links that still go the wrong way
//! are in [`EXCEPTIONS`], which only gets shorter: one that's no longer
//! needed fails the test too.
//!
//! The source is read, not compiled: `crate::…`, and `super::…` where it
//! climbs to the top of the crate, outside comments, text and test code. A
//! method called on a value names no module, so one that a later layer adds
//! to an earlier layer's type isn't seen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The layers, the first using nothing of the rest, and what's in each.
const LAYERS: [(&str, &[&str]); 7] = [
    (
        "Base",
        &[
            "arrange",
            "disk",
            "fast_hash",
            "file_mark",
            "fnv",
            "fsutil",
            "geometry",
            "gzip",
            "line_style",
            "pad_polygon",
            "path_tidy",
            "random",
            "text_form",
            "text_layout",
            "threads",
            "tuning",
            "zip",
        ],
    ),
    (
        "Data",
        &[
            "arc_path",
            "board",
            "board_text",
            "copper_edit",
            "draft",
            "draft_edit",
            "footprint",
            "grouping",
            "keepout",
            "layer_view",
            "model",
            "net_props",
            "no_connect",
            "part_edit",
            "placement_edit",
            "primitive",
            "shape_edit",
            "track_edit",
            "units",
            "variants",
        ],
    ),
    (
        "Reading",
        &[
            "board_copper",
            "bom",
            "bus",
            "calc",
            "connections",
            "copper_index",
            "cost",
            "dc",
            "follow",
            "hops",
            "interface",
            "knowledge",
            "label_place",
            "lengths",
            "neat",
            "net_highlight",
            "net_tints",
            "net_trade",
            "netlist",
            "part_search",
            "pin_net",
            "pin_table",
            "rails",
            "reference_spot",
            "rules",
            "segment_drag",
            "wire_route",
            "wiretidy",
        ],
    ),
    (
        "Finish",
        &[
            "corners",
            "derived",
            "expand",
            "own_pad",
            "pour",
            "square_entry",
            "teardrop",
            "track_electrical",
            "trim",
            "wedge",
        ],
    ),
    (
        "Routing",
        &[
            "band",
            "draw_track",
            "engine",
            "laid",
            "request",
            "route",
            "shove",
            "topo",
            "tracktidy",
            "tune",
        ],
    ),
    (
        "Checks",
        &[
            "checks",
            "courtyard",
            "design_check",
            "dfm",
            "footprint_check",
            "return_path",
        ],
    ),
    (
        "Jobs",
        &[
            "annotate",
            "auto_place",
            "blocks",
            "clip",
            "diff",
            "document",
            "examples",
            "footprints",
            "gerber",
            "history",
            "kicad",
            "nudges",
            "part_change",
            "part_library",
            "part_store",
            "pdf",
            "plot",
            "replace",
            "starter_library",
            "suggest",
            "svg",
            "swap_rip",
            "swaps",
            "tidy_sheet",
        ],
    ),
];

/// Links to a later layer not yet put right: the module, and what it uses.
const EXCEPTIONS: &[(&str, &str)] = &[
    ("board", "board_copper"),
    ("board", "checks"),
    ("board", "laid"),
    ("board", "rules"),
    ("board_copper", "checks"),
    ("board_copper", "pour"),
    ("board_text", "gerber"),
    ("board_text", "reference_spot"),
    ("copper_index", "checks"),
    ("corners", "route"),
    ("dfm", "gerber"),
    ("footprint", "pour"),
    ("keepout", "board_copper"),
    ("keepout", "checks"),
    ("knowledge", "checks"),
    ("lengths", "checks"),
    ("model", "knowledge"),
    ("model", "net_tints"),
    ("model", "swaps"),
    ("net_props", "band"),
    ("own_pad", "band"),
    ("own_pad", "route"),
    ("pad_polygon", "pour"),
    ("path_tidy", "netlist"),
    ("primitive", "bus"),
    ("reference_spot", "gerber"),
    ("rules", "band"),
    ("shove", "checks"),
    ("square_entry", "band"),
    ("square_entry", "route"),
    ("teardrop", "route"),
    ("track_edit", "netlist"),
    ("trim", "route"),
];

#[test]
fn modules_use_only_their_own_layer_and_those_before() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let source = read(&|file| std::fs::read_to_string(root.join(file)).ok());
    let wrong = problems(&source, &LAYERS, EXCEPTIONS);
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

/// One module at the top of the crate naming another.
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
    modules: BTreeSet<String>,
    links: Vec<Link>,
    /// What couldn't be followed to a module.
    unclear: Vec<String>,
}

/// Everything wrong with `source` by these layers, a line each.
fn problems(
    source: &Source,
    layers: &[(&str, &[&str])],
    exceptions: &[(&str, &str)],
) -> Vec<String> {
    let mut wrong = source.unclear.clone();
    let mut placed: BTreeMap<&str, usize> = BTreeMap::new();
    for (n, (layer, modules)) in layers.iter().enumerate() {
        for &module in *modules {
            if let Some(before) = placed.insert(module, n) {
                wrong.push(format!(
                    "`{module}` is in two layers, {} and {layer}",
                    layers[before].0
                ));
            }
            if !source.modules.contains(module) {
                wrong.push(format!("`{module}` is in {layer}, but is no module"));
            }
        }
    }
    for module in &source.modules {
        if !placed.contains_key(module.as_str()) {
            wrong.push(format!("`{module}` is in no layer: put it in LAYERS"));
        }
    }

    let mut needed = BTreeSet::new();
    for link in &source.links {
        let (from, to) = (link.from.as_str(), link.to.as_str());
        let (Some(&a), Some(&b)) = (placed.get(from), placed.get(to)) else {
            continue;
        };
        if b <= a {
            continue;
        }
        needed.insert((from, to));
        if !exceptions.contains(&(from, to)) {
            wrong.push(format!(
                "src/{}:{}: `{from}` ({}) uses `{to}` ({}), a later layer",
                link.file, link.line, layers[a].0, layers[b].0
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
                reader.source.modules.insert(next.to_string());
                reader
                    .names
                    .insert(next.to_string(), Some(next.to_string()));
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
        if !self.source.modules.contains(module) {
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
            if begins && matches!(text(i), "crate" | "self" | "super") && !path.is_empty() {
                for name in names_at_top(tokens, i, path.len()) {
                    self.link(&name, path, file);
                }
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

    fn link(&mut self, name: &Token, path: &[String], file: &str) {
        match self.names.get(name.text) {
            Some(Some(to)) if *to != path[0] => self.source.links.push(Link {
                from: path[0].clone(),
                to: to.clone(),
                file: file.to_string(),
                line: name.line,
            }),
            Some(_) => {}
            None => self.source.unclear.push(format!(
                "src/{file}:{}: can't tell what module `crate::{}` is from",
                name.line, name.text
            )),
        }
    }
}

/// The names at the top of the crate that the path starting at `i` leads to,
/// from a module `depth` deep: one, or several from a group in braces. None
/// if it stays lower down.
fn names_at_top<'a>(tokens: &[Token<'a>], mut i: usize, mut depth: usize) -> Vec<Token<'a>> {
    let text = |i: usize| tokens.get(i).map_or("", |t| t.text);
    while matches!(text(i), "crate" | "self" | "super") {
        match text(i) {
            "crate" => depth = 0,
            "super" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if text(i + 1) != "::" {
            return Vec::new();
        }
        i += 2;
    }
    if depth > 0 {
        return Vec::new();
    }
    if text(i) != "{" {
        return tokens.get(i).copied().into_iter().collect();
    }
    let end = after_group(tokens, i);
    let mut names = Vec::new();
    let mut nested = 0;
    for j in i..end {
        match text(j) {
            "{" => nested += 1,
            "}" => nested -= 1,
            _ => {}
        }
        let first = nested == 1 && matches!(text(j), "{" | ",");
        if first && !matches!(text(j + 1), "}" | "self") {
            names.extend(tokens.get(j + 1).copied());
        }
    }
    names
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

/// The links of module `a`, which holds `text`, beside `b`, `c` and `d`,
/// as `module:line`. `lib.rs` passes on `Bee` and `Sea` from `b` and `c`.
fn links_of(text: &str) -> Vec<String> {
    let lib = "pub mod a; mod b; pub(crate) mod c; mod d;\n\
               pub use b::{inner::Bee, Long as Short};\npub use c::Sea;\n\
               pub const PITCH: f64 = 1.0;";
    let source = read_files(&[
        ("lib.rs", lib),
        ("a.rs", text),
        ("b.rs", ""),
        ("c.rs", ""),
        ("d/mod.rs", ""),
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
fn reads_super_only_where_it_reaches_the_top() {
    assert_eq!(links_of("use super::b::X;"), ["b:1"]);
    assert_eq!(links_of("use super::{b, c::X};"), ["b:1", "c:1"]);
    let inner = "mod inner {\n    use super::b;\n    use super::super::c;\n}\nuse super::d;";
    assert_eq!(links_of(inner), ["c:3", "d:5"]);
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
        ("lib.rs", "mod a;\nmod b;\n#[cfg(test)]\nmod help;"),
        ("a/mod.rs", "mod deep;\n#[cfg(test)]\nmod tests;"),
        ("a/deep.rs", "\nuse super::super::b;"),
        ("a/tests.rs", "use crate::help;"),
        ("b.rs", ""),
    ]);
    assert_eq!(source.modules, BTreeSet::from(["a".into(), "b".into()]));
    assert_eq!(source.unclear, Vec::<String>::new());
    let link = Link {
        from: "a".into(),
        to: "b".into(),
        file: "a/deep.rs".into(),
        line: 2,
    };
    assert_eq!(source.links, [link]);
}

#[test]
fn says_what_it_cannot_follow() {
    let source = read_files(&[("lib.rs", "mod a; mod b;"), ("a.rs", "use crate::*;")]);
    assert_eq!(
        source.unclear,
        [
            "src/a.rs:1: can't tell what module `crate::*` is from",
            "no file found for the module `b`",
        ]
    );
}

#[test]
fn says_what_is_wrong_with_the_layers() {
    let source = read_files(&[
        ("lib.rs", "mod low; mod high; mod new;"),
        ("low.rs", "\nuse crate::high::X;"),
        ("high.rs", "use crate::low;"),
        ("new.rs", ""),
    ]);
    let layers: [(&str, &[&str]); 2] = [("First", &["low", "new"]), ("Second", &["high"])];
    assert_eq!(
        problems(&source, &layers, &[]),
        ["src/low.rs:2: `low` (First) uses `high` (Second), a later layer"]
    );
    assert_eq!(problems(&source, &layers, &[("low", "high")]), [""; 0]);
    assert_eq!(
        problems(&source, &layers, &[("low", "high"), ("new", "high")]),
        ["the exception `new` to `high` is no longer needed: take it out"]
    );

    let layers: [(&str, &[&str]); 2] = [("First", &["low", "gone"]), ("Second", &["high", "low"])];
    assert_eq!(
        problems(&source, &layers, &[]),
        [
            "`gone` is in First, but is no module",
            "`low` is in two layers, First and Second",
            "`new` is in no layer: put it in LAYERS",
        ]
    );
}
