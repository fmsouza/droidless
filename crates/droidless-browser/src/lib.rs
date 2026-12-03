//! The browser the Play Console steps drive: finding the installed Chrome, Chromium, Edge or Brave.

mod find;

pub use find::{BrowserKind, BrowserPath, find_browser};
