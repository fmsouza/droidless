//! The browser the Play Console steps drive: finding the installed Chrome, Chromium, Edge or Brave,
//! starting it on droidless's own profile, and speaking the DevTools protocol to one of its pages
//! over a pipe.

mod cdp;
#[cfg(any(test, feature = "testing"))]
mod fake;
mod find;
mod launch;
mod page;
mod trace;
mod window;

pub use cdp::Cdp;
#[cfg(any(test, feature = "testing"))]
pub use fake::ScriptedPage;
pub use find::{BrowserKind, BrowserPath, check_session_system, find_browser};
pub use launch::{Browser, LaunchOptions};
pub use page::{BrowserPage, Page};
pub use trace::TraceSink;
pub use window::run_window;
