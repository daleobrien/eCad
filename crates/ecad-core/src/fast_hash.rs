//! A map for small keys looked up millions of times while routing (squares,
//! nets, triangles, ids): std's hasher is proof against keys chosen to
//! clash, and takes several times as long. What's in one never comes from
//! outside by itself, and the order it's gone through means nothing, as with
//! std's.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// A `HashMap` with [`FastHasher`]; made with `FastMap::default()`.
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// A `HashSet` with [`FastHasher`]; made with `FastSet::default()`.
pub type FastSet<K> = HashSet<K, BuildHasherDefault<FastHasher>>;

/// Mixes each eight bytes in with one multiplication.
#[derive(Clone, Copy, Default)]
pub struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, value: u64) {
        const BY: u64 = 0x9e37_79b9_7f4a_7c15;
        // Both halves of the product: the map uses the top bits and the
        // bottom ones.
        let wide = u128::from(self.0 ^ value ^ BY) * u128::from(0xa076_1d64_78bd_642f_u64);
        self.0 = (wide as u64) ^ ((wide >> 64) as u64);
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u64(value.into());
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(value.into());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_i64(&mut self, value: i64) {
        self.write_u64(value as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, Hash};

    #[test]
    fn squares_side_by_side_spread_out() {
        let build = BuildHasherDefault::<FastHasher>::default();
        let hash = |square: (i64, i64)| build.hash_one(square);
        let all: Vec<u64> = (-50..50)
            .flat_map(|x| (-50..50).map(move |y| (x, y)))
            .map(hash)
            .collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        // The bits a map uses: about 63% of 16384 places taken at 1 each.
        let places = |shift: u32| {
            let at = all.iter().map(|h| (h >> shift) & 0x3fff);
            at.collect::<HashSet<_>>().len()
        };
        assert!(places(0) > 7000 && places(50) > 7000);
    }

    #[test]
    fn bytes_past_eight_count() {
        let of = |bytes: [u8; 16]| {
            let mut hasher = FastHasher::default();
            bytes.hash(&mut hasher);
            hasher.finish()
        };
        let mut other = [7; 16];
        other[15] = 8;
        assert_ne!(of([7; 16]), of(other));
    }
}
