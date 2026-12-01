//! The files a project holds: `droidless.yml`, `play/app.yml`, and the parts a store command
//! works on.

mod app;
mod csv;
mod image;
mod layout;
mod lock;
mod parts;
mod project;
mod text;
mod tree;
mod validate;

/// What a parse refusal tells the user to do.
const FIX: &str = "fix the YAML and use only the documented keys";

pub use app::{APP_FILE, AppFile, Availability, Contact, load_app, package_conflict};
pub use csv::{CsvProblem, csv_rows};
pub use image::{ImageFile, ImageFormat, ImageInfo, ImageKind, image_info, sha256_hex};
pub use layout::{DATA_SAFETY, PLAY_DIR, image_name, owner};
pub use lock::{
    DATA_SAFETY_LOCK, MEDIA_LOCK, MediaLock, parse_data_safety_lock, render_data_safety_lock,
};
pub use parts::{Part, Parts, WebPart};
pub use project::{
    BuildNumber, ClosedTrack, GradleSection, MAX_VERSION_CODE, PROJECT_FILE, ProjectFile,
    ProjectType, ReleaseSection, ReleaseStatus, SigningSection, TesterSet, TestingSection,
    load_project,
};
pub use text::{RELEASE_NOTES_LIMIT, TextField, TextFile, char_count, normalise, text_file_bytes};
pub use tree::{DataSafetyFile, LocaleDir, PlayDir, Unread, UnreadWhy, load};
pub use validate::{Finding, Severity, data_safety_findings, errors, is_locale_code, validate};
