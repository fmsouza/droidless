//! The pulled tree on disk: the leftovers of a pull that stopped, the partial tree beside
//! `play/`, and the two renames that put it in place (D18).

use std::path::{Path, PathBuf};

use droidless_core::{Error, Random, Result, Stage, fs};
use droidless_manifest::{ImageKind, MEDIA_LOCK, image_info, image_name, owner, sha256_hex};
use droidless_play::Play;

use crate::pull::{Content, ImageSource, Target, TargetImage};

const PARTIAL: &str = "partial";
const OLD: &str = "old";

/// A random eight-digit hex word for a sibling's name.
fn suffix(random: &dyn Random) -> Result<String> {
    let mut bytes = [0_u8; 4];
    random.fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn parent_of(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// `<root name>.<hex>.<ending>` beside `root`.
pub(crate) fn sibling(root: &Path, hex: &str, ending: &str) -> PathBuf {
    parent_of(root).join(format!("{}.{hex}.{ending}", name_of(root)))
}

/// The siblings of `root` named `<root name>.<8 hex>.partial` or `.old`, sorted.
pub(crate) fn leftovers(root: &Path) -> Result<Vec<PathBuf>> {
    let prefix = format!("{}.", name_of(root));
    let found = fs::list(parent_of(root))?
        .into_iter()
        .filter(|path| {
            let name = name_of(path);
            let Some((hex, ending)) = name
                .strip_prefix(&prefix)
                .and_then(|rest| rest.split_once('.'))
            else {
                return false;
            };
            hex.len() == 8
                && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                && (ending == PARTIAL || ending == OLD)
        })
        .collect();
    Ok(found)
}

/// The error when neither the new tree nor the undo could take `root`'s place.
fn listing_in_old(root: &Path, old: &Path, renamed: &Error) -> Error {
    Error::new(
        Stage::Config,
        format!("{}; your listing is in {}", renamed.cause(), old.display()),
    )
    .with_fix(format!(
        "rename {} back to {}",
        old.display(),
        root.display()
    ))
}

/// The error when the swap is done but the old tree stays beside `root`.
fn old_left_behind(root: &Path, old: &Path, removed: &Error) -> Error {
    Error::new(
        Stage::Config,
        format!(
            "{} now holds Play's listing, but the old copy {} could not be removed: {}",
            root.display(),
            old.display(),
            removed.cause()
        ),
    )
    .with_fix(format!(
        "delete {}, then run droidless store pull again",
        old.display()
    ))
}

/// Puts `partial` in `root`'s place: when `root` exists it is renamed to a `.old` sibling first and
/// removed after; when the second rename fails it is renamed back.
pub(crate) fn swap_in(root: &Path, partial: &Path, random: &dyn Random) -> Result<()> {
    if !fs::exists(root) {
        return fs::rename(partial, root);
    }
    let old = sibling(root, &suffix(random)?, OLD);
    fs::rename(root, &old)?;
    if let Err(error) = fs::rename(partial, root) {
        // When the undo fails too, the listing is only in `old`, and the error says so.
        return Err(match fs::rename(&old, root) {
            Ok(()) => error,
            Err(_) => listing_in_old(root, &old, &error),
        });
    }
    fs::remove_tree(&old).map_err(|error| old_left_behind(root, &old, &error))?;
    Ok(())
}

/// The name of a new partial tree beside `root`.
pub(crate) fn partial_path(root: &Path, random: &dyn Random) -> Result<PathBuf> {
    Ok(sibling(root, &suffix(random)?, PARTIAL))
}

fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dirs(parent_of(path))?;
    fs::create_file(path, bytes)
}

fn content(content: &Content) -> Result<Vec<u8>> {
    match content {
        Content::Bytes(bytes) => Ok(bytes.clone()),
        Content::Carry(path) => fs::read(path),
    }
}

/// Writes one image of the target into `partial`; `Ok(None)` when it was skipped, with the
/// warning, and the lock entry when Play's hash differs from the served bytes'.
fn write_image(
    play: &Play,
    partial: &Path,
    image: &TargetImage,
    warnings: &mut Vec<String>,
    lock: &mut droidless_manifest::MediaLock,
) -> Result<()> {
    let (name, bytes) = match &image.source {
        ImageSource::Carry { from, name } => (name.clone(), fs::read(from)?),
        ImageSource::Download(address) => {
            let bytes = play.fetch_image(address)?;
            let Some(info) = image_info(&bytes) else {
                warnings.push(not_read(&image.dir, image.kind, image.position));
                return Ok(());
            };
            let local = sha256_hex(&bytes);
            if local != image.sha256 {
                lock.insert(local, image.sha256.clone());
            }
            let name = image_name(image.kind, image.position, None, &image.sha256, info.format);
            (name, bytes)
        }
    };
    create(&partial.join(&image.dir).join(name), &bytes)
}

fn not_read(dir: &str, kind: ImageKind, position: usize) -> String {
    let path = kind.single_stem().map_or_else(
        || format!("play/{dir}"),
        |stem| format!("play/{dir}/{stem}"),
    );
    format!(
        "Play sent an image for {path} (position {position}) in a format droidless does not read; it was not pulled"
    )
}

/// Writes the new tree into `partial`: the files of `old` that no part the pull wrote owns, then
/// `target`'s.
/// Returns the warnings of the images it did not write.
pub(crate) fn write_partial(
    play: &Play,
    old: Option<&Path>,
    partial: &Path,
    target: &Target,
) -> Result<Vec<String>> {
    fs::create_dirs(partial)?;
    if let Some(old) = old {
        for relative in fs::walk(old)? {
            // The listing's parts are written from `target`; so are the catalog parts the pull
            // read. A catalog part it did not read keeps its files as they were.
            let carried = owner(&relative)
                .is_none_or(|part| part.is_catalog() && !target.catalog_parts.contains(&part));
            if carried {
                create(&partial.join(&relative), &fs::read(&old.join(&relative))?)?;
            }
        }
    }
    for text in &target.texts {
        create(&partial.join(&text.path), &content(&text.content)?)?;
    }
    if let Some(app) = &target.app {
        create(&partial.join(droidless_manifest::APP_FILE), &content(app)?)?;
    }
    let mut warnings = Vec::new();
    let mut lock = target.media_lock.clone();
    for image in &target.images {
        write_image(play, partial, image, &mut warnings, &mut lock)?;
    }
    if !lock.is_empty() {
        create(&partial.join(MEDIA_LOCK), lock.render().as_bytes())?;
    }
    Ok(warnings)
}

/// The error for a leftover that needs a person.
pub(crate) fn stopped_half_way(path: &Path) -> Error {
    Error::new(
        Stage::Config,
        format!("a pull that stopped half-way left {}", path.display()),
    )
    .with_fix("check what it holds, move it away, then run droidless store pull again")
}

#[cfg(test)]
#[path = "swap_test.rs"]
mod tests;
