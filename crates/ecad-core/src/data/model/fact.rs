//! What a part's datasheet says about its pins, as saved in the part.
//! [`crate::knowledge`] reads facts from text and checks the schematic
//! against them.

use serde::{Deserialize, Serialize};

/// One thing a part's datasheet says, about some of its pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    #[serde(flatten)]
    pub what: What,
    /// The pins it's about, by number.
    pub pins: Vec<i32>,
    /// Where it comes from: a datasheet section, table or page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

// Values are finite (the parser keeps no NaN), so equality is total.
impl Eq for Fact {}
impl Eq for What {}

/// What a [`Fact`] says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    /// A capacitor of `farads` from each pin to ground, within `within`
    /// millimetres of it on the board.
    Decoupling {
        farads: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within: Option<f64>,
    },
    /// A crystal's load capacitor of `farads` from each pin to ground.
    Load { farads: f64 },
    /// A resistor from the pin to a supply.
    PullUp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ohms: Option<f64>,
    },
    /// A resistor from the pin to ground.
    PullDown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ohms: Option<f64>,
    },
    /// The voltage the pin may see: at most `max`, at least `min`.
    Rated {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        max: f64,
    },
    /// The supply voltage the pin works with.
    Supply { min: f64, max: f64 },
}
