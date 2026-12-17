//! A control of a Console form, named for messages and found by its selectors.

/// A control of a Console page: a field, a checkbox, a button, a link, or a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    /// What a message calls it, as in `the Console page has no {name}`.
    pub name: &'static str,
    /// CSS selectors, in order: the first that matches a visible element is used. They select by
    /// the attributes the page's code sets (`formcontrolname`, `debug-id`, roles), never by text.
    pub selectors: &'static [&'static str],
}
