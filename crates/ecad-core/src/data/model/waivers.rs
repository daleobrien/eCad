//! Problems accepted on purpose. A waiver names a Design Check problem by
//! its key and says why it's fine; it's saved with the drawing, and Check
//! lists the problem under Waived rather than switching it off.

use serde::{Deserialize, Serialize};

use super::Drawing;

/// A problem accepted, with the reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiver {
    /// The problem's key (see [`crate::checks::Issue::key`]).
    pub key: String,
    pub reason: String,
}

impl Drawing {
    /// The waiver for problem `key`, if it has one.
    pub fn waiver(&self, key: &str) -> Option<&Waiver> {
        self.waivers.iter().find(|w| w.key == key)
    }

    /// Waive problem `key` with `reason`, or change its reason. Returns
    /// whether anything changed.
    pub fn waive(&mut self, key: &str, reason: &str) -> bool {
        let reason = reason.trim();
        match self.waivers.iter_mut().find(|w| w.key == key) {
            Some(w) if w.reason == reason => false,
            Some(w) => {
                w.reason = reason.to_string();
                true
            }
            None => {
                self.waivers.push(Waiver {
                    key: key.to_string(),
                    reason: reason.to_string(),
                });
                true
            }
        }
    }

    /// Take the waiver off problem `key`. Returns whether it had one.
    pub fn unwaive(&mut self, key: &str) -> bool {
        let before = self.waivers.len();
        self.waivers.retain(|w| w.key != key);
        self.waivers.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waive_change_and_unwaive() {
        let mut d = Drawing::default();
        assert!(d.waive("unconnected:U1-3", "spare input, tied in firmware"));
        assert_eq!(
            d.waiver("unconnected:U1-3").map(|w| w.reason.as_str()),
            Some("spare input, tied in firmware")
        );
        assert!(!d.waive("unconnected:U1-3", "spare input, tied in firmware "));
        assert!(d.waive("unconnected:U1-3", "not fitted"));
        assert_eq!(d.waivers.len(), 1);
        assert!(d.unwaive("unconnected:U1-3"));
        assert!(!d.unwaive("unconnected:U1-3"));
        assert!(d.waiver("unconnected:U1-3").is_none());
    }
}
