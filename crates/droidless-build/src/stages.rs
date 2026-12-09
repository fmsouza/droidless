//! The staged build directory (D15): `<project>/.droidless/build/<stage>/`, each stage written to
//! `<stage>.partial` and renamed when it succeeds, its bundle handed on by hash.

use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The file a stage's record is written to.
const RECORD: &str = "stage.json";
/// The name of the bundle a stage hands on.
const BUNDLE: &str = "app.aab";

/// A stage of a run, in the order they run.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum StageName {
    Prepare,
    Build,
    Check,
    Sign,
    Upload,
}

impl StageName {
    const ALL: [Self; 5] = [
        Self::Prepare,
        Self::Build,
        Self::Check,
        Self::Sign,
        Self::Upload,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Prepare => "prepare",
            Self::Build => "build",
            Self::Check => "check",
            Self::Sign => "sign",
            Self::Upload => "upload",
        }
    }

    /// The stage whose output this one reads.
    fn previous(self) -> Option<Self> {
        match self {
            Self::Prepare => None,
            Self::Build => Some(Self::Prepare),
            Self::Check => Some(Self::Build),
            Self::Sign => Some(Self::Check),
            Self::Upload => Some(Self::Sign),
        }
    }

    /// The error stage of a failure in this stage.
    pub(crate) fn error_stage(self) -> Stage {
        match self {
            Self::Prepare => Stage::Prepare,
            Self::Build => Stage::Build,
            Self::Check => Stage::Check,
            Self::Sign => Stage::Sign,
            Self::Upload => Stage::Upload,
        }
    }
}

/// A file and the SHA-256 it had when its stage wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRecord {
    pub file: String,
    pub sha256: String,
}

impl FileRecord {
    /// The record of the file at `path`, named `file` in it.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read.
    pub fn of(file: &str, path: &Path) -> Result<Self> {
        Ok(Self {
            file: file.to_owned(),
            sha256: sha256_of(path)?,
        })
    }
}

/// The SHA-256 of a file, lower-case hex, read a megabyte at a time.
pub(crate) fn sha256_of(path: &Path) -> Result<String> {
    const BLOCK: usize = 1 << 20;
    let mut file = fs::open(path)?;
    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < file.len() {
        let bytes = file.read_at(offset, BLOCK)?;
        if bytes.is_empty() {
            break;
        }
        offset += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        hasher.update(&bytes);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// What every stage writes to its `stage.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageRecord {
    pub stage: StageName,
    pub droidless: String,
    pub started_at: String,
    pub finished_at: String,
    pub input: Option<FileRecord>,
    pub output: Option<FileRecord>,
}

/// The build stage's own record, of which later stages read only the files it kept.
const BUILD_RECORD: &str = "build.json";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildRecord {
    /// Absent in a record written before droidless kept these files.
    #[serde(default)]
    debug_files: Vec<FileRecord>,
}

/// `<project>/.droidless/build`.
#[derive(Debug, Clone)]
pub struct BuildDir {
    droidless: PathBuf,
    root: PathBuf,
}

impl BuildDir {
    #[must_use]
    pub fn new(project: &Path) -> Self {
        let droidless = project.join(".droidless");
        let root = droidless.join("build");
        Self { droidless, root }
    }

    /// `<project>/.droidless/build`, which holds every stage's directory.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `.droidless` or `.droidless/build` is a symlink.
    pub fn root(&self) -> Result<&Path> {
        self.refuse_links()?;
        Ok(&self.root)
    }

    /// Refuses a `.droidless` or a `.droidless/build` that is a symlink: a repository can commit
    /// one, and every removal under it would then reach outside the project.
    fn refuse_links(&self) -> Result<()> {
        for dir in [&self.droidless, &self.root] {
            if fs::is_symlink(dir) {
                return Err(
                    Error::new(Stage::Config, format!("{} is a symlink", dir.display()))
                        .with_fix("remove it; droidless keeps its build there"),
                );
            }
        }
        Ok(())
    }

    fn dir(&self, stage: StageName) -> PathBuf {
        self.root.join(stage.as_str())
    }

    fn partial_dir(&self, stage: StageName) -> PathBuf {
        self.root.join(format!("{}.partial", stage.as_str()))
    }

    /// Starts `stage`: removes its finished directory, its leftover `.partial` and every later
    /// stage's directories, so a later stage's output is never taken for this run's, and makes an
    /// empty `<stage>.partial`.
    ///
    /// # Errors
    ///
    /// Fails when `.droidless` or `.droidless/build` is a symlink, before anything is removed, and
    /// when a directory cannot be removed or made.
    pub fn begin(&self, stage: StageName) -> Result<Partial> {
        self.refuse_links()?;
        fs::create_dirs(&self.root)?;
        let ignore = self.droidless.join(".gitignore");
        if !fs::exists(&ignore) {
            fs::create_file(&ignore, b"*\n")?;
        }
        for later in StageName::ALL.into_iter().filter(|s| *s >= stage) {
            fs::remove_tree(&self.dir(later))?;
            fs::remove_tree(&self.partial_dir(later))?;
        }
        let dir = self.partial_dir(stage);
        fs::create_dirs(&dir)?;
        Ok(Partial {
            stage,
            dir,
            done: self.dir(stage),
        })
    }

    /// `<stage>/app.aab`, when the stage wrote one.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `.droidless` or `.droidless/build` is a symlink.
    pub fn bundle(&self, stage: StageName) -> Result<Option<PathBuf>> {
        self.refuse_links()?;
        let path = self.dir(stage).join(BUNDLE);
        Ok(fs::exists(&path).then_some(path))
    }

    /// The `stage.json` of a finished stage, or `None` when the stage has not finished.
    ///
    /// # Errors
    ///
    /// Fails in the stage's own error stage when the file cannot be read or parsed; in the
    /// `config` stage when `.droidless` or `.droidless/build` is a symlink.
    pub fn record<T: DeserializeOwned>(&self, stage: StageName) -> Result<Option<T>> {
        self.refuse_links()?;
        let path = self.dir(stage).join(RECORD);
        let Some(bytes) = fs::read_optional(&path)? else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes).map(Some).map_err(|e| {
            Error::new(
                stage.error_stage(),
                format!("{} is not a stage record: {e}", path.display()),
            )
            .with_fix(format!("run droidless run --from {}", stage.as_str()))
        })
    }

    /// The bundle `stage` reads: its predecessor's `app.aab`, once its SHA-256 is checked against
    /// the one that stage recorded.
    ///
    /// # Errors
    ///
    /// Fails in `stage`'s error stage when the predecessor did not finish, wrote no bundle, or
    /// the bundle changed after it did; in the `config` stage when `.droidless` or
    /// `.droidless/build` is a symlink.
    pub fn input(&self, stage: StageName) -> Result<PathBuf> {
        let fail = |cause: String, from: StageName| {
            Error::new(stage.error_stage(), cause)
                .with_fix(format!("run droidless run --from {}", from.as_str()))
        };
        let Some(previous) = stage.previous() else {
            return Err(Error::new(
                stage.error_stage(),
                format!("{} reads no earlier stage", stage.as_str()),
            )
            .with_fix("report this"));
        };
        let name = previous.as_str();
        let shown = format!(".droidless/build/{name}/{BUNDLE}");
        let Some(record) = self.record::<StageRecord>(previous)? else {
            return Err(fail(format!("droidless {name} has not finished"), previous));
        };
        let Some(output) = record.output else {
            return Err(fail(format!("droidless {name} wrote no bundle"), previous));
        };
        let plain = !output.file.is_empty()
            && output.file != ".."
            && output.file != "."
            && !output.file.contains(['/', '\\']);
        if !plain {
            return Err(fail(
                format!(
                    ".droidless/build/{name}/stage.json names {:?}, which is not a file in its stage directory",
                    output.file
                ),
                previous,
            ));
        }
        let path = self.dir(previous).join(&output.file);
        let changed = || {
            fail(
                format!("{shown} changed after droidless {name} wrote it"),
                previous,
            )
        };
        if !fs::exists(&path) {
            return Err(changed());
        }
        if sha256_of(&path)? != output.sha256 {
            return Err(changed());
        }
        Ok(path)
    }

    /// The mapping and native debug symbols the build stage kept beside its bundle, each checked
    /// against the SHA-256 `build.json` recorded; none when the build stage has not finished or
    /// kept none.
    ///
    /// # Errors
    ///
    /// Fails in `reader`'s error stage when `build.json` cannot be read, names something other
    /// than a file in the stage directory, or a file changed after the build stage wrote it; in
    /// the `config` stage when `.droidless` or `.droidless/build` is a symlink.
    pub fn debug_files(&self, reader: StageName) -> Result<Vec<PathBuf>> {
        self.refuse_links()?;
        let done = self.dir(StageName::Build);
        let path = done.join(BUILD_RECORD);
        let Some(bytes) = fs::read_optional(&path)? else {
            return Ok(Vec::new());
        };
        let fail = |cause: String| {
            Error::new(reader.error_stage(), cause).with_fix("run droidless run --from build")
        };
        let record: BuildRecord = serde_json::from_slice(&bytes)
            .map_err(|e| fail(format!("{} is not a build record: {e}", path.display())))?;
        let mut files = Vec::new();
        for kept in record.debug_files {
            let plain = !kept.file.is_empty()
                && kept.file != ".."
                && kept.file != "."
                && !kept.file.contains(['/', '\\']);
            if !plain {
                return Err(fail(format!(
                    ".droidless/build/build/{BUILD_RECORD} names {:?}, which is not a file in its stage directory",
                    kept.file
                )));
            }
            let file = done.join(&kept.file);
            if !fs::exists(&file) || sha256_of(&file)? != kept.sha256 {
                return Err(fail(format!(
                    ".droidless/build/build/{} changed after droidless build wrote it",
                    kept.file
                )));
            }
            files.push(file);
        }
        Ok(files)
    }

    /// The stages that have a finished directory, in order.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `.droidless` or `.droidless/build` is a symlink.
    pub fn complete(&self) -> Result<Vec<StageName>> {
        self.refuse_links()?;
        Ok(StageName::ALL
            .into_iter()
            .filter(|stage| fs::exists(&self.dir(*stage).join(RECORD)))
            .collect())
    }
}

/// A stage in progress: its `.partial` directory.
#[derive(Debug)]
pub struct Partial {
    stage: StageName,
    dir: PathBuf,
    done: PathBuf,
}

impl Partial {
    /// The directory the stage writes into.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// Writes `stage.json` and renames the directory to the stage's own name.
    ///
    /// # Errors
    ///
    /// Fails when the record cannot be written or the directory renamed.
    pub fn finish<T: Serialize>(self, record: &T) -> Result<PathBuf> {
        let mut text = serde_json::to_string_pretty(record).map_err(|e| {
            Error::new(
                self.stage.error_stage(),
                format!("cannot write the stage record: {e}"),
            )
            .with_fix("report this")
        })?;
        text.push('\n');
        fs::create_file(&self.dir.join(RECORD), text.as_bytes())?;
        fs::rename(&self.dir, &self.done)?;
        Ok(self.done)
    }
}

#[cfg(test)]
#[path = "stages_test.rs"]
mod tests;
