//! Whether a drawing's nets are drawn in colours, and by what.
//! [`crate::net_tints`] says which net takes which.

use serde::{Deserialize, Serialize};

/// How the drawing's nets are coloured.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetColours {
    /// Every net in ink.
    #[default]
    Off,
    /// Each net by its class.
    ByClass,
    /// Each power net (rail) its own colour.
    ByRail,
}

impl NetColours {
    pub const ALL: [NetColours; 3] = [NetColours::Off, NetColours::ByClass, NetColours::ByRail];

    pub fn name(self) -> &'static str {
        match self {
            NetColours::Off => "Off",
            NetColours::ByClass => "Class",
            NetColours::ByRail => "Rail",
        }
    }

    pub fn is_off(&self) -> bool {
        *self == NetColours::Off
    }
}
