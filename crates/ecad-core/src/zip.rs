//! Zip archives, for giving a browser several files as one download. The
//! files go in as they are, not compressed.

/// An archive of `files`, by name. Its dates are all 1 January 1980, zip's
/// first day, so the same files always make the same archive.
pub fn archive(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, bytes) in files {
        let start = out.len() as u32;
        let mut crc = flate2::Crc::new();
        crc.update(bytes);
        // What the file's own header and its line in the directory share.
        let mut about = Vec::new();
        about.extend(20u16.to_le_bytes()); // zip 2.0 can read it
        about.extend(0x0800u16.to_le_bytes()); // the name is UTF-8
        about.extend(0u16.to_le_bytes()); // not compressed
        about.extend(0u16.to_le_bytes()); // midnight
        about.extend(0x21u16.to_le_bytes()); // 1 January 1980
        about.extend(crc.sum().to_le_bytes());
        about.extend((bytes.len() as u32).to_le_bytes());
        about.extend((bytes.len() as u32).to_le_bytes());
        about.extend((name.len() as u16).to_le_bytes());
        about.extend(0u16.to_le_bytes()); // nothing extra

        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(bytes);

        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes()); // made by zip 2.0
        directory.extend(&about);
        directory.extend([0; 2 + 2 + 2 + 4]); // no comment, disk 0, no attributes
        directory.extend(start.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    let count = (files.len() as u16).to_le_bytes();
    out.extend(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]); // one disk
    out.extend(count);
    out.extend(count);
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]); // no comment
    out
}

#[cfg(test)]
mod tests {
    use super::archive;

    /// `unzip` checks the sizes, the sums and the directory.
    #[cfg(target_os = "macos")]
    #[test]
    fn unzip_reads_it() {
        let files = [
            ("board.gtl".to_string(), b"G04*\nM02*\n".to_vec()),
            ("Ω 5%.csv".to_string(), Vec::new()),
        ];
        let path = std::env::temp_dir().join(format!("ecad_zip_{}.zip", std::process::id()));
        std::fs::write(&path, archive(&files)).unwrap();
        let tested = std::process::Command::new("unzip")
            .arg("-t")
            .arg(&path)
            .output()
            .unwrap();
        let first = std::process::Command::new("unzip")
            .arg("-p")
            .arg(&path)
            .arg("board.gtl")
            .output()
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        let said = String::from_utf8_lossy(&tested.stdout);
        assert!(tested.status.success(), "{said}");
        assert_eq!(first.stdout, files[0].1);
    }

    #[test]
    fn no_files_is_an_empty_archive() {
        assert_eq!(archive(&[]).len(), 22);
    }
}
