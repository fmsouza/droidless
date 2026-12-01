//! Docker for `--docker`: finding the CLI and its daemon (D12), and droidless's build image, made
//! on demand from the Dockerfile in this crate, which holds nothing of Google's SDK (D2, D3, D10).

use std::time::Duration;

use droidless_core::{
    Command, EnvPolicy, Error, Os, Platform, ProcessRunner, Result, Stage, Streams, Ui, image_base,
};
use sha2::{Digest, Sha256};

/// The recipe of droidless's build image: the base and nothing of Google's SDK (D2).
pub const DOCKERFILE: &str = include_str!("../docker/Dockerfile");

/// The version in the image's tag: the workspace's.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The label that holds an image's recipe, checked before an existing tag is trusted.
const RECIPE_LABEL: &str = "io.github.fmsouza.droidless.recipe";
/// The parent's variables the Docker CLI gets (D9): where the daemon is and how to reach it.
const DOCKER_VARIABLES: [&str; 9] = [
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DOCKER_CONFIG",
    "DOCKER_CERT_PATH",
    "DOCKER_TLS_VERIFY",
    "SSH_AUTH_SOCK",
    "XDG_RUNTIME_DIR",
    "PATH",
    "HOME",
];
/// How long a question to the daemon may take.
pub(crate) const ASK_TIMEOUT: Duration = Duration::from_secs(15);
/// The names `droidless.yml`'s `image:` gives droidless's own image (pre-flight 33).
const OWN_NAMES: [&str; 2] = ["droidless", "droidless:latest"];

/// The Docker CLI, with a daemon that answered.
#[derive(Debug, Clone, Copy)]
pub struct Docker<'r> {
    runner: &'r dyn ProcessRunner,
}

/// droidless's own build image for one JDK: its tag, what it is made from, and whether an image
/// with that tag and recipe is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnImage {
    pub tag: String,
    pub jdk_major: u32,
    /// The base pin the Dockerfile's `BASE` gets.
    pub base: String,
    /// The 12 hex digits of SHA-256(Dockerfile ‖ base) the image is labelled with.
    pub recipe: String,
    pub present: bool,
}

/// The image a build container runs: the one `droidless.yml`'s `image:` names, or droidless's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageChoice {
    /// The project's own image, which droidless neither builds nor checks.
    Project(String),
    Own(OwnImage),
}

impl ImageChoice {
    /// The name `docker run` takes.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Project(name) => name,
            Self::Own(image) => &image.tag,
        }
    }
}

impl<'r> Docker<'r> {
    /// The Docker CLI, once its daemon answers `docker version`.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage on Windows, and when `docker` is missing or its daemon does not
    /// answer.
    pub fn require(runner: &'r dyn ProcessRunner, platform: Platform) -> Result<Self> {
        if platform.os == Os::Windows {
            return Err(Error::new(Stage::Run, "--docker runs on Linux and macOS")
                .with_fix("run droidless in WSL, or leave out --docker"));
        }
        let docker = Self { runner };
        let version = docker
            .command()
            .arg("version")
            .arg("--format")
            .arg("{{.Server.Os}}")
            .timeout(ASK_TIMEOUT);
        match runner.run(&version) {
            Ok(output) if output.status == 0 => Ok(docker),
            _ => Err(not_running()),
        }
    }

    /// `droidless:<version>-jdk<major>-<recipe>`, the recipe being the first 12 hex digits of
    /// SHA-256(Dockerfile ‖ base pin), so an image made from another recipe is never trusted.
    #[must_use]
    pub fn image_tag(version: &str, jdk_major: u32, base_pin: &str) -> String {
        format!(
            "droidless:{version}-jdk{jdk_major}-{}",
            recipe(DOCKERFILE, base_pin)
        )
    }

    /// The image the build container runs: `project_image`, the `image:` of `droidless.yml`, as
    /// it is, else droidless's own for `jdk_major`, built first when it is not there. `droidless`
    /// and `droidless:latest` name droidless's own.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `project_image` is not an image name or `jdk_major` has no
    /// droidless image, and in the `run` stage when `docker build` fails.
    pub fn ensure_image(
        &self,
        project_image: Option<&str>,
        jdk_major: u32,
        ui: &Ui<'_>,
    ) -> Result<String> {
        match self.image_for(project_image, jdk_major)? {
            ImageChoice::Project(name) => Ok(name),
            ImageChoice::Own(image) => {
                if !image.present {
                    self.build_image(&image, ui)?;
                }
                Ok(image.tag)
            }
        }
    }

    /// The image the build container would run, as [`Docker::ensure_image`] chooses it, without
    /// building anything: the project's own is named without asking Docker.
    ///
    /// # Errors
    ///
    /// Fails as [`Docker::ensure_image`] does, but never in `docker build`.
    pub fn image_for(&self, project_image: Option<&str>, jdk_major: u32) -> Result<ImageChoice> {
        if let Some(name) = project_image {
            if !is_image_name(name) {
                return Err(Error::new(
                    Stage::Config,
                    "image in droidless.yml is not a docker image name",
                )
                .with_fix("fix image"));
            }
            if !OWN_NAMES.contains(&name) {
                return Ok(ImageChoice::Project(name.to_owned()));
            }
        }
        Ok(ImageChoice::Own(self.own_image(jdk_major)?))
    }

    /// Whether an image named `name` is here; it pulls nothing.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when `docker` cannot be run.
    pub fn has_image(&self, name: &str) -> Result<bool> {
        let inspect = self
            .command()
            .arg("image")
            .arg("inspect")
            .arg("--format")
            .arg("{{.Id}}")
            .arg(name)
            .timeout(ASK_TIMEOUT);
        Ok(self.runner.run(&inspect)?.status == 0)
    }

    /// droidless's own image for `jdk_major`, and whether it is there with its recipe's label.
    /// It only asks; it builds nothing.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `jdk_major` has no droidless image, and in the `run` stage
    /// when `docker` cannot be run.
    pub fn own_image(&self, jdk_major: u32) -> Result<OwnImage> {
        let base = image_base(Some(jdk_major))?;
        let recipe = recipe(DOCKERFILE, &base);
        let tag = Self::image_tag(VERSION, jdk_major, &base);
        let inspect = self
            .command()
            .arg("image")
            .arg("inspect")
            .arg("--format")
            .arg(format!("{{{{index .Config.Labels \"{RECIPE_LABEL}\"}}}}"))
            .arg(&tag)
            .timeout(ASK_TIMEOUT);
        let output = self.runner.run(&inspect)?;
        let present =
            output.status == 0 && String::from_utf8_lossy(&output.stdout).trim() == recipe;
        Ok(OwnImage {
            tag,
            jdk_major,
            base,
            recipe,
            present,
        })
    }

    /// Builds `image` for `linux/amd64` from [`DOCKERFILE`] on stdin, with no build context,
    /// showing Docker's output on stderr.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when `docker build` fails.
    pub fn build_image(&self, image: &OwnImage, ui: &Ui<'_>) -> Result<()> {
        ui.messages().line(&format!(
            "Building the droidless image (JDK {}) once…",
            image.jdk_major
        ));
        let build = self
            .command()
            .arg("build")
            .arg("--platform")
            .arg("linux/amd64")
            .arg("--build-arg")
            .arg(format!("BASE={}", image.base))
            .arg("--build-arg")
            .arg(format!("RECIPE={}", image.recipe))
            .arg("-t")
            .arg(&image.tag)
            .arg("-")
            .stdin_bytes(DOCKERFILE.as_bytes().to_vec())
            .streams(Streams::Stderr);
        let output = self.runner.run(&build)?;
        if output.status != 0 {
            return Err(Error::new(
                Stage::Run,
                format!(
                    "docker could not build the droidless image {} (exit {})",
                    image.tag, output.status
                ),
            )
            .with_fix("read docker's output above, then run it again"));
        }
        Ok(())
    }

    /// Whether the daemon is rootless, where `--user` maps to a subordinate id (D9).
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the daemon does not answer.
    pub fn rootless(&self) -> Result<bool> {
        let info = self
            .command()
            .arg("info")
            .arg("--format")
            .arg("{{.SecurityOptions}}")
            .timeout(ASK_TIMEOUT);
        let output = self.runner.run(&info)?;
        if output.status != 0 {
            return Err(not_running());
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "rootless"))
    }

    /// The runner `docker` commands go through.
    #[must_use]
    pub fn runner(&self) -> &'r dyn ProcessRunner {
        self.runner
    }

    /// `docker`, with only the parent's variables the CLI needs to reach its daemon (D9).
    #[must_use]
    pub fn command(&self) -> Command {
        Command::new("docker").env_policy(EnvPolicy::Only(
            DOCKER_VARIABLES.map(str::to_owned).to_vec(),
        ))
    }
}

fn not_running() -> Error {
    Error::new(Stage::Run, "docker is not running")
        .with_fix("start Docker Desktop or colima, then run it again")
}

/// The first 12 hex digits of SHA-256(`dockerfile` ‖ `base`).
fn recipe(dockerfile: &str, base: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(dockerfile.as_bytes());
    hash.update(base.as_bytes());
    hash.finalize()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `^[a-z0-9][a-z0-9._/:@-]*$`: never a leading `-`, which `docker run` would read as an option.
fn is_image_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let mut bytes = name.bytes();
    bytes.next().is_some_and(plain) && bytes.all(|b| plain(b) || b"._/:@-".contains(&b))
}

#[cfg(test)]
#[path = "docker_test.rs"]
mod tests;
