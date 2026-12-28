//! What a part's datasheet field can open: a page on the web, or a PDF on
//! this computer. A drawing may have come from anyone, so nothing else a
//! link could start (another app, a program) is opened.

use std::path::{Path, PathBuf};

use gpui::App;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DatasheetLink {
    Page(String),
    File(PathBuf),
}

impl DatasheetLink {
    /// What `text` leads to, if it's something to open.
    pub(crate) fn read(text: &str) -> Option<DatasheetLink> {
        let text = text.trim();
        if let Some(page) = page(text) {
            return Some(DatasheetLink::Page(page));
        }
        file(text).map(DatasheetLink::File)
    }

    pub(crate) fn open(&self, cx: &App) {
        match self {
            DatasheetLink::Page(url) => cx.open_url(url),
            DatasheetLink::File(path) => cx.open_with_system(path),
        }
    }
}

/// `text` as a web address, `https://` put before one that starts `www.`.
fn page(text: &str) -> Option<String> {
    let starts = |with: &str| {
        text.get(..with.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    let url = if starts("www.") {
        format!("https://{text}")
    } else if starts("https://") || starts("http://") {
        text.to_string()
    } else {
        return None;
    };
    let host = url.split_once("://")?.1;
    if host.is_empty() || host.starts_with('/') {
        return None;
    }
    // The system takes no spaces or accents in an address.
    let mut plain = String::new();
    for byte in url.bytes() {
        match byte {
            b'!'..=b'~' => plain.push(byte as char),
            _ => plain.push_str(&format!("%{byte:02X}")),
        }
    }
    Some(plain)
}

/// `text` as the full path of a PDF that's there.
fn file(text: &str) -> Option<PathBuf> {
    if cfg!(target_family = "wasm") {
        return None;
    }
    let path = Path::new(text);
    let pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    (pdf && path.is_absolute() && path.is_file()).then(|| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(text: &str) -> Option<String> {
        match DatasheetLink::read(text)? {
            DatasheetLink::Page(url) => Some(url),
            DatasheetLink::File(path) => Some(path.display().to_string()),
        }
    }

    #[test]
    fn web_pages_open() {
        for (text, url) in [
            (" https://a.com/x.pdf ", "https://a.com/x.pdf"),
            ("HTTP://a.com", "HTTP://a.com"),
            ("www.a.com/b", "https://www.a.com/b"),
            ("https://a.com/BC (1).pdf", "https://a.com/BC%20(1).pdf"),
            ("https://a.com/µ", "https://a.com/%C2%B5"),
            ("https://a.com/a%20b", "https://a.com/a%20b"),
        ] {
            assert_eq!(opened(text).as_deref(), Some(url));
        }
    }

    #[test]
    fn nothing_else_a_link_could_start_does() {
        for text in [
            "",
            "see the maker's site",
            "https://",
            "file:///Applications/Calculator.app",
            "javascript:alert(1)",
            "ssh://a.com",
            "µµµµ",
            "/bin/sh",
            "/nowhere/at/all.pdf",
            "sheet.pdf",
        ] {
            assert_eq!(opened(text), None, "{text}");
        }
    }

    #[test]
    fn a_pdf_thats_there_opens() {
        let path = std::env::temp_dir().join(format!("ecad_sheet_{}.PDF", std::process::id()));
        std::fs::write(&path, "x").unwrap();
        let text = path.display().to_string();
        assert_eq!(opened(&text), Some(text.clone()));
        std::fs::remove_file(&path).unwrap();
    }
}
