//! A plan as the text of a diff.

use droidless_manifest::Part;

use crate::plan::{Action, FieldChange, StoreChange, StorePlan};
use crate::web_parts::{ByHand, WebChange};

/// How the plan will be used, for its last line.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderOptions {
    pub dry_run: bool,
    pub hold_review: bool,
}

const NOTHING: &str = "Nothing to send.";
const DATA_SAFETY_NOTE: &str =
    " (compared with play/data-safety.lock; the API cannot read the form)";
const LONG: usize = 80;
const SHORT_HASH: usize = 12;
const COLLAPSED: &str = "  …";

/// The plan as lines of text, without a final newline.
#[must_use]
pub fn render(plan: &StorePlan, options: RenderOptions) -> String {
    if plan.is_empty()
        && plan.by_hand.is_empty()
        && plan.remote_only.is_empty()
        && plan.not_checked.is_empty()
    {
        return NOTHING.to_string();
    }
    let mut lines: Vec<String> = Vec::new();
    if !plan.is_empty() {
        lines.push(format!("Changes to {}:", plan.package_name));
        for change in &plan.changes {
            change_lines(change, &mut lines);
        }
        // The Console's changes are written after the API's (D4).
        for change in &plan.web_changes {
            web_change_lines(change, "~ ", &mut lines);
        }
    }
    lines.extend(by_hand_lines(&plan.by_hand));
    if !plan.remote_only.is_empty() {
        lines.push("On Play only (kept; --prune deletes them):".to_string());
        for item in &plan.remote_only {
            lines.push(format!("  {} {}", item.part.as_str(), item.subject));
        }
    }
    if !plan.not_checked.is_empty() {
        lines.push("Not checked:".to_string());
        for item in &plan.not_checked {
            lines.push(format!(
                "  {}: {} ({})",
                item.part, item.reason, item.console
            ));
        }
    }
    for note in &plan.notes {
        lines.push(format!("Note: {note}"));
    }
    if !plan.is_empty() {
        if options.dry_run {
            lines.push("Dry run: nothing was sent.".to_string());
        } else if plan.in_edit() > 0 {
            lines.push(
                if options.hold_review {
                    "The commit keeps these changes out of review until you send them in Play Console."
                } else {
                    "The commit sends these changes to review."
                }
                .to_string(),
            );
        }
    }
    lines.join("\n")
}

/// The values a person sets by hand in the Play Console, each with the step of its checklist; no
/// line when there is none.
#[must_use]
pub fn by_hand_lines(by_hand: &[ByHand]) -> Vec<String> {
    let mut lines = Vec::new();
    if by_hand.is_empty() {
        return lines;
    }
    lines.push("By hand in the Play Console (droidless does not write these):".to_string());
    for item in by_hand {
        web_change_lines(&item.change, "  ", &mut lines);
        lines.push(format!("    {}", item.step.instructions()));
    }
    lines
}

/// A change to a web part: `{lead}{part} {subject}`, then its fields.
fn web_change_lines(change: &WebChange, lead: &str, lines: &mut Vec<String>) {
    lines.push(format!("{lead}{} {}", change.part.as_str(), change.subject));
    for field in &change.fields {
        field_lines(Part::Details, field, lines);
    }
}

fn change_lines(change: &StoreChange, lines: &mut Vec<String>) {
    let symbol = match change.action {
        Action::Create => '+',
        Action::Update => '~',
        Action::Delete => '-',
    };
    let note = if change.part == Part::DataSafety {
        DATA_SAFETY_NOTE
    } else {
        ""
    };
    lines.push(format!(
        "{symbol} {} {}{note}",
        change.part.as_str(),
        change.subject
    ));
    for field in &change.fields {
        field_lines(change.part, field, lines);
    }
}

fn field_lines(part: Part, field: &FieldChange, lines: &mut Vec<String>) {
    let from = field.from.as_deref();
    let to = field.to.as_deref();
    let is_text = |value: Option<&str>| {
        value.is_some_and(|text| {
            !text.starts_with("sha256:") && (text.contains('\n') || text.chars().count() > LONG)
        })
    };
    if is_text(from) || (part != Part::Media && is_text(to)) {
        lines.push(format!("    {}:", field.name));
        for line in line_diff(from.unwrap_or(""), to.unwrap_or("")) {
            lines.push(format!("      {line}"));
        }
        return;
    }
    lines.push(format!(
        "    {}: {} -> {}",
        field.name,
        value(part, from, false),
        value(part, to, true)
    ));
}

fn value(part: Part, shown: Option<&str>, is_to: bool) -> String {
    let Some(text) = shown else {
        return "(none)".to_string();
    };
    if let Some(hex) = text.strip_prefix("sha256:") {
        let short: String = hex.chars().take(SHORT_HASH).collect();
        return format!("sha256 {short}");
    }
    if part == Part::Media && is_to {
        return text.rsplit('/').next().unwrap_or(text).to_string();
    }
    format!("\"{text}\"")
}

/// The lines that differ between two texts: an LCS of the lines, each run of equal lines
/// collapsed to `  …`, removed lines as `- x`, added as `+ y`.
#[must_use]
pub fn line_diff(from: &str, to: &str) -> Vec<String> {
    let old: Vec<&str> = from.lines().collect();
    let new: Vec<&str> = to.lines().collect();
    let common = common_lengths(&old, &new);
    let mut out: Vec<String> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut equal_run = false;
    loop {
        match (old.get(i), new.get(j)) {
            (Some(a), Some(b)) if a == b => {
                if !equal_run {
                    out.push(COLLAPSED.to_string());
                    equal_run = true;
                }
                i += 1;
                j += 1;
            }
            (Some(a), Some(b)) => {
                equal_run = false;
                if cell(&common, i + 1, j) >= cell(&common, i, j + 1) {
                    out.push(format!("- {a}"));
                    i += 1;
                } else {
                    out.push(format!("+ {b}"));
                    j += 1;
                }
            }
            (Some(a), None) => {
                out.push(format!("- {a}"));
                i += 1;
            }
            (None, Some(b)) => {
                out.push(format!("+ {b}"));
                j += 1;
            }
            (None, None) => break,
        }
    }
    out
}

/// `table[i][j]`: the length of the longest common run of `old[i..]` and `new[j..]`.
fn common_lengths(old: &[&str], new: &[&str]) -> Vec<Vec<usize>> {
    let mut table = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
    for (i, a) in old.iter().enumerate().rev() {
        for (j, b) in new.iter().enumerate().rev() {
            let length = if a == b {
                cell(&table, i + 1, j + 1) + 1
            } else {
                cell(&table, i + 1, j).max(cell(&table, i, j + 1))
            };
            if let Some(slot) = table.get_mut(i).and_then(|row| row.get_mut(j)) {
                *slot = length;
            }
        }
    }
    table
}

fn cell(table: &[Vec<usize>], i: usize, j: usize) -> usize {
    table
        .get(i)
        .and_then(|row| row.get(j))
        .copied()
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "render_test.rs"]
mod tests;
