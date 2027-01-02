//! The rules Design Check applies, each with a plain reason it matters.

/// Which rule a problem breaks.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    // The schematic.
    UnconnectedPin,
    LonePin,
    WiredNoConnect,
    FightingOutputs,
    Unsupplied,
    GroundOnPower,
    NoGroundSymbol,
    Unnumbered,
    DuplicateReference,
    LooseWireEnd,
    LooseLabel,
    NotOnBus,
    UnnamedBusEntry,
    RoleClash,
    NeedNotMet,
    OverRating,
    WrongRail,
    // The board.
    NarrowForFab,
    NarrowForNet,
    TooClose,
    Unrouted,
    OffBoard,
    TrackOffBoard,
    MissingFootprint,
    CourtyardOverlap,
    ViaSpan,
    TooLong,
    TooShort,
    PairSkew,
    ReturnPath,
    // Manufacturing (DFM).
    AcidTrap,
    Sliver,
    SilkOnPad,
    NearEdge,
    /// Something inside a keep-out area that keeps it out.
    InKeepout,
    /// A hole cut in the board that crosses its edge or another.
    CutoutClash,
    /// A hole cut in the board narrower than the fab can mill.
    NarrowCutout,
    /// A keep-out that stood for a hole, from before the board could have any.
    HoleNotCut,
    /// A hole smaller than the fab can drill.
    SmallHole,
    /// A via narrower than the fab can make.
    SmallVia,
    /// Too little copper round a plated hole.
    ThinRing,
    /// A pad too near a hole with no copper of its own.
    PadByHole,
    /// Too thin a strip of solder mask between two pads.
    ThinMask,
    /// A supply pad joined to its pour by one spoke and nothing else.
    WeakJoin,
}

impl Rule {
    /// A short name, the start of a problem's key.
    pub fn slug(self) -> &'static str {
        match self {
            Self::UnconnectedPin => "unconnected",
            Self::LonePin => "lone-pin",
            Self::WiredNoConnect => "wired-no-connect",
            Self::FightingOutputs => "fighting-outputs",
            Self::Unsupplied => "unsupplied",
            Self::GroundOnPower => "ground-on-power",
            Self::NoGroundSymbol => "no-ground-symbol",
            Self::Unnumbered => "unnumbered",
            Self::DuplicateReference => "duplicate",
            Self::LooseWireEnd => "loose-wire",
            Self::LooseLabel => "loose-label",
            Self::NotOnBus => "not-on-bus",
            Self::UnnamedBusEntry => "unnamed-bus-entry",
            Self::RoleClash => "role-clash",
            Self::NeedNotMet => "need-not-met",
            Self::OverRating => "over-rating",
            Self::WrongRail => "wrong-rail",
            Self::NarrowForFab => "narrow-fab",
            Self::NarrowForNet => "narrow-net",
            Self::TooClose => "too-close",
            Self::Unrouted => "unrouted",
            Self::OffBoard => "off-board",
            Self::TrackOffBoard => "track-off-board",
            Self::MissingFootprint => "missing-footprint",
            Self::CourtyardOverlap => "courtyard",
            Self::ViaSpan => "via-span",
            Self::TooLong => "too-long",
            Self::TooShort => "too-short",
            Self::PairSkew => "pair-skew",
            Self::ReturnPath => "return-path",
            Self::AcidTrap => "acid-trap",
            Self::Sliver => "sliver",
            Self::SilkOnPad => "silk-on-pad",
            Self::NearEdge => "near-edge",
            Self::InKeepout => "in-keep-out",
            Self::CutoutClash => "cut-out-clash",
            Self::NarrowCutout => "narrow-cut-out",
            Self::HoleNotCut => "hole-not-cut",
            Self::SmallHole => "small-hole",
            Self::SmallVia => "small-via",
            Self::ThinRing => "thin-ring",
            Self::PadByHole => "pad-by-hole",
            Self::ThinMask => "thin-mask",
            Self::WeakJoin => "weak-join",
        }
    }

    /// Why the rule matters, in plain words.
    pub fn why(self) -> &'static str {
        match self {
            Self::UnconnectedPin => {
                "Wired to nothing. An input left floating can pick up noise; \
                 mark it not connected if it's meant to be open."
            }
            Self::LonePin => {
                "Its net reaches no other pin, so the wire or label goes nowhere; \
                 often a label name typed differently."
            }
            Self::WiredNoConnect => {
                "Marked not connected (✕), yet a wire or label joins it to a net."
            }
            Self::FightingOutputs => {
                "Outputs on one net drive against each other: the level is \
                 undefined and a part may be damaged."
            }
            Self::Unsupplied => {
                "Power pins with nothing supplying them: no power symbol and no \
                 output drives the net."
            }
            Self::GroundOnPower => "A ground pin on a net with a power symbol shorts the supply.",
            Self::NoGroundSymbol => {
                "Ground pins joined, but no ground symbol says the net is ground, \
                 so it won't join ground elsewhere."
            }
            Self::Unnumbered => "Parts need numbers (R1, U2) for the BOM and the board.",
            Self::DuplicateReference => {
                "Two parts share a reference, so the BOM and the board can't tell \
                 them apart."
            }
            Self::LooseWireEnd => "A wire end touching nothing; it may be meant to reach a pin.",
            Self::LooseLabel => "A net label off any wire or pin names nothing.",
            Self::NotOnBus => {
                "A wire leaving a bus carries a net the bus's name doesn't list: \
                 a member misnamed, or the bus's name missing one."
            }
            Self::RoleClash => {
                "Two parts' interface pins share a net in roles that don't meet \
                 (SDA on SCL, or two UART outputs): usually a crossed or swapped wire."
            }
            Self::NeedNotMet => {
                "The part's datasheet asks for something around it (a decoupling \
                 capacitor, a pull-up) that the schematic doesn't have."
            }
            Self::OverRating => {
                "A pin on a net above the voltage its datasheet allows; the part \
                 may be damaged."
            }
            Self::WrongRail => {
                "A supply pin on a rail outside the range its datasheet says the \
                 part works over."
            }
            Self::UnnamedBusEntry => {
                "A wire leaving a bus joins nothing until a net label names the \
                 member it carries."
            }
            Self::NarrowForFab => "Narrower than the fab can make; it may be refused or break.",
            Self::NarrowForNet => "Narrower than the net's rules want for the current it carries.",
            Self::TooClose => {
                "Copper of two nets closer than their rules or the fab allow; it \
                 may short or arc."
            }
            Self::Unrouted => "Pads on one net not yet joined by copper.",
            Self::OffBoard => "Outside the board's edge, so it won't be made.",
            Self::TrackOffBoard => "Copper past the board's edge is cut off or shorts at the edge.",
            Self::MissingFootprint => {
                "Its footprint isn't in the library, so the part has no pads."
            }
            Self::CourtyardOverlap => {
                "Two parts' keep-out areas overlap: they may not fit, or be hard \
                 to assemble."
            }
            Self::ViaSpan => {
                "A blind or buried via between layers the board doesn't have \
                 (after its layer count went down, say): it joins nothing."
            }
            Self::TooLong => {
                "Routed longer than the schematic's length limit for the net: \
                 timing or signal quality may suffer."
            }
            Self::TooShort => {
                "Routed shorter than the schematic's shortest length for the \
                 net: it's meant to arrive with others, so it needs meanders."
            }
            Self::PairSkew => {
                "A differential pair's two nets should be routed the same length, \
                 or the signal arrives skewed."
            }
            Self::ReturnPath => {
                "A fast signal's current returns in the plane right beneath its \
                 track. Crossing a split in the plane, or running off it, sends \
                 that current the long way round: the signal rings and radiates."
            }
            Self::AcidTrap => {
                "A track meeting another, or a pad or via, at a sharp angle \
                 leaves a narrow wedge where etchant pools and eats into the \
                 copper. The board's Teardrops fill it."
            }
            Self::Sliver => {
                "A piece of pour thinner than the fab's narrowest track may \
                 not etch cleanly, or peel off and short something."
            }
            Self::SilkOnPad => {
                "Silkscreen isn't printed on a pad's bare copper, so part of \
                 this drawing will be missing."
            }
            Self::NearEdge => {
                "Copper closer to the board's edge than the fab allows may be \
                 cut or exposed when the board is routed out."
            }
            Self::InKeepout => {
                "A keep-out marks where this must not go: under an antenna, \
                 round a hole or where something mounts."
            }
            Self::CutoutClash => {
                "A cut-out must be wholly inside the board and apart from the \
                 others, or the fab can't tell what to cut."
            }
            Self::NarrowCutout => {
                "The fab cuts holes with a round mill, and can't make one \
                 narrower than its smallest."
            }
            Self::HoleNotCut => {
                "An older eCad brought a KiCad board's holes in as keep-outs, \
                 which aren't cut when the board is made."
            }
            Self::SmallHole => "Smaller than the fab can drill; the board may be refused.",
            Self::SmallVia => "Narrower than the fab can make; the board may be refused.",
            Self::ThinRing => {
                "The drill wanders a little, and with so little copper round \
                 the hole it can break out of the side, leaving a bad joint."
            }
            Self::PadByHole => {
                "Drilling the hole can tear copper this near it. If both are in \
                 one footprint, it's the footprint that needs changing, unless \
                 the part's maker draws it so."
            }
            Self::ThinMask => {
                "Too thin a strip isn't printed, or comes off, and then solder \
                 can run from one pad to the other and short them."
            }
            Self::WeakJoin => {
                "All the pad's current goes through one spoke, and nothing else \
                 joins it. Clear some room round it for more, or add a track or \
                 a via."
            }
        }
    }

    /// The problem's key: the rule and what it's about, stable across
    /// edits that don't change what it's about.
    pub fn key(self, about: impl std::fmt::Display) -> String {
        format!("{}:{about}", self.slug())
    }
}
