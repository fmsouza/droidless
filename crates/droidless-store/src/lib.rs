//! The listing as files: the plan of a change to Play and its rendering as a diff.

mod build;
mod plan;
mod remote;
mod render;

#[cfg(test)]
mod fixture_test;

pub use build::{PlanOptions, plan};
pub use plan::{Action, FieldChange, NotChecked, RemoteOnly, StoreChange, StorePlan};
pub use remote::{Remote, read_remote};
pub use render::{RenderOptions, line_diff, render};
