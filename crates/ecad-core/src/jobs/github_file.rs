//! A drawing in a public GitHub repo, as a link to the web version names it:
//! `?open=owner/repo/folder/board.ecad`. Anyone can write such a link, so it
//! only ever leads to a file in a repo, at one address of GitHub's.

use std::fmt::Write;

use anyhow::{ensure, Context, Result};

/// Where GitHub gives out the files of public repos, to any page that asks.
const HOME: &str = "https://raw.githubusercontent.com";

/// A drawing on the main branch of a repo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GithubFile {
    owner: String,
    repo: String,
    path: String,
}

impl GithubFile {
    /// The one `link` names, as `owner/repo/path/to/board.ecad`.
    pub fn read(link: &str) -> Result<Self> {
        let form = "it should be owner/repo/board.ecad";
        let (owner, rest) = link.split_once('/').context(form)?;
        let (repo, path) = rest.split_once('/').context(form)?;
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        let parts = || [owner, repo].into_iter().chain(path.split('/'));
        ensure!(
            parts().all(|part| !part.is_empty() && !matches!(part, "." | "..")),
            form
        );
        ensure!(owner.chars().chain(repo.chars()).all(plain), form);
        ensure!(!path.contains(|c: char| c.is_control() || c == '\\'), form);
        let name = path.rsplit('/').next().unwrap_or_default();
        ensure!(
            name.strip_suffix(".ecad").is_some_and(|n| !n.is_empty()),
            "only an .ecad drawing can be opened"
        );
        Ok(Self {
            owner: owner.to_string(),
            repo: repo.to_string(),
            path: path.to_string(),
        })
    }

    /// The drawing's name: its file's, without `.ecad`.
    pub fn name(&self) -> &str {
        let file = self.path.rsplit('/').next().unwrap_or_default();
        file.strip_suffix(".ecad").unwrap_or(file)
    }

    /// Where to get it. `HEAD` is the repo's main branch, whatever it's called.
    pub fn address(&self) -> String {
        let mut address = format!("{HOME}/{}/{}/HEAD/", self.owner, self.repo);
        for byte in self.path.bytes() {
            if byte.is_ascii_alphanumeric() || b"-_./".contains(&byte) {
                address.push(byte.into());
            } else {
                let _ = write!(address, "%{byte:02X}");
            }
        }
        address
    }
}

#[cfg(test)]
mod tests {
    use super::GithubFile;

    #[test]
    fn a_link_names_a_drawing_on_the_main_branch() {
        let file = GithubFile::read("daleobrien/Korma/Korma.ecad").unwrap();
        assert_eq!(file.name(), "Korma");
        assert_eq!(
            file.address(),
            "https://raw.githubusercontent.com/daleobrien/Korma/HEAD/Korma.ecad"
        );
        let deep = GithubFile::read("me/my.boards/a/b/macro-pad.ecad").unwrap();
        assert_eq!(deep.name(), "macro-pad");
        assert!(deep
            .address()
            .ends_with("/my.boards/HEAD/a/b/macro-pad.ecad"));
    }

    #[test]
    fn what_means_something_in_an_address_is_only_part_of_a_name() {
        let file = GithubFile::read("me/boards/36 Keys?a=1#é%2e.ecad").unwrap();
        assert_eq!(file.name(), "36 Keys?a=1#é%2e");
        assert!(file
            .address()
            .ends_with("/HEAD/36%20Keys%3Fa%3D1%23%C3%A9%252e.ecad"));
    }

    #[test]
    fn a_link_leads_nowhere_else() {
        for link in [
            "",
            "board.ecad",
            "me/board.ecad",
            "me/boards/",
            "me/boards/.ecad",
            "me/boards/board.svg",
            "me//board.ecad",
            "/me/boards/board.ecad",
            "me/boards/../../you/theirs/HEAD/board.ecad",
            "me/../you/board.ecad",
            "me/boards/./board.ecad",
            "me/boards/a\\b.ecad",
            "me/boards/a\nb.ecad",
            "me@evil.example/boards/board.ecad",
            "me/boards?x/board.ecad",
            "https://evil.example/board.ecad",
            "https://github.com/me/boards/board.ecad",
        ] {
            assert!(GithubFile::read(link).is_err(), "{link:?}");
        }
    }
}
