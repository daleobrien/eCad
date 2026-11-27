//! gzip (RFC 1952) using `flate2`. eCad files are gzip-compressed JSON, and
//! older files are plain JSON, so [`unwrap`] passes plain data through.

use std::io::{Read, Write};

use anyhow::Result;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

pub fn is_gzip(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b
}

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = GzDecoder::new(data);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out)?;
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
    fn plain_json_passes_through() {
        let data = b"{\"hello\":\"eCad\"}";
        assert!(!is_gzip(data));
        assert_eq!(unwrap(data).unwrap(), data);
    }
}
