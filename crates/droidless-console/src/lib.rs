//! The Play Console steps: a `Console` that reads through calls inside the Console page and
//! writes through the Console's own forms, its page form `PageConsole`, and, behind the feature
//! `testing`, the `ScriptedConsole` the commands' tests drive; and the `Session`, the browser
//! profile a person signed in on, that the commands drive.

#[cfg(any(test, feature = "testing"))]
pub mod answers;
mod apps;
mod console;
mod control;
#[cfg(any(test, feature = "testing"))]
mod fake;
mod operation;
mod ops;
mod page_console;
mod rpc;
mod session;
mod web_parts;
mod wire;

pub use apps::{AppSummary, app_id, app_summaries};
pub use console::Console;
pub use control::Control;
#[cfg(any(test, feature = "testing"))]
pub use fake::{ConsoleAction, ScriptedConsole};
pub use operation::{Operation, Probe, probe, write_and_verify, write_verified};
pub use ops::ads::Ads;
pub use ops::app_access::{Access, AppAccess, ReviewerLogin};
pub use ops::content_rating::{AuthorityRating, ContentRating, Rating};
pub use ops::countries::{Countries, country_codes, country_name};
pub use ops::create_app::{CreateApp, Prepared, Term};
pub use ops::data_safety::{export_data_safety, probe_data_safety_export};
pub use ops::email_lists::{CreateEmailList, EmailList, email_lists};
pub use ops::invite::{APP_PERMISSIONS, Invitation, InviteAccount};
pub use ops::policy::{Policy, PolicyAnswer, PolicyId};
pub use ops::privacy_policy::PrivacyPolicy;
pub use ops::publishing::{
    Managed, Pending, Publishing, probe_publishing, read_publishing, send_for_review,
};
pub use ops::settings::{
    Category, StoreSettings, Tag, TagList, Tags, category_id, category_name, read_store_settings,
    read_tag_cache, tag_cache, write_tag_cache,
};
pub use ops::target_audience::{Audience, TargetAudience};
pub use ops::track_testers::{ConsoleTrack, TrackLists, console_track, console_tracks};
pub use page_console::PageConsole;
pub use rpc::{Host, Rpc, app_ref};
pub use session::{DeveloperRef, Session, SessionFile, profile_dir, remove_session, session_file};
pub use web_parts::{ConsoleWebParts, WebOptions};
pub use wire::{Any, Message};
