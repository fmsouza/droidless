//! The rescue file: where a secret goes when the store refuses it.

use std::path::PathBuf;

use droidless_core::{Dirs, Error, Random, Result, Secret, Stage, fs};

use crate::{Entry, SecretStore};

pub fn store_or_rescue(
    store: &dyn SecretStore,
    entry: &Entry,
    secret: &Secret,
    dirs: &Dirs,
    random: &dyn Random,
) -> Result<()> {
    let Err(failure) = store.put(entry, secret) else {
        return Ok(());
    };
    let cause = failure.cause();
    match save(entry, secret, dirs, random) {
        Ok((path, temporary)) => {
            let shown = path.display();
            let mut fix = format!(
                "run droidless secrets import {} --file {shown} --kind {}",
                entry.name.as_str(),
                entry.metadata.kind.label()
            );
            if temporary && !cfg!(windows) {
                fix.push_str(" before you log out or restart: that directory is emptied then");
            }
            Err(Error::new(
                Stage::Config,
                format!("{cause}; the secret was saved to {shown}"),
            )
            .with_fix(fix))
        }
        Err(_) => Err(Error::new(
            Stage::Config,
            format!("{cause}; the secret could not be saved anywhere and is lost"),
        )
        .with_fix("create a new one")),
    }
}

/// Writes the value to a new private file, in the runtime directory when it exists, else
/// `<data>/rescued`. Says whether the place is temporary: the runtime directory is emptied at logout.
fn save(
    entry: &Entry,
    secret: &Secret,
    dirs: &Dirs,
    random: &dyn Random,
) -> Result<(PathBuf, bool)> {
    // The runtime directory is used only where the system provides one; otherwise, and on
    // Windows where nothing creates it, the rescue directory under the data directory is made.
    let (dir, temporary) = match dirs.runtime.as_ref().filter(|runtime| fs::is_dir(runtime)) {
        Some(runtime) => (runtime.clone(), true),
        None => {
            let rescued = dirs.data.join("rescued");
            fs::create_private_dir(&rescued)?;
            (rescued, false)
        }
    };
    let mut suffix = [0_u8; 4];
    random.fill(&mut suffix)?;
    let hex: String = suffix.iter().map(|byte| format!("{byte:02x}")).collect();
    let path = dir.join(format!("droidless-rescued-{}-{hex}", entry.name.as_str()));
    let there_before = fs::exists(&path);
    match fs::write_new_private(&path, secret.expose()) {
        Ok(()) => Ok((path, temporary)),
        // A file that fails to fill is removed, so one this call made that is there now holds the
        // secret: only its directory could not be synced, and the file is still the way back.
        Err(_) if !there_before && fs::exists(&path) => Ok((path, temporary)),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "rescue_test.rs"]
mod tests;
