//! The browser the Play Console steps drive: finding the installed Chrome, Chromium, Edge or Brave,
//! and speaking the DevTools protocol to it over a pipe.

mod cdp;
mod find;

pub use cdp::Cdp;
pub use find::{BrowserKind, BrowserPath, find_browser};
