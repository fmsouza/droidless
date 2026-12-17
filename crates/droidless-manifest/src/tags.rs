//! The Play Console's tags as `play/app.yml` names them: droidless's slug of each tag's English
//! name, checked against the tag list the last session read.

use crate::app::{APP_FILE, AppFile};
use crate::validate::{Finding, Severity};

/// How many known tags an unknown one's error names.
const NEAREST: usize = 3;

/// droidless's name of the tag whose English name is `english`: `&` spelled `and`, lowercased,
/// each run of anything not `[a-z0-9]` one `-`, with none at either end ("Maps & Navigation" is
/// `maps-and-navigation`).
#[must_use]
pub fn tag_slug(english: &str) -> String {
    let spelled = english.replace('&', " and ").to_lowercase();
    let mut slug = String::with_capacity(spelled.len());
    for c in spelled.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// What is wrong with `app`'s tags against `known`, the slugs of the tags the Play Console
/// lists: an error for each tag not among them, naming the three nearest. With no list read yet
/// (`None`), one warning that the tags were not checked.
#[must_use]
pub fn validate_tags(app: &AppFile, known: Option<&[String]>) -> Vec<Finding> {
    let Some(tags) = app.tags.as_ref().filter(|tags| !tags.is_empty()) else {
        return Vec::new();
    };
    let path = format!("play/{APP_FILE}");
    let Some(known) = known else {
        return vec![Finding {
            severity: Severity::Warning,
            part: None,
            path,
            message: "tags not checked: no tag list read yet".to_owned(),
        }];
    };
    tags.iter()
        .filter(|tag| !known.contains(tag))
        .map(|tag| {
            let nearest = nearest(tag, known);
            let message = if nearest.is_empty() {
                format!("tags: {tag} is not a Play Console tag")
            } else {
                format!(
                    "tags: {tag} is not a Play Console tag; the nearest are {}",
                    and_list(&nearest)
                )
            };
            Finding {
                severity: Severity::Error,
                part: None,
                path: path.clone(),
                message,
            }
        })
        .collect()
}

/// The three slugs of `known` nearest `tag` by edit distance, the nearer first, then by name.
fn nearest<'k>(tag: &str, known: &'k [String]) -> Vec<&'k str> {
    let mut ranked: Vec<(usize, &str)> = known
        .iter()
        .map(|slug| (distance(tag, slug), slug.as_str()))
        .collect();
    ranked.sort_unstable();
    ranked.dedup();
    ranked
        .into_iter()
        .take(NEAREST)
        .map(|(_, slug)| slug)
        .collect()
}

/// The Levenshtein distance between `a` and `b`, by character, kept one row at a time.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        let mut left = i + 1;
        for ((cb, diagonal), above) in b.iter().zip(&previous).zip(previous.iter().skip(1)) {
            let cell = (diagonal + usize::from(ca != *cb))
                .min(above + 1)
                .min(left + 1);
            current.push(cell);
            left = cell;
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(0)
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(names: &[&str]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "tags_test.rs"]
mod tests;
