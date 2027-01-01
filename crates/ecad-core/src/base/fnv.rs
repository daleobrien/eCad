//! FNV-1a hashing: unlike std's hasher it gives the same number on every
//! build, so a laid route's fingerprint saved in a file stays true, and a
//! key handed to a client means the same thing when it comes back.

use uuid::Uuid;

/// A hash being worked out. What each `eat` does to it is fixed: route
/// fingerprints made with it are saved in files.
pub(crate) struct Fnv(u64);

impl Fnv {
    pub(crate) fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn byte(&mut self, byte: u8) {
        self.0 ^= u64::from(byte);
        self.0 = self.0.wrapping_mul(0x100_0000_01b3);
    }

    pub(crate) fn eat(&mut self, value: u64) {
        value.to_le_bytes().into_iter().for_each(|b| self.byte(b));
    }

    /// A length or coordinate, to the micron's thousandth.
    pub(crate) fn eat_mm(&mut self, value: f64) {
        self.eat((value * 1e6).round() as i64 as u64);
    }

    pub(crate) fn eat_bytes(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.byte(*b));
    }

    /// Text, and where it ends.
    pub(crate) fn eat_text(&mut self, text: &str) {
        text.bytes().for_each(|b| self.byte(b));
        self.eat(text.len() as u64);
    }

    pub(crate) fn eat_id(&mut self, id: Uuid) {
        id.into_bytes().into_iter().for_each(|b| self.byte(b));
    }

    pub(crate) fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_fnv_1a() {
        assert_eq!(Fnv::new().finish(), 0xcbf2_9ce4_8422_2325);
        let mut hash = Fnv::new();
        "foobar".bytes().for_each(|b| hash.byte(b));
        assert_eq!(hash.finish(), 0x85944171f73967e8);
    }

    #[test]
    fn what_is_eaten_apart_differs() {
        let of = |texts: &[&str]| {
            let mut hash = Fnv::new();
            texts.iter().for_each(|text| hash.eat_text(text));
            hash.finish()
        };
        assert_ne!(of(&["ab", "c"]), of(&["a", "bc"]));
        assert_eq!(of(&["ab", "c"]), of(&["ab", "c"]));
    }
}
