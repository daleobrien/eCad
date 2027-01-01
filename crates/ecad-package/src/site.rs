//! The website, made from the web build. Every file but `index.html` goes in
//! `assets` with a name that changes with its contents, so browsers can keep
//! it for good, and what loads it is pointed at the new name.
//!
//! `make deploy-web` publishes it, from `build/site` (`web/wrangler.jsonc`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

/// A file, the one that loads it, and what goes round its name there, before
/// and after. A file comes before the one that loads it, whose own name
/// depends on it.
const LOADED: [(&str, &str, [&str; 2], [&str; 2]); 4] = [
    ("ecad_bg.wasm", "ecad.js", ["'", "'"], ["'", "'"]),
    (
        "library.pack",
        "files.js",
        ["\"./", "\""],
        ["\"./assets/", "\""],
    ),
    (
        "ecad.js",
        "index.html",
        ["\"./", "\""],
        ["\"./assets/", "\""],
    ),
    (
        "files.js",
        "index.html",
        ["\"./", "\""],
        ["\"./assets/", "\""],
    ),
];
/// Cloudflare's limit for a file.
const LARGEST: usize = 25 * 1024 * 1024;

/// Make the site in the folder `site`, in place of what's there, from the
/// build in `build`, which is left as it is.
pub(crate) fn make(build: &Path, site: &Path) -> Result<()> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(build).with_context(|| build.display().to_string())? {
        let path = entry?.path();
        if path.is_file() {
            let name = path.file_name().and_then(|name| name.to_str());
            let name = name.context("a file's name isn't UTF-8")?.to_string();
            files.insert(name, fs::read(&path)?);
        }
    }
    let known = |name: &str| name == "index.html" || LOADED.iter().any(|l| l.0 == name);
    let unknown: Vec<&str> = files.keys().map(String::as_str).collect();
    let unknown: Vec<&str> = unknown.into_iter().filter(|name| !known(name)).collect();
    if !unknown.is_empty() {
        bail!("nothing here says what loads {}", unknown.join(", "));
    }

    if site.exists() {
        fs::remove_dir_all(site).with_context(|| site.display().to_string())?;
    }
    fs::create_dir_all(site.join("assets"))?;
    for (name, loader, old, new) in LOADED {
        let content = files.get(name).with_context(|| format!("no {name}"))?;
        let size = content.len();
        ensure!(
            size <= LARGEST,
            "{name} is {:.1} MiB; Cloudflare takes 25",
            size as f64 / 1024.0 / 1024.0
        );
        let hashed = hashed(name, content);
        fs::write(site.join("assets").join(&hashed), content)?;
        let old = format!("{}{name}{}", old[0], old[1]);
        let new = format!("{}{hashed}{}", new[0], new[1]);
        let text = files.get(loader).with_context(|| format!("no {loader}"))?;
        let text = std::str::from_utf8(text).with_context(|| loader.to_string())?;
        ensure!(
            text.matches(&old).count() == 1,
            "{loader} should name {old} exactly once"
        );
        let text = text.replace(&old, &new);
        files.insert(loader.to_string(), text.into_bytes());
        println!("{name}: assets/{hashed}, {:.1} MB", size as f64 / 1e6);
    }
    fs::write(site.join("index.html"), &files["index.html"])?;
    let headers = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/_headers");
    fs::copy(headers, site.join("_headers"))?;
    Ok(())
}

/// `name` with a mark of its contents before its kind.
fn hashed(name: &str, content: &[u8]) -> String {
    let (stem, kind) = name.rsplit_once('.').unwrap_or((name, ""));
    let hash = Sha256::digest(content);
    let mark: String = hash[..5].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{stem}-{mark}.{kind}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_loads_a_file_is_pointed_at_its_new_name() {
        let dir = std::env::temp_dir().join(format!("ecad_site_{}", std::process::id()));
        let (build, site) = (dir.join("web"), dir.join("site"));
        fs::create_dir_all(&build).unwrap();
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("old"), "from the last build").unwrap();
        fs::write(build.join("ecad_bg.wasm"), "abc").unwrap();
        fs::write(build.join("library.pack"), "parts").unwrap();
        fs::write(build.join("ecad.js"), "load('ecad_bg.wasm')").unwrap();
        fs::write(build.join("files.js"), r#"load("./library.pack")"#).unwrap();
        fs::write(
            build.join("index.html"),
            r#"import("./ecad.js") import("./files.js")"#,
        )
        .unwrap();
        make(&build, &site).unwrap();

        assert!(!site.join("old").exists());
        assert!(site.join("_headers").exists());
        // SHA-256 of "abc" is a published example.
        let wasm = "ecad_bg-ba7816bf8f.wasm";
        assert_eq!(fs::read(site.join("assets").join(wasm)).unwrap(), b"abc");
        let js = format!("load('{wasm}')");
        let js_name = hashed("ecad.js", js.as_bytes());
        let written = fs::read_to_string(site.join("assets").join(&js_name)).unwrap();
        assert_eq!(written, js);
        let page = fs::read_to_string(site.join("index.html")).unwrap();
        assert!(page.starts_with(&format!(r#"import("./assets/{js_name}")"#)));

        fs::write(build.join("new.js"), "").unwrap();
        let wrong = make(&build, &site).unwrap_err().to_string();
        assert!(wrong.contains("new.js"), "{wrong}");
        fs::remove_dir_all(dir).unwrap();
    }
}
