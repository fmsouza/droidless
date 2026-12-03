//! The Play Console steps: a `Console` that reads through calls inside the Console page and
//! writes through the Console's own forms, its page form `PageConsole`, and, behind the feature
//! `testing`, the `ScriptedConsole` the commands' tests drive; and the `Session`, the browser
//! profile a person signed in on, that the commands drive.

mod console;
mod control;
#[cfg(any(test, feature = "testing"))]
mod fake;
mod page_console;
mod rpc;
mod session;
mod wire;

pub use console::Console;
pub use control::Control;
#[cfg(any(test, feature = "testing"))]
pub use fake::{ConsoleAction, ScriptedConsole};
pub use page_console::PageConsole;
pub use rpc::{Host, Rpc, app_ref};
pub use session::{DeveloperRef, Session, SessionFile, profile_dir, remove_session, session_file};
pub use wire::{Any, Message};
