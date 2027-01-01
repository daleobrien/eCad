//! The fourth layer: copper worked out from copper (pours, rounded corners,
//! teardrops), and what it comes to. It uses [`base`](crate::base),
//! [`data`](crate::data) and [`reading`](crate::reading).
//!
//! Copper's room cut out of a layer's free space or a pour is in `base`, as
//! [`cutout`](crate::cutout).

pub mod corners;
pub mod derived;
pub mod expand;
pub(crate) mod own_pad;
pub mod pour;
pub(crate) mod square_entry;
pub mod teardrop;
pub mod track_electrical;
pub mod trim;
pub(crate) mod wedge;
