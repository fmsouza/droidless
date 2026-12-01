//! The listing as files: the plan of a change to Play and its rendering as a diff.

mod plan;
mod render;

pub use plan::{Action, FieldChange, NotChecked, RemoteOnly, StoreChange, StorePlan};
pub use render::{RenderOptions, line_diff, render};
