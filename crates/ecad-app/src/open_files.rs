//! Files the system asks eCad to open: Finder double-clicks, `open -a`, a
//! drop on the Dock icon. macOS sends these as `file://` URLs, not as
//! command-line arguments; this turns them into paths.

use std::path::PathBuf;

/// The local files among `urls`, decoded; other schemes are dropped.
pub(crate) fn paths(urls: Vec<String>) -> Vec<PathBuf> {
    urls.iter()
        .filter_map(|url| url.strip_prefix("file://"))
        // `file://localhost/…` names this machine too.
        .map(|rest| rest.strip_prefix("localhost").unwrap_or(rest))
        .filter(|rest| rest.starts_with('/'))
        .filter_map(percent_decode)
        .map(PathBuf::from)
        .collect()
}

/// `%20` and the like back to their bytes; `None` if the result isn't UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::paths;
    use std::path::PathBuf;

    #[test]
    fn file_urls_become_decoded_paths() {
        let urls = vec![
            "file:///Users/me/Documents/36Keys%20copy.ecad".to_string(),
            "file://localhost/tmp/a.ecad".to_string(),
            "file:///tmp/caf%C3%A9.ecad".to_string(),
        ];
        assert_eq!(
            paths(urls),
            vec![
                PathBuf::from("/Users/me/Documents/36Keys copy.ecad"),
                PathBuf::from("/tmp/a.ecad"),
                PathBuf::from("/tmp/café.ecad"),
            ]
        );
    }

    #[test]
    fn other_urls_and_stray_percents_are_handled() {
        let urls = vec![
            "https://example.com/a.ecad".to_string(),
            "file:///tmp/100%.ecad".to_string(),
        ];
        assert_eq!(paths(urls), vec![PathBuf::from("/tmp/100%.ecad")]);
    }
}
