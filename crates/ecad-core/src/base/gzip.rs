//! gzip (RFC 1952) using `flate2`. eCad files are gzip-compressed JSON, and
//! older files are plain JSON, so [`unwrap`] passes plain data through.

use std::io::{Read, Write};

use anyhow::{bail, Result};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

/// The most a file may unpack to. Large boards are a few megabytes; a small
/// file made to unpack to more would use up the memory.
const MAX_UNPACKED: u64 = 256 * 1024 * 1024;

pub fn is_gzip(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b
}

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    decompress_to(data, MAX_UNPACKED)
}

fn decompress_to(data: &[u8], most: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    // One byte over tells a file that's too large from one that just fits.
    GzDecoder::new(data).take(most + 1).read_to_end(&mut out)?;
    if out.len() as u64 > most {
        bail!("the file unpacks to more than {} MB", most / (1024 * 1024));
    }
    Ok(out)
}

/// The original bytes: decompressed if gzip, unchanged otherwise.
pub fn unwrap(data: &[u8]) -> Result<Vec<u8>> {
    if is_gzip(data) {
        decompress(data)
    } else {
        Ok(data.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let data = b"{\"hello\":\"eCad\"}";
        let packed = compress(data).unwrap();
        assert!(is_gzip(&packed));
        assert_eq!(unwrap(&packed).unwrap(), data);
    }

    #[test]
    fn a_file_that_unpacks_to_too_much_is_refused() {
        let most = 2 * 1024 * 1024;
        let fits = compress(&vec![b' '; most]).unwrap();
        assert_eq!(decompress_to(&fits, most as u64).unwrap().len(), most);
        let over = compress(&vec![b' '; most + 1]).unwrap();
        let error = decompress_to(&over, most as u64).unwrap_err().to_string();
        assert!(error.contains("more than 2 MB"), "{error}");
    }

    #[test]
    fn plain_json_passes_through() {
        let data = b"{\"hello\":\"eCad\"}";
        assert!(!is_gzip(data));
        assert_eq!(unwrap(data).unwrap(), data);
    }
}
