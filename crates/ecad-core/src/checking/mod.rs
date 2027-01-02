//! The sixth layer: what's wrong with a drawing or a footprint. It uses every
//! layer but [`jobs`](crate::jobs). Not called `checks`, as it holds a module
//! of that name.

pub mod checks;
pub mod courtyard;
pub mod design_check;
pub mod dfm;
pub mod footprint_check;
pub mod pad_gaps;
pub mod pour_joins;
pub mod return_path;
pub mod sizes;
