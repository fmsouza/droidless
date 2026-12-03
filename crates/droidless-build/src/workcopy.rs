//! The work copy of an overlay (D3): `<cache>/work/<name>`, which `prepare` syncs from the files
//! git tracks in the overlay's source, and where the overlay's project is built. Nothing is ever
//! written under the source, and no link in the work copy is ever followed.
//!
//! The work copy keeps droidless's own files in `.droidless/`: `source` (the canonical source the
//! first sync came from), `synced` (the paths the last sync copied, one per line), `lock` (held
//! while a prepare or a build runs) and the build's stages.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use droidless_core::{
    Command, EnvPolicy, Error, Output, ProcessRunner, Result, Stage, Streams, fs, quoted,
};
use serde::Serialize;

use crate::stages::sha256_of;

/// The directory of the work copy that holds droidless's own files; a tracked path under it is
/// never copied.
const OWN: &str = ".droidless";
const SOURCE_FILE: &str = "source";
const SYNCED_FILE: &str = "synced";
const SYNCED_PARTIAL: &str = "synced.partial";
const LOCK_FILE: &str = "lock";
/// How long each `git` read may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(60);
/// The most of a text droidless did not write that an error shows.
const MAX_SHOWN: usize = 200;
const EXECUTABLE: u32 = 0o755;
const PLAIN: u32 = 0o644;

/// What a sync did, or would do under `--dry-run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Synced {
    pub copied: usize,
    pub removed: usize,
    pub unchanged: usize,
    /// The files the sync holds in the work copy, as git lists them, relative to the work copy.
    #[serde(skip)]
    pub tracked: Vec<PathBuf>,
    /// The tracked files deleted from the working tree, which were not copied; see
    /// [`skipped_line`].
    #[serde(skip)]
    pub skipped: Vec<PathBuf>,
}

/// The work copy of the overlay `name`: `<cache>/work/<name>`.
#[must_use]
pub fn work_copy_path(cache: &Path, name: &str) -> PathBuf {
    cache.join("work").join(name)
}

/// The line that says a tracked file deleted from the working tree was skipped.
#[must_use]
pub fn skipped_line(path: &Path, source: &Path) -> String {
    format!(
        "{} is tracked by git but deleted from {}; droidless skipped it.",
        path.display(),
        source.display()
    )
}

/// A tracked file to sync: its path as git writes it, as a relative path, and the mode its copy
/// gets.
struct Tracked {
    name: String,
    relative: PathBuf,
    /// Where the bytes are read: the path in the source, or, for a symlink, its target.
    from: PathBuf,
    mode: u32,
}

/// Syncs the work copy from the files git tracks in `source` (D3): copies each one that is absent
/// or differs in size, SHA-256 or executable bit, removes each file the last sync copied that is
/// no longer tracked, and keeps everything else. With `dry_run`, counts what it would do and
/// writes nothing.
///
/// # Errors
///
/// Fails in the `prepare` stage when `source` is not in a git checkout, when git lists a symlink,
/// a submodule or a path outside `source`, when the work copy was synced from another source, and
/// when `.droidless/synced` names a path outside the work copy; in the `run` stage when git
/// cannot be run; and when a file cannot be read or written.
pub fn sync(
    runner: &dyn ProcessRunner,
    source: &Path,
    work: &Path,
    dry_run: bool,
) -> Result<Synced> {
    let canonical_source = fs::canonicalize(source)?;
    if resolved(work)?.starts_with(&canonical_source) {
        return Err(inside_source(work, &canonical_source));
    }
    let top = git(runner, source, &["rev-parse", "--show-toplevel"])?;
    if top.status != 0 {
        return Err(not_a_checkout(source));
    }
    let listed = git(runner, source, &["ls-files", "-z"])?;
    if listed.status != 0 {
        return Err(git_failed(source, &listed));
    }
    let (files, skipped) = tracked(&listed.stdout, source, &canonical_source)?;
    let canonical = canonical_source.to_string_lossy().into_owned();
    let own = work.join(OWN);
    // A link where droidless keeps its own files is never read; a sync removes it.
    let own_linked = fs::is_symlink(&own);
    let previous = if own_linked {
        Vec::new()
    } else {
        same_source(&own.join(SOURCE_FILE), &canonical, work)?;
        last_synced(&own.join(SYNCED_FILE), work)?
    };
    let names: BTreeSet<&str> = files.iter().map(|file| file.name.as_str()).collect();
    let mut synced = Synced {
        copied: 0,
        removed: 0,
        unchanged: 0,
        tracked: files.iter().map(|file| file.relative.clone()).collect(),
        skipped,
    };
    if !dry_run {
        if own_linked {
            fs::remove(&own)?;
        }
        fs::create_dirs(&own)?;
        let recorded = own.join(SOURCE_FILE);
        if fs::is_symlink(&recorded) {
            fs::remove(&recorded)?;
        }
        if !fs::exists(&recorded) {
            fs::create_file(&recorded, format!("{canonical}\n").as_bytes())?;
        }
    }
    for (_, relative) in previous
        .iter()
        .filter(|(name, _)| !names.contains(name.as_str()))
    {
        if removable(work, relative) {
            if !dry_run {
                fs::remove(&within(work, relative))?;
            }
            synced.removed += 1;
        }
    }
    for file in &files {
        let from = &file.from;
        if same_file(work, &file.relative, from, file.mode)? {
            synced.unchanged += 1;
            continue;
        }
        if !dry_run {
            place(work, &file.relative)?;
            fs::copy_with_mode(from, &within(work, &file.relative), file.mode)?;
        }
        synced.copied += 1;
    }
    if !dry_run {
        record(&own, &files)?;
    }
    Ok(synced)
}

/// Runs `git -C <source> <args>`, captured, as a tool.
fn git(runner: &dyn ProcessRunner, source: &Path, args: &[&str]) -> Result<Output> {
    let command = args
        .iter()
        .fold(
            Command::new("git")
                .arg("-C")
                .arg(source.to_string_lossy().into_owned()),
            |command, arg| command.arg(*arg),
        )
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(GIT_TIMEOUT);
    runner.run(&command)
}

/// The files of git's NUL-separated list, and the tracked files deleted from the working tree.
/// A symlink to a file inside `canonical_source` is a file, read through its target.
fn tracked(
    listed: &[u8],
    source: &Path,
    canonical_source: &Path,
) -> Result<(Vec<Tracked>, Vec<PathBuf>)> {
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut real_dirs = BTreeSet::new();
    for entry in listed.split(|byte| *byte == 0).filter(|e| !e.is_empty()) {
        let parsed = std::str::from_utf8(entry)
            .ok()
            .and_then(|name| inside(name).map(|relative| (name, relative)));
        let Some((name, relative)) = parsed else {
            return Err(not_inside(&String::from_utf8_lossy(entry), source));
        };
        if is_own(&relative) {
            continue;
        }
        match in_source(source, canonical_source, &relative, &mut real_dirs) {
            InSource::File { from, mode } => files.push(Tracked {
                name: name.to_owned(),
                relative,
                from,
                mode,
            }),
            InSource::Missing => skipped.push(relative),
            InSource::Linked(linked, why) => return Err(not_a_file(&linked, why, source)),
        }
    }
    Ok((files, skipped))
}

/// What a tracked path is in the working tree.
enum InSource {
    /// A file, or a link to one inside the source: read from `from`, and its copy gets `mode`.
    File { from: PathBuf, mode: u32 },
    /// Deleted from the working tree.
    Missing,
    /// This path, the tracked one or a directory above it, is a symlink or a directory (a
    /// submodule).
    Linked(PathBuf, Why),
}

/// Why a link is not copied.
#[derive(Clone, Copy)]
enum Why {
    /// A submodule, or a link on the way to the path.
    Other,
    Outside,
    Dangling,
    Directory,
}

impl Why {
    fn says(self) -> &'static str {
        match self {
            Self::Other => "a symlink (or a submodule)",
            Self::Outside => "a symlink to a file outside the source",
            Self::Dangling => "a symlink whose target does not exist",
            Self::Directory => "a symlink to a directory, not a file",
        }
    }
}

/// What `relative` is under `source`; a link on the way is never followed, and the path itself is
/// followed only to a file inside `canonical_source`. `real_dirs` remembers the directories
/// already seen to be real.
fn in_source(
    source: &Path,
    canonical_source: &Path,
    relative: &Path,
    real_dirs: &mut BTreeSet<PathBuf>,
) -> InSource {
    let mut prefix = PathBuf::new();
    let parts: Vec<Component<'_>> = relative.components().collect();
    let (_, parents) = parts.split_last().unwrap_or((&Component::CurDir, &[]));
    for part in parents {
        prefix.push(part);
        if real_dirs.contains(&prefix) {
            continue;
        }
        let dir = within(source, &prefix);
        if fs::is_symlink(&dir) {
            return InSource::Linked(prefix, Why::Other);
        }
        if !fs::is_dir(&dir) {
            return InSource::Missing;
        }
        real_dirs.insert(prefix.clone());
    }
    let path = within(source, relative);
    if fs::is_symlink(&path) {
        link_target(&path, canonical_source).map_or_else(
            |why| InSource::Linked(relative.to_path_buf(), why),
            |from| {
                let mode = mode_of(&from);
                InSource::File { from, mode }
            },
        )
    } else if fs::is_dir(&path) {
        InSource::Linked(relative.to_path_buf(), Why::Other)
    } else if fs::exists(&path) {
        InSource::File {
            from: path.clone(),
            mode: mode_of(&path),
        }
    } else {
        InSource::Missing
    }
}

/// Where the symlink `path` leads, every link followed, when that is a file inside
/// `canonical_source`.
fn link_target(path: &Path, canonical_source: &Path) -> std::result::Result<PathBuf, Why> {
    let target = fs::canonicalize(path).map_err(|_| Why::Dangling)?;
    if !target.starts_with(canonical_source) {
        return Err(Why::Outside);
    }
    if fs::is_dir(&target) {
        return Err(Why::Directory);
    }
    Ok(target)
}

/// The mode a copy of `path` gets: 0755 when it has an execute bit, else 0644. Always 0644 on
/// systems without modes.
fn mode_of(path: &Path) -> u32 {
    match fs::owner_and_mode(path) {
        Ok(Some((_, mode))) if mode & 0o111 != 0 => EXECUTABLE,
        _ => PLAIN,
    }
}

/// `name`, a path as git writes it, as a relative path when every part of it is a plain name: no
/// `..`, no `.`, no root, no prefix, no empty part and no line break (`synced` holds one path per
/// line).
fn inside(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['\n', '\r']) {
        return None;
    }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        let mut parts = Path::new(part).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(plain)), None) if plain == OsStr::new(part) => {
                path.push(plain);
            }
            _ => return None,
        }
    }
    Some(path)
}

/// Whether `relative` is under the work copy's `.droidless`, in any case (macOS and Windows
/// compare names without it).
fn is_own(relative: &Path) -> bool {
    matches!(
        relative.components().next(),
        Some(Component::Normal(first))
            if first.to_str().is_some_and(|first| first.eq_ignore_ascii_case(OWN))
    )
}

/// `root` with each part of `relative` joined one at a time.
fn within(root: &Path, relative: &Path) -> PathBuf {
    relative
        .components()
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

/// Whether a directory above `relative` in the work copy is a symlink.
fn linked_above(work: &Path, relative: &Path) -> bool {
    link_above(work, relative).is_some()
}

/// The first directory between `root` and `relative` under it that is a symlink.
fn link_above(root: &Path, relative: &Path) -> Option<PathBuf> {
    let mut dir = root.to_path_buf();
    let parts: Vec<Component<'_>> = relative.components().collect();
    let (_, parents) = parts.split_last().unwrap_or((&Component::CurDir, &[]));
    parents.iter().find_map(|part| {
        dir.push(part);
        fs::is_symlink(&dir).then(|| dir.clone())
    })
}

/// Removes the directory `relative` under the project at `root`, and all it holds, once no
/// directory between them is a symlink. What is under `.droidless/build` a container may have
/// written (cargo runs every dependency's build script with the project writable), and such a
/// link must not steer a removal on this system into a directory elsewhere (D3).
///
/// # Errors
///
/// Fails in the `build` stage when a directory on the way is a symlink, and when the directory
/// cannot be removed.
pub fn remove_tree_below(root: &Path, relative: &Path) -> Result<()> {
    if let Some(link) = link_above(root, relative) {
        return Err(Error::new(
            Stage::Build,
            format!(
                "{} is a symlink, which droidless does not follow to remove {}",
                link.display(),
                relative.display()
            ),
        )
        .with_fix(format!(
            "replace the symlink {} with a directory, or remove .droidless/build, then run \
             droidless run --from prepare",
            link.display()
        )));
    }
    fs::remove_tree(&within(root, relative)).map(drop)
}

/// Whether the work copy holds `relative` as a file with `mode`'s executable bit and the content
/// of `from`, with no link on the way.
fn same_file(work: &Path, relative: &Path, from: &Path, mode: u32) -> Result<bool> {
    if linked_above(work, relative) {
        return Ok(false);
    }
    let to = within(work, relative);
    if fs::is_symlink(&to) || !fs::exists(&to) || fs::is_dir(&to) || mode_of(&to) != mode {
        return Ok(false);
    }
    if fs::open(from)?.len() != fs::open(&to)?.len() {
        return Ok(false);
    }
    Ok(sha256_of(from)? == sha256_of(&to)?)
}

/// Makes the way to `relative` in the work copy: a link or a file where a directory belongs is
/// removed and the directory made; a link or a file at `relative` itself is removed.
fn place(work: &Path, relative: &Path) -> Result<()> {
    let mut dir = work.to_path_buf();
    let parts: Vec<Component<'_>> = relative.components().collect();
    let (_, parents) = parts.split_last().unwrap_or((&Component::CurDir, &[]));
    for part in parents {
        dir.push(part);
        if fs::is_symlink(&dir) || (fs::exists(&dir) && !fs::is_dir(&dir)) {
            fs::remove(&dir)?;
        }
        if !fs::exists(&dir) {
            fs::create_dirs(&dir)?;
        }
    }
    let to = within(work, relative);
    if fs::is_symlink(&to) || (fs::exists(&to) && !fs::is_dir(&to)) {
        fs::remove(&to)?;
    }
    Ok(())
}

/// Whether the work copy holds `relative` as something a sync removes: a file or a link, with no
/// link above it.
fn removable(work: &Path, relative: &Path) -> bool {
    if linked_above(work, relative) {
        return false;
    }
    let path = within(work, relative);
    fs::is_symlink(&path) || (fs::exists(&path) && !fs::is_dir(&path))
}

/// Refuses a work copy whose `source` names another source than `canonical`.
fn same_source(path: &Path, canonical: &str, work: &Path) -> Result<()> {
    if fs::is_symlink(path) {
        return Ok(());
    }
    let Some(bytes) = fs::read_optional(path)? else {
        return Ok(());
    };
    let text = String::from_utf8_lossy(&bytes);
    let recorded = text.trim_end_matches(['\n', '\r']);
    if recorded == canonical {
        return Ok(());
    }
    Err(Error::new(
        Stage::Prepare,
        format!(
            "the work copy {} was synced from {}, not {canonical}",
            work.display(),
            quoted(recorded, MAX_SHOWN)
        ),
    )
    .with_fix(format!(
        "rename one overlay file, or remove {}",
        work.display()
    )))
}

/// The paths the last sync copied, each as git wrote it and as a relative path, droidless's own
/// left out; none when there was no sync.
fn last_synced(path: &Path, work: &Path) -> Result<Vec<(String, PathBuf)>> {
    if fs::is_symlink(path) {
        return Ok(Vec::new());
    }
    let Some(bytes) = fs::read_optional(path)? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut paths = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let Some(relative) = inside(line) else {
            return Err(Error::new(
                Stage::Prepare,
                format!(
                    "{} names {}, outside the work copy",
                    path.display(),
                    quoted(line, MAX_SHOWN)
                ),
            )
            .with_fix(format!("remove {}", work.display())));
        };
        if !is_own(&relative) {
            paths.push((line.to_owned(), relative));
        }
    }
    Ok(paths)
}

/// Writes `.droidless/synced`: the paths of `files`, one per line, through a partial file.
fn record(own: &Path, files: &[Tracked]) -> Result<()> {
    let text: String = files
        .iter()
        .map(|file| format!("{}\n", file.name))
        .collect();
    let partial = own.join(SYNCED_PARTIAL);
    let synced = own.join(SYNCED_FILE);
    fs::remove(&partial)?;
    fs::create_file(&partial, text.as_bytes())?;
    fs::remove(&synced)?;
    fs::rename(&partial, &synced)
}

/// `path` with its nearest existing ancestor canonicalised and the parts below it joined one at
/// a time: where `path` would be, though nothing is there yet.
fn resolved(path: &Path) -> Result<PathBuf> {
    let mut below = Vec::new();
    let mut ancestor = path;
    while !fs::exists(ancestor) {
        let (Some(parent), Some(name)) = (ancestor.parent(), ancestor.file_name()) else {
            break;
        };
        below.push(name);
        ancestor = parent;
    }
    // A dangling symlink does not exist, so it is joined by name, not followed: a work copy that
    // is one into the source is not seen.
    let mut resolved = if fs::exists(ancestor) {
        fs::canonicalize(ancestor)?
    } else {
        ancestor.to_path_buf()
    };
    resolved.extend(below.into_iter().rev());
    Ok(resolved)
}

/// The variable that moves droidless's cache on this OS (`droidless_core::Dirs`).
const CACHE_VARIABLE: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_CACHE_HOME"
};

fn inside_source(work: &Path, source: &Path) -> Error {
    Error::new(
        Stage::Prepare,
        format!(
            "the work copy {} is inside the overlay's source {}",
            work.display(),
            source.display()
        ),
    )
    .with_fix(format!(
        "point droidless's cache ({CACHE_VARIABLE}) at a directory outside {}",
        source.display()
    ))
}

fn not_a_checkout(source: &Path) -> Error {
    Error::new(
        Stage::Prepare,
        format!(
            "{} is not in a git checkout; droidless copies an overlay's tracked files",
            source.display()
        ),
    )
    .with_fix("commit the app to git, or build it in place with droidless.yml")
}

fn git_failed(source: &Path, output: &Output) -> Error {
    let said = quoted(&String::from_utf8_lossy(&output.stderr), MAX_SHOWN);
    let said = if said.is_empty() {
        String::new()
    } else {
        format!(": {said}")
    };
    Error::new(
        Stage::Prepare,
        format!(
            "git ls-files failed with exit {} in {}{said}",
            output.status,
            source.display()
        ),
    )
    .with_fix("check the checkout with git status, then run droidless run --from prepare")
}

fn not_inside(name: &str, source: &Path) -> Error {
    Error::new(
        Stage::Prepare,
        format!(
            "git lists {name:?} in {}, which is not a path droidless can copy",
            source.display()
        ),
    )
    .with_fix("rename it, or build in place")
}

fn not_a_file(relative: &Path, why: Why, source: &Path) -> Error {
    Error::new(
        Stage::Prepare,
        format!(
            "{} in {} is {}; droidless copies files only",
            relative.display(),
            source.display(),
            why.says()
        ),
    )
    .with_fix("replace it with a file, or build in place")
}

/// The work copy's lock: `<work>/.droidless/lock`, removed when this is dropped.
#[derive(Debug)]
pub struct WorkCopyLock {
    path: PathBuf,
}

impl WorkCopyLock {
    /// The lock file, `<work>/.droidless/lock`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WorkCopyLock {
    fn drop(&mut self) {
        // A lock that cannot be removed now says so on the next run, with its fix.
        drop(fs::remove(&self.path));
    }
}

/// Takes the work copy's lock, which a prepare and a build of an overlay hold while they run, so
/// two runs of one overlay never share the work copy (D3). A link at `.droidless` is removed.
///
/// # Errors
///
/// Fails in the `prepare` stage when the lock is held, and when its directory cannot be made.
pub fn lock_work_copy(work: &Path) -> Result<WorkCopyLock> {
    let own = work.join(OWN);
    if fs::is_symlink(&own) {
        fs::remove(&own)?;
    }
    fs::create_dirs(&own)?;
    let path = own.join(LOCK_FILE);
    match fs::create_file(&path, b"") {
        Ok(()) => Ok(WorkCopyLock { path }),
        Err(_) if fs::exists(&path) => Err(Error::new(
            Stage::Prepare,
            format!("another droidless is using {}", work.display()),
        )
        .with_fix(format!("wait for it, or remove {}", path.display()))),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "workcopy_test.rs"]
mod tests;
