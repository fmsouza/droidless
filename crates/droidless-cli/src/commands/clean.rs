//! `droidless clean`: the build directory removed, and with `--all` droidless's cache too
//! (D29), and droidless's Docker images and volumes when Docker runs (M7b D13), the SDK pack only
//! after a question of its own. It never removes an SDK, a JDK or a secret; the keystore files a
//! killed droidless left are swept (D18).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_build::{BuildDir, GRADLE_VOLUME};
use droidless_core::{Error, Result, Stage, fs};
use droidless_sdk::{Docker, PACK_VOLUME, pack_exists};
use droidless_sign::{keystore_dir, sweep_stale};
use serde_json::json;

use crate::cli::CleanArgs;
use crate::context::Context;

/// How long a question to the daemon, or a removal, may take.
const DOCKER_TIMEOUT: Duration = Duration::from_secs(60);

/// What of droidless's is in Docker: its images, and whether each of its volumes is there.
#[derive(Debug, Default)]
struct InDocker {
    images: Vec<String>,
    gradle: bool,
    pack: bool,
}

impl InDocker {
    /// The volumes there, the pack last.
    fn volumes(&self) -> Vec<&'static str> {
        let mut volumes = Vec::new();
        if self.gradle {
            volumes.push(GRADLE_VOLUME);
        }
        if self.pack {
            volumes.push(PACK_VOLUME);
        }
        volumes
    }
}

/// `droidless clean [--all]`.
///
/// # Errors
///
/// Fails in the `input` stage (exit 23) when `--all` must ask and asking is not allowed; in the
/// `config` stage when `.droidless` or `.droidless/build` is a symlink, before anything is removed,
/// or when something cannot be removed; in the `sign` stage when the keystore
/// directory is not private; in the `run` stage when Docker answers but cannot list or remove
/// droidless's images or volumes.
pub(crate) fn clean(context: &mut Context<'_>, args: &CleanArgs) -> Result<()> {
    let build = BuildDir::new(&context.project_dir()?).root()?.to_path_buf();
    let cache = context.dirs.cache.clone();
    let mut targets = vec![build];
    if args.all {
        targets.push(cache.clone());
    }
    targets.retain(|target| fs::exists(target));
    let runner = Arc::clone(&context.seams.runner);
    // Every native user has no Docker: it is asked once, and its absence only said (pre-flight 11).
    let docker = if args.all {
        let docker = Docker::require(&*runner, context.seams.platform).ok();
        if docker.is_none() {
            context.ui.message(
                "Docker is not running, so droidless's images and volumes, if any, are left.",
            );
        }
        docker
    } else {
        None
    };
    let found = match &docker {
        Some(docker) => in_docker(docker)?,
        None => InDocker::default(),
    };

    if args.dry.dry_run {
        let listed = shown(&targets);
        let human = would_remove(&listed, &found);
        return context.ui.result(
            &human,
            &json!({
                "removed": Vec::<String>::new(),
                "wouldRemove": listed,
                "images": found.images,
                "volumes": found.volumes(),
                "staleKeystores": 0,
                "all": args.all,
                "docker": docker.is_some(),
                "dryRun": true,
            }),
        );
    }

    // The questions come before anything is removed: a refusal or a no leaves everything.
    let first = first_question(&targets, &cache, &found);
    let nothing = |context: &mut Context<'_>| {
        context.ui.result(
            "Removed nothing.",
            &json!({
                "removed": Vec::<String>::new(),
                "wouldRemove": Vec::<String>::new(),
                "images": Vec::<String>::new(),
                "volumes": Vec::<String>::new(),
                "staleKeystores": 0,
                "all": args.all,
                "docker": docker.is_some(),
                "dryRun": false,
            }),
        )
    };
    if let Some(question) = first
        && !context.confirm(&question)?
    {
        return nothing(context);
    }
    // The pack is droidless's to remove only after a question naming it: its licences were the
    // user's, and filling it again downloads it again (D13). `--yes` answers it (pre-flight 38).
    let remove_pack = match &docker {
        Some(docker) if found.pack => context.confirm(&pack_question(docker))?,
        _ => false,
    };

    let mut removed = Vec::new();
    for target in &targets {
        if fs::remove_tree(target)? {
            removed.push(target.clone());
        }
    }
    let mut volumes = Vec::new();
    if let Some(docker) = &docker {
        for image in &found.images {
            remove(
                docker,
                &["image", "rm", image],
                &format!("the image {image}"),
            )?;
        }
        if found.gradle {
            remove(
                docker,
                &["volume", "rm", GRADLE_VOLUME],
                &format!("the volume {GRADLE_VOLUME}"),
            )?;
            volumes.push(GRADLE_VOLUME);
        }
        if remove_pack {
            remove(
                docker,
                &["volume", "rm", PACK_VOLUME],
                &format!("the SDK pack {PACK_VOLUME}"),
            )?;
            volumes.push(PACK_VOLUME);
        }
    }
    let stale = sweep_stale(&keystore_dir(&context.dirs)?)?;
    let listed = shown(&removed);
    let mut parts = listed.clone();
    parts.extend(images_part(&found.images));
    parts.extend(volumes.iter().map(|volume| format!("the volume {volume}")));
    let human = if parts.is_empty() && stale == 0 {
        "Nothing to remove.".to_owned()
    } else if parts.is_empty() {
        format!("Removed {stale} stale keystore file(s).")
    } else {
        format!("Removed {}.", joined(&parts))
    };
    context.ui.result(
        &human,
        &json!({
            "removed": listed,
            "wouldRemove": Vec::<String>::new(),
            "images": found.images,
            "volumes": volumes,
            "staleKeystores": stale,
            "all": args.all,
            "docker": docker.is_some(),
            "dryRun": false,
        }),
    )
}

/// droidless's images, listed by their name (`docker image rm` takes no wildcard), and whether
/// each of its volumes is there; nothing is created or removed.
fn in_docker(docker: &Docker<'_>) -> Result<InDocker> {
    let list = docker
        .command()
        .arg("image")
        .arg("ls")
        .arg("--filter")
        .arg("reference=droidless:*")
        .arg("--format")
        .arg("{{.Repository}}:{{.Tag}}")
        .timeout(DOCKER_TIMEOUT);
    let output = docker.runner().run(&list)?;
    if output.status != 0 {
        return Err(docker_failed("list droidless's images", output.status));
    }
    let images = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("droidless:"))
        .map(str::to_owned)
        .collect();
    let inspect = docker
        .command()
        .arg("volume")
        .arg("inspect")
        .arg(GRADLE_VOLUME)
        .timeout(DOCKER_TIMEOUT);
    let gradle = match docker.runner().run(&inspect)?.status {
        0 => true,
        1 => false,
        status => return Err(docker_failed("inspect the Gradle volume", status)),
    };
    Ok(InDocker {
        images,
        gradle,
        pack: pack_exists(docker)?,
    })
}

/// The question before the cache, the images and the Gradle volume go; `None` when none of them
/// is there.
fn first_question(targets: &[PathBuf], cache: &Path, found: &InDocker) -> Option<String> {
    let mut parts = Vec::new();
    if targets.iter().any(|target| target == cache) {
        parts.push(format!(
            "droidless's cache ({}) at {}",
            size_of(cache),
            cache.display()
        ));
    }
    parts.extend(images_part(&found.images));
    if found.gradle {
        parts.push(format!("the Gradle volume {GRADLE_VOLUME}"));
    }
    (!parts.is_empty()).then(|| format!("Remove {}?", joined(&parts)))
}

/// The question before the SDK pack goes, with what filling it again downloads.
fn pack_question(docker: &Docker<'_>) -> String {
    let again = pack_megabytes(docker).map_or_else(
        || "it again".to_owned(),
        |megabytes| format!("{megabytes} MB"),
    );
    format!(
        "Remove the SDK pack {PACK_VOLUME}? You accepted its licences; filling it again downloads \
         {again}."
    )
}

/// The size of the SDK pack in megabytes, as `docker system df` measures it; `None` when it
/// cannot.
fn pack_megabytes(docker: &Docker<'_>) -> Option<u64> {
    let df = docker
        .command()
        .arg("system")
        .arg("df")
        .arg("--verbose")
        .arg("--format")
        .arg(format!(
            "{{{{range .Volumes}}}}{{{{if eq .Name \"{PACK_VOLUME}\"}}}}{{{{.Size}}}}{{{{end}}}}\
             {{{{end}}}}"
        ))
        .timeout(DOCKER_TIMEOUT);
    let output = docker.runner().run(&df).ok()?;
    if output.status != 0 {
        return None;
    }
    megabytes(String::from_utf8_lossy(&output.stdout).trim())
}

/// Docker's human size (`1.234GB`, `512MB`, `900kB`, `0B`) in whole megabytes, rounded up.
fn megabytes(size: &str) -> Option<u64> {
    let at = size.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = size.split_at(at);
    let number: f64 = number.trim().parse().ok()?;
    let scale = match unit {
        "B" => 1e-6,
        "kB" => 1e-3,
        "MB" => 1.0,
        "GB" => 1e3,
        "TB" => 1e6,
        _ => return None,
    };
    let megabytes = (number * scale).ceil();
    // A size the shell printed is never negative or beyond `u64`.
    (megabytes.is_finite() && megabytes >= 0.0).then(|| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked finite and not negative just above"
        )]
        let whole = megabytes as u64;
        whole
    })
}

/// Runs `docker <args>`, which removes `what`.
fn remove(docker: &Docker<'_>, args: &[&str], what: &str) -> Result<()> {
    let command = args
        .iter()
        .fold(docker.command(), |command, arg| command.arg(*arg))
        .timeout(DOCKER_TIMEOUT);
    let status = docker.runner().run(&command)?.status;
    if status != 0 {
        return Err(Error::new(
            Stage::Run,
            format!("docker could not remove {what} (exit {status})"),
        )
        .with_fix("stop the containers that use it, then run droidless clean --all again"));
    }
    Ok(())
}

/// A `docker` question that failed. Docker's own words are not quoted (one could hold a second
/// ` — `).
fn docker_failed(what: &str, status: i32) -> Error {
    Error::new(
        Stage::Run,
        format!("docker could not {what} (exit {status})"),
    )
    .with_fix("check that Docker is running, then run droidless clean --all again")
}

/// What a dry run would remove, as its sentence.
fn would_remove(listed: &[String], found: &InDocker) -> String {
    let mut parts = listed.to_vec();
    parts.extend(images_part(&found.images));
    if found.gradle {
        parts.push(format!("the Gradle volume {GRADLE_VOLUME}"));
    }
    if found.pack {
        parts.push(format!(
            "after a question of its own, the SDK pack {PACK_VOLUME}"
        ));
    }
    if parts.is_empty() {
        "Nothing to remove.".to_owned()
    } else {
        format!("Would remove {}.", joined(&parts))
    }
}

/// `the image a`, `the images a and b`; nothing for no image.
fn images_part(images: &[String]) -> Option<String> {
    match images {
        [] => None,
        [image] => Some(format!("the image {image}")),
        _ => Some(format!("the images {}", joined(images))),
    }
}

/// `a`, `a and b`, `a, b and c`.
fn joined(parts: &[String]) -> String {
    match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.concat(),
    }
}

fn shown(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect()
}

/// The total size of the files under `dir`, in a human unit; `an unknown size` when they cannot
/// all be measured.
fn size_of(dir: &Path) -> String {
    let total = fs::walk(dir).and_then(|files| {
        files.iter().try_fold(0u64, |sum, file| {
            let len = fs::open(&dir.join(file))?.len();
            Ok(sum.saturating_add(len))
        })
    });
    total.map_or_else(|_| "an unknown size".to_owned(), human_size)
}

/// `bytes` as `512 B`, `2.0 KiB`, `1.5 MiB`, up to GiB, one decimal.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["KiB", "MiB", "GiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut unit = 0;
    let mut scale = 1024u128;
    while unit + 1 < UNITS.len() && u128::from(bytes) >= scale * 1024 {
        scale *= 1024;
        unit += 1;
    }
    let tenths = u128::from(bytes) * 10 / scale;
    format!(
        "{}.{} {}",
        tenths / 10,
        tenths % 10,
        UNITS.get(unit).copied().unwrap_or("GiB")
    )
}

#[cfg(test)]
#[path = "clean_test.rs"]
mod tests;
