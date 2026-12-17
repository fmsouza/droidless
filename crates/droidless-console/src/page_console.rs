//! The `Console` on a browser page: reads as one `fetch` inside the page, forms through their
//! controls' selectors.
//!
//! Every script droidless runs in the page is built here from a control's selectors and a
//! value passed as a JSON literal; a secret goes only as the argument of `call_with_secret`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_browser::Page;
use droidless_core::{Clock, Error, Result, Secret, Sleeper, Stage, quoted};
use serde_json::{Value, json};

use crate::rpc::{CONSOLE_FIX, SIGN_IN_FIX};
use crate::{Console, Control, Rpc};

/// What marks each script, for a test's `ScriptedPage`.
pub(crate) const LOCATE: &str = "droidless: locate";
pub(crate) const DIALOG: &str = "droidless: dialog";
pub(crate) const FILL: &str = "droidless: fill";
pub(crate) const SAVED: &str = "droidless: saved";
pub(crate) const MARK: &str = "droidless: mark";
pub(crate) const TEXT: &str = "droidless: text";

/// The next control of a tour (a carousel that only introduces a page), which `press` and
/// `wait_saved` press until the tour goes. A dialog without one, or without `TOUR_MARK`, stops
/// the step. The controls are
/// those of the Publishing overview's first-visit carousel (the research document's "Forms → The
/// tour"); a tour without them stops the step as any other dialog does.
const TOUR_CLOSE: &[&str] = &[
    r#"[debug-id="desktop-navigation-next-button"]"#,
    r#"[debug-id="next-button"]"#,
];

/// What only the tour holds: its pagination circles. A dialog is the tour only when it holds
/// them; any other dialog with a next control (a stepper's, whose last step saves) is refused
/// ("Ruling (Task 17, I2)").
const TOUR_MARK: &[&str] = &[r#"[debug-id="pagination-circle"]"#];

/// What the Console's confirmation after a save holds, all of them: since 2026-12 a save ends in
/// "Go to Publishing overview?" (a message, Yes to go there, No), not in a snackbar. Only
/// `wait_saved` takes a dialog of this shape as the save done; anywhere else it is refused as any
/// other dialog. The read-back after the save still decides whether the value landed.
const CONFIRMATION_MARK: &[&str] = &[
    r#"[debug-id="message"]"#,
    r#"[debug-id="yes-button"]"#,
    r#"[debug-id="no-button"]"#,
];

/// The confirmation's close control, which leaves the page where it is.
const CONFIRMATION_CLOSE: &[&str] = &[
    r#"[debug-id="close-icon-button"] button"#,
    r#"[debug-id="close-icon-button"]"#,
];

/// The host of Google's sign-in, where a session that is gone or challenged lands.
pub(crate) const SIGN_IN_HOST: &str = "accounts.google.com";

/// How long a checkbox has to show its new state once clicked, and how often it is read.
const CHECK_WAIT: Duration = Duration::from_secs(5);
const CHECK_POLL: Duration = Duration::from_millis(100);

/// How long a form's control has to show once its page has loaded, and how often droidless looks
/// ("Ruling (Task 11, I3, form wait)").
const FORM_WAIT: Duration = Duration::from_secs(20);
const FORM_POLL: Duration = Duration::from_millis(250);

/// How many times a tour's next control is pressed before droidless gives up on it, and how long
/// a press has to turn the page or close the tour before droidless looks again.
pub(crate) const TOUR_PRESSES: usize = 10;
const TOUR_STEP: Duration = Duration::from_millis(500);

/// How long the Console has to confirm a save.
const SAVED_WAIT: Duration = Duration::from_secs(30);

/// How long a download has to finish.
const DOWNLOAD_WAIT: Duration = Duration::from_secs(120);

/// The helpers every form script starts with. `first` gives the first selector, in order, that
/// matches a visible element; `fresh` the first visible element of the selectors that `press` did
/// not mark as already showing; `dialog` the first visible dialog that holds none of `expected`,
/// with its next control and whether it holds the tour's pagination circles.
const PRELUDE: &str = r#"
const visible = (el) => {
  const box = el.getBoundingClientRect();
  return box.width > 0 && box.height > 0 && getComputedStyle(el).visibility !== "hidden";
};
const first = (selectors) => {
  for (let i = 0; i < selectors.length; i++) {
    for (const el of document.querySelectorAll(selectors[i])) {
      if (visible(el)) return {index: i, el};
    }
  }
  return null;
};
const fresh = (selectors) => {
  for (const s of selectors) {
    for (const el of document.querySelectorAll(s)) {
      if (visible(el) && !el.hasAttribute("data-droidless-seen")) return el;
    }
  }
  return null;
};
const centre = (el) => {
  const box = el.getBoundingClientRect();
  return {x: box.left + box.width / 2, y: box.top + box.height / 2};
};
const checkedOf = (el) => {
  const input = el.matches("input") ? el : el.querySelector("input[type=checkbox], input[type=radio]");
  if (input) return input.checked;
  const aria = el.getAttribute("aria-checked");
  return aria === null ? null : aria === "true";
};
const setValue = (el, text) => {
  const field = el.matches("input, textarea") ? el : el.querySelector("input, textarea");
  if (!field) throw new Error("the control holds no input or textarea");
  field.focus();
  const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value").set.call(field, text);
  field.dispatchEvent(new Event("input", {bubbles: true}));
  field.dispatchEvent(new Event("change", {bubbles: true}));
};
const dialog = (expected, tour, circles, confirmation = null) => {
  for (const box of document.querySelectorAll("[role=dialog], mat-dialog-container")) {
    if (!visible(box)) continue;
    if (expected.some((s) => box.matches(s) || box.querySelector(s) !== null)) continue;
    if (confirmation && confirmation.marks.every((s) => box.querySelector(s) !== null)) {
      for (const s of confirmation.close) {
        const close = [...box.querySelectorAll(s)].find(visible);
        if (close) return {state: "saved", ...centre(close)};
      }
    }
    const marked = circles.some((s) => box.querySelector(s) !== null);
    for (const s of tour) {
      const next = [...box.querySelectorAll(s)].find(visible);
      if (next) return {state: "next", circles: marked, ...centre(next)};
    }
    return {state: "dialog", text: (box.innerText || "").slice(0, 400)};
  }
  return {state: "none"};
};
"#;

/// The `Console` driven through one page of a browser.
#[derive(Debug)]
pub struct PageConsole<P: Page> {
    page: P,
    developer: String,
    /// The notice the Console shows once a save is done.
    saved: Control,
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
    /// Where `open` puts its path: the developer's pages.
    pages: String,
    /// What replaces a read's host, for the real-browser test.
    rpc_origin: Option<String>,
    /// The path `open` was last given, for messages.
    opened: Option<String>,
}

/// A control's element, as the locate script found it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Found {
    index: usize,
    x: f64,
    y: f64,
    checked: Option<bool>,
}

/// A dialog in the way of a step.
enum Dialog {
    None,
    /// A tour, and the centre of its close control.
    Tour(f64, f64),
    /// The confirmation after a save, and the centre of its close control.
    Saved(f64, f64),
    /// Any other dialog, with its text when the page gave it.
    Unexpected(Option<String>),
}

impl<P: Page> PageConsole<P> {
    /// The Console of `developer` on `page`; `saved` is the notice its saves show.
    pub fn new(
        page: P,
        developer: String,
        saved: Control,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Self {
        let pages = format!("https://play.google.com/console/u/0/developers/{developer}/");
        Self {
            page,
            developer,
            saved,
            clock,
            sleeper,
            pages,
            rpc_origin: None,
            opened: None,
        }
    }

    /// Closes the page, and the browser that holds it.
    pub fn close(self) -> Result<()> {
        Box::new(self.page).close()
    }

    /// Opens pages below `pages` and sends reads to `rpc_origin`: the fixture Console, used by
    /// the browser tests, which run on Unix only.
    #[cfg(all(test, unix))]
    pub(crate) fn at_fixtures(mut self, pages: String, rpc_origin: String) -> Self {
        self.pages = pages;
        self.rpc_origin = Some(rpc_origin);
        self
    }

    /// Refuses when the page is on Google's sign-in: the session is gone or challenged.
    fn guard(&mut self) -> Result<()> {
        let url = self.page.url()?;
        if host(&url) == Some(SIGN_IN_HOST) {
            return Err(challenge());
        }
        Ok(())
    }

    /// A wait's error, or the challenge when the page went to Google's sign-in meanwhile: a
    /// session that ends during a save or a download is exit 24, not a timeout.
    fn waited(&mut self, error: Error) -> Error {
        match self.page.url() {
            Ok(url) if host(&url) == Some(SIGN_IN_HOST) => challenge(),
            _ => error,
        }
    }

    /// Marks the saved notices on the page now, so `wait_saved` waits for one that comes after.
    /// Material shows each message in an element of its own, so a new notice has no mark.
    fn mark_notices(&mut self) -> Result<()> {
        let notice = selectors(self.saved.selectors);
        let script = format!(
            "/* {MARK} */ (() => {{ \
             for (const s of {notice}) {{ \
             for (const el of document.querySelectorAll(s)) el.setAttribute(\"data-droidless-seen\", \"\"); }} \
             return null; }})()"
        );
        self.page.evaluate(&script).map(drop)
    }

    /// The first visible element of `selectors` (a JavaScript array literal), scrolled to the
    /// middle of the view when `scroll`.
    fn locate(&mut self, selectors: &Value, scroll: bool) -> Result<Option<Found>> {
        let script = format!(
            "/* {LOCATE} */ (() => {{ {PRELUDE} \
             const found = first({selectors}); \
             if (!found) return null; \
             if ({scroll}) found.el.scrollIntoView({{block: \"center\", inline: \"center\"}}); \
             return {{index: found.index, ...centre(found.el), checked: checkedOf(found.el)}}; \
             }})()"
        );
        let answer = self.page.evaluate(&script)?;
        if answer.is_null() {
            return Ok(None);
        }
        let index = answer.get("index").and_then(Value::as_u64);
        let x = answer.get("x").and_then(Value::as_f64);
        let y = answer.get("y").and_then(Value::as_f64);
        let checked = answer.get("checked").and_then(Value::as_bool);
        match (index.and_then(|i| usize::try_from(i).ok()), x, y) {
            (Some(index), Some(x), Some(y)) => Ok(Some(Found {
                index,
                x,
                y,
                checked,
            })),
            _ => Err(odd_answer()),
        }
    }

    /// The element of `selectors`, or the refusal naming the control `name`.
    fn require(&mut self, name: &str, selectors: &Value, scroll: bool) -> Result<Found> {
        self.locate(selectors, scroll)?.ok_or_else(|| missing(name))
    }

    /// The first visible dialog that holds none of `expected` (a JavaScript array literal of
    /// selectors): the tour only when it holds both a next control and the tour's pagination
    /// circles.
    fn dialog(&mut self, expected: &Value) -> Result<Dialog> {
        self.dialog_after(expected, false)
    }

    /// As [`PageConsole::dialog`]; after a save (`saved`), a dialog of the confirmation's shape
    /// is that confirmation, with the centre of its close control.
    fn dialog_after(&mut self, expected: &Value, saved: bool) -> Result<Dialog> {
        let tour = selectors(TOUR_CLOSE);
        let circles = selectors(TOUR_MARK);
        let confirmation = if saved {
            json!({"marks": CONFIRMATION_MARK, "close": CONFIRMATION_CLOSE})
        } else {
            Value::Null
        };
        let script = format!(
            "/* {DIALOG} */ (() => {{ {PRELUDE} return dialog({expected}, {tour}, {circles}, {confirmation}); }})()"
        );
        let answer = self.page.evaluate(&script)?;
        match answer.get("state").and_then(Value::as_str) {
            Some("none") => Ok(Dialog::None),
            Some("saved") if saved => match (
                answer.get("x").and_then(Value::as_f64),
                answer.get("y").and_then(Value::as_f64),
            ) {
                (Some(x), Some(y)) => Ok(Dialog::Saved(x, y)),
                _ => Err(odd_answer()),
            },
            Some("dialog") => Ok(Dialog::Unexpected(
                answer
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            )),
            Some("next") => match (
                answer.get("x").and_then(Value::as_f64),
                answer.get("y").and_then(Value::as_f64),
                answer.get("circles").and_then(Value::as_bool),
            ) {
                (Some(x), Some(y), Some(true)) => Ok(Dialog::Tour(x, y)),
                (Some(_), Some(_), Some(false)) => Ok(Dialog::Unexpected(None)),
                _ => Err(odd_answer()),
            },
            _ => Err(odd_answer()),
        }
    }

    /// Presses a tour's next control in the way of `expected` (selectors, as `dialog` takes them),
    /// page after page, until the tour goes; refuses any other dialog, and a tour still there
    /// after `TOUR_PRESSES` presses.
    fn clear_dialogs(&mut self, expected: &Value) -> Result<()> {
        let mut presses = 0;
        loop {
            match self.dialog(expected)? {
                Dialog::None => return Ok(()),
                Dialog::Unexpected(text) => return Err(unexpected_dialog(text.as_deref())),
                Dialog::Tour(..) if presses == TOUR_PRESSES => {
                    return Err(Error::new(
                        Stage::ConsoleShape,
                        format!("the Console's tour was still open after {TOUR_PRESSES} presses of its next control"),
                    )
                    .with_fix(CONSOLE_FIX));
                }
                Dialog::Tour(x, y) => {
                    self.page.click_at(x, y)?;
                    presses += 1;
                    self.sleeper.sleep(TOUR_STEP);
                }
                Dialog::Saved(..) => return Err(odd_answer()),
            }
        }
    }

    /// Reads the checkbox `name` of `selectors`, and clicks it only if its state differs from
    /// `on`.
    fn check(&mut self, name: &str, selectors: &Value, on: bool) -> Result<()> {
        self.guard()?;
        let found = self.require(name, selectors, true)?;
        match found.checked {
            None => Err(Error::new(
                Stage::ConsoleShape,
                format!("the {name} shows no checked state"),
            )
            .with_fix(CONSOLE_FIX)),
            Some(state) if state == on => Ok(()),
            Some(_) => {
                self.page.click_at(found.x, found.y)?;
                self.wait_checked(name, selectors, on)
            }
        }
    }

    /// Reads the checkbox every 100 ms until it shows `on`, for up to 5 s.
    fn wait_checked(&mut self, name: &str, selectors: &Value, on: bool) -> Result<()> {
        let start = self.clock.monotonic();
        loop {
            if self.require(name, selectors, false)?.checked == Some(on) {
                return Ok(());
            }
            if self.clock.monotonic().saturating_sub(start) >= CHECK_WAIT {
                return Err(Error::new(
                    Stage::ConsoleShape,
                    format!("the {name} did not change when droidless clicked it"),
                )
                .with_fix(CONSOLE_FIX));
            }
            self.sleeper.sleep(CHECK_POLL);
        }
    }

    /// The refusal at the end of a form wait: the page, as opened, `what` (exit 25).
    fn form_wait_over(&self, what: &str) -> Error {
        let page = self
            .opened
            .as_deref()
            .map_or_else(String::new, |path| format!(" {path}"));
        Error::new(
            Stage::ConsoleShape,
            format!("the Console page{page} {what}"),
        )
        .with_fix(CONSOLE_FIX)
    }

    /// Fills the control through `fill(field, value)`'s answer: the selector's index, or null.
    fn filled(control: &Control, answer: &Value) -> Result<()> {
        match answer {
            Value::Null => Err(missing(control.name)),
            Value::Number(_) => Ok(()),
            _ => Err(odd_answer()),
        }
    }
}

impl<P: Page> Console for PageConsole<P> {
    fn developer(&self) -> &str {
        &self.developer
    }

    fn read(&mut self, rpc: &Rpc) -> Result<Value> {
        self.guard()?;
        let script = rpc.script(self.rpc_origin.as_deref());
        let answer = self.page.evaluate(&script)?;
        rpc.answer(&answer)
    }

    /// The navigation may land on Google's sign-in, so the page is checked after it.
    fn open(&mut self, path: &str) -> Result<()> {
        let path = path.trim_start_matches('/');
        self.opened = Some(path.to_owned());
        let (path, fragment) = match path.split_once('#') {
            Some((path, fragment)) => (path, format!("#{fragment}")),
            None => (path, String::new()),
        };
        let join = if path.contains('?') { '&' } else { '?' };
        let url = format!("{}{path}{join}hl=en{fragment}", self.pages);
        self.page.navigate(&url)?;
        self.guard()
    }

    fn fill(&mut self, control: &Control, text: &str) -> Result<()> {
        self.guard()?;
        let selectors = selectors(control.selectors);
        let text = Value::from(text);
        let script = format!(
            "/* {FILL} */ (() => {{ {PRELUDE} \
             const found = first({selectors}); \
             if (!found) return null; \
             setValue(found.el, {text}); \
             return found.index; }})()"
        );
        let answer = self.page.evaluate(&script)?;
        Self::filled(control, &answer)
    }

    fn fill_secret(&mut self, control: &Control, text: &Secret) -> Result<()> {
        self.guard()?;
        let selectors = selectors(control.selectors);
        let function = format!(
            "function (secret) {{ /* {FILL} */ {PRELUDE} \
             const found = first({selectors}); \
             if (!found) return null; \
             setValue(found.el, secret); \
             return found.index; }}"
        );
        let answer = self.page.call_with_secret(&function, text)?;
        Self::filled(control, &answer)
    }

    /// Fills the field as `fill` does, which leaves it focused, then presses Enter.
    fn enter(&mut self, control: &Control, text: &str) -> Result<()> {
        self.fill(control, text)?;
        self.page.press_enter()
    }

    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()> {
        self.check(control.name, &selectors(control.selectors), on)
    }

    /// Each of the control's selectors, narrowed to the element whose `aria-label` is `label`.
    fn set_checked_labelled(&mut self, control: &Control, label: &str, on: bool) -> Result<()> {
        let narrowed = narrowed(control, &format!("[aria-label={}]", css_string(label)));
        let name = format!("{} labelled {}", control.name, css_string(label));
        self.check(&name, &narrowed, on)
    }

    /// Each of the control's selectors, narrowed to the elements whose `aria-label` ends with
    /// `label_end`; a dialog that holds one is the picker's own, not one in the way.
    fn pick(&mut self, control: &Control, label_end: &str) -> Result<()> {
        self.guard()?;
        let narrowed = narrowed(control, &format!("[aria-label$={}]", css_string(label_end)));
        self.clear_dialogs(&narrowed)?;
        let name = format!(
            "{} labelled \u{2026}{}",
            control.name,
            css_string(label_end)
        );
        let found = self.require(&name, &narrowed, true)?;
        self.page.click_at(found.x, found.y)
    }

    /// The saved notices already showing are marked just before the click (see `wait_saved`).
    fn press(&mut self, control: &Control) -> Result<()> {
        self.guard()?;
        let wanted = selectors(control.selectors);
        self.clear_dialogs(&wanted)?;
        let found = self.require(control.name, &wanted, true)?;
        self.mark_notices()?;
        self.page.click_at(found.x, found.y)
    }

    fn present(&mut self, control: &Control) -> Result<Option<usize>> {
        self.guard()?;
        Ok(self
            .locate(&selectors(control.selectors), false)?
            .map(|found| found.index))
    }

    /// Reads the first visible element's rendered text (`innerText`); nothing is clicked.
    fn text(&mut self, control: &Control) -> Result<String> {
        self.guard()?;
        let selectors = selectors(control.selectors);
        let script = format!(
            "/* {TEXT} */ (() => {{ {PRELUDE} \
             const found = first({selectors}); \
             return found ? found.el.innerText : null; }})()"
        );
        match self.page.evaluate(&script)? {
            Value::Null => Err(missing(control.name)),
            Value::String(text) => Ok(text.trim().to_owned()),
            _ => Err(odd_answer()),
        }
    }

    /// Looks for the control every 250 ms through the console's clock and sleeper, for up to
    /// 20 s.
    fn wait_for(&mut self, control: &Control) -> Result<usize> {
        let start = self.clock.monotonic();
        loop {
            if let Some(index) = self.present(control)? {
                return Ok(index);
            }
            if self.clock.monotonic().saturating_sub(start) >= FORM_WAIT {
                return Err(self.form_wait_over(&format!(
                    "showed no {} within {} s",
                    control.name,
                    FORM_WAIT.as_secs()
                )));
            }
            self.sleeper.sleep(FORM_POLL);
        }
    }

    /// Looks for the control every 250 ms through the console's clock and sleeper until it is
    /// gone, for up to 20 s.
    fn wait_gone(&mut self, control: &Control) -> Result<()> {
        let start = self.clock.monotonic();
        loop {
            if self.present(control)?.is_none() {
                return Ok(());
            }
            if self.clock.monotonic().saturating_sub(start) >= FORM_WAIT {
                return Err(self.form_wait_over(&format!(
                    "still showed the {} after {} s",
                    control.name,
                    FORM_WAIT.as_secs()
                )));
            }
            self.sleeper.sleep(FORM_POLL);
        }
    }

    /// Waits up to 30 s for a saved notice that was not showing when the last `press` clicked,
    /// or for a dialog: a tour is closed and the wait goes on; any other dialog stops it. The wait
    /// survives the page navigating; a page that lands on Google's sign-in is the challenge. No
    /// notice by the end of the wait is `false`, for the read-back to decide.
    fn wait_saved(&mut self) -> Result<bool> {
        self.guard()?;
        let saved = self.saved;
        let start = self.clock.monotonic();
        let notice = selectors(saved.selectors);
        self.clear_dialogs(&notice)?;
        let tour = selectors(TOUR_CLOSE);
        let circles = selectors(TOUR_MARK);
        let script = format!(
            "/* {SAVED} */ (() => {{ {PRELUDE} \
             return fresh({notice}) !== null || dialog({notice}, {tour}, {circles}).state !== \"none\"; }})()"
        );
        loop {
            let left = SAVED_WAIT.saturating_sub(self.clock.monotonic().saturating_sub(start));
            match self.page.wait_until(&script, left) {
                Ok(true) => {}
                Ok(false) => {
                    self.guard()?;
                    return Ok(false);
                }
                Err(e) => return Err(self.waited(e)),
            }
            match self.dialog_after(&notice, true)? {
                Dialog::None => return Ok(true),
                Dialog::Saved(x, y) => {
                    self.page.click_at(x, y)?;
                    return Ok(true);
                }
                Dialog::Unexpected(text) => return Err(unexpected_dialog(text.as_deref())),
                Dialog::Tour(..) => self.clear_dialogs(&notice)?,
            }
        }
    }

    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf> {
        self.guard()?;
        self.page.allow_downloads(dir)?;
        self.press(control)?;
        match self.page.wait_download(DOWNLOAD_WAIT) {
            Ok(file) => Ok(file),
            Err(e) => Err(self.waited(e)),
        }
    }
}

/// The selectors as a JavaScript array literal.
fn selectors(selectors: &[&str]) -> Value {
    Value::from(selectors.to_vec())
}

/// Each of the control's selectors with `attribute` (an attribute selector) added, as a
/// JavaScript array literal.
fn narrowed(control: &Control, attribute: &str) -> Value {
    let narrowed: Vec<String> = control
        .selectors
        .iter()
        .map(|selector| format!("{selector}{attribute}"))
        .collect();
    Value::from(narrowed)
}

/// `text` as a CSS string: in double quotes, with `"` and `\` escaped, and each control character
/// as its code point.
fn css_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            c if c.is_control() => quoted.push_str(&format!("\\{:x} ", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The host of `url`, if it has one.
pub(crate) fn host(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    host.split(':').next()
}

pub(crate) fn challenge() -> Error {
    Error::new(Stage::WebSession, "Google asked to sign in again").with_fix(SIGN_IN_FIX)
}

fn missing(name: &str) -> Error {
    Error::new(
        Stage::ConsoleShape,
        format!("the Console page has no {name}"),
    )
    .with_fix(CONSOLE_FIX)
}

/// How much of a dialog's text its refusal quotes.
const DIALOG_SHOWN: usize = 120;

/// The refusal of a dialog droidless does not expect, quoting its `text` when the page gave one,
/// so the cause says which dialog it was.
pub(crate) fn unexpected_dialog(text: Option<&str>) -> Error {
    let shown = text
        .map(|text| quoted(text, DIALOG_SHOWN))
        .unwrap_or_default();
    let cause = if shown.is_empty() {
        "the Console showed a dialog droidless does not expect".to_owned()
    } else {
        format!("the Console showed a dialog droidless does not expect: \"{shown}\"")
    };
    Error::new(Stage::ConsoleShape, cause)
    .with_fix("close it in Play Console, then run it again; if it shows again, run droidless live-check --web and report it")
}

fn odd_answer() -> Error {
    Error::new(
        Stage::ConsoleShape,
        "the page answered droidless's script in a shape droidless does not know",
    )
    .with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "page_console_test.rs"]
mod tests;

#[cfg(test)]
#[cfg(unix)]
#[path = "browser_test.rs"]
mod browser_tests;
