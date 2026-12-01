//! The files a project holds: `droidless.yml`, `play/app.yml`, and the parts a store command
//! works on.

mod app;
mod parts;
mod project;

/// What a parse refusal tells the user to do.
const FIX: &str = "fix the YAML and use only the documented keys";

pub use app::{APP_FILE, AppFile, Availability, Contact, load_app, package_conflict};
pub use parts::{Part, Parts, WebPart};
pub use project::{
    BuildNumber, ClosedTrack, GradleSection, PROJECT_FILE, ProjectFile, ProjectType,
    ReleaseSection, ReleaseStatus, SigningSection, TesterSet, TestingSection, load_project,
};
