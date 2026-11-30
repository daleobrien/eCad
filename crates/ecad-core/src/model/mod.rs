//! The drawing model.
//!
//! The Swift app kept `NSBezierPath` subclasses inside part objects; here
//! everything is plain data so that saving, undo and copy/paste come for free.
//!
//! This is the new file format: struct field names are snake_case and enum
//! values keep their original CamelCase spellings, which is what
//! `Tools/ecad_convert.py` writes.
//!
//! - `color` — [`RGBA`]
//! - `item` — [`Primitive`] and its kinds and styles
//! - `part` — [`Part`], [`PartInfo`] and [`LibraryLink`]
//! - `drawing` — [`Page`], [`Drawing`] and the saved view

mod color;
mod drawing;
mod item;
mod pages;
mod part;

pub use self::color::RGBA;
pub use self::drawing::{
    number_parts, Drawing, InspectorTab, LibraryList, Page, PageView, SheetSize, Size, TitleBlock,
    ViewState,
};
pub use self::item::{LabelField, NetStyle, PinType, Primitive, PrimitiveKind};
pub use self::part::{ExplodedPart, LibraryLink, Part, PartField, PartInfo};

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::Board;
use crate::geometry::Pt;
use crate::line_style::LineStyle;
use crate::primitive::Transform;
