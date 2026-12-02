//! Docker for `--docker`: finding the CLI and its daemon (D12), and droidless's build image and
//! its kits, made on demand from the Dockerfiles in this crate, which hold nothing of Google's SDK
//! (D2, D3, D10, M8 D14).

use std::path::Path;
use std::time::Duration;

use droidless_core::{
    Arch, Command, EnvPolicy, Error, Os, Platform, ProcessRunner, Result, Stage, Streams, ToolPins,
    Ui, image_base, tool_pins,
};
use sha2::{Digest, Sha256};

use crate::pack::Pull;

/// The recipe of droidless's build image: the base and nothing of Google's SDK (D2).
pub const DOCKERFILE: &str = include_str!("../docker/Dockerfile");
/// The node kit's recipe, built on droidless's build image (M8 D14).
pub const NODE_DOCKERFILE: &str = include_str!("../docker/node.Dockerfile");
/// The rust kit's recipe, built on droidless's build image or on its node kit (M8 D14).
pub const RUST_DOCKERFILE: &str = include_str!("../docker/rust.Dockerfile");

/// The volume of npm's cache and corepack's package managers, at `/npm` (M8 D15).
pub const NPM_VOLUME: &str = "droidless-npm";
/// The volume of cargo's registry, at `/usr/local/cargo/registry` (M8 D15).
pub const CARGO_VOLUME: &str = "droidless-cargo";

/// The Rust targets of Android's four ABIs: what Tauri builds by default (M8 D10) and what the
/// rust kit installs (M8 D14), whose recipe hashes them.
pub const RUST_ANDROID_TARGETS: [&str; 4] = [
    "aarch64-linux-android",
    "armv7-linux-androideabi",
    "i686-linux-android",
    "x86_64-linux-android",
];

/// The version in the image's tag: the workspace's.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The label that holds an image's recipe, checked before an existing tag is trusted.
const RECIPE_LABEL: &str = "io.github.fmsouza.droidless.recipe";
/// The parent's variables the Docker CLI gets (D9): where the daemon is and how to reach it. A
/// tool container's `env:` may not name one, which would steer the CLI (M8 D17).
pub const DOCKER_VARIABLES: [&str; 9] = [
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
/// How long the check that Docker runs `linux/amd64` programs may take, emulated.
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);
/// How long that check may take when it may pull the base first.
const PULLING_PROBE_TIMEOUT: Duration = Duration::from_secs(600);
/// The names `droidless.yml`'s `image:` gives droidless's own image (pre-flight 33).
const OWN_NAMES: [&str; 2] = ["droidless", "droidless:latest"];

/// The Docker CLI, with a daemon that answered.
#[derive(Debug, Clone, Copy)]
pub struct Docker<'r> {
    runner: &'r dyn ProcessRunner,
}

/// What droidless's image holds on top of the JDK (M8 D14): nothing, Node.js for a
/// `react-native` project, Rust and cargo-ndk for a `cargo` one, or both for a `tauri` one, each
/// kit a layer built on the image under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    Base,
    Node,
    Rust,
    /// The rust layer built on the node kit.
    NodeRust,
}

impl Kit {
    /// The kit's segment of the image's tag; the base has none.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Base => "",
            Self::Node => "node",
            Self::Rust => "rust",
            Self::NodeRust => "node-rust",
        }
    }

    /// The kit this one is built on; the base is built on its pin.
    fn below(self) -> Option<Self> {
        match self {
            Self::Base => None,
            Self::Node | Self::Rust => Some(Self::Base),
            Self::NodeRust => Some(Self::Node),
        }
    }

    /// The Dockerfile of this kit's own layer.
    fn dockerfile(self) -> &'static str {
        match self {
            Self::Base => DOCKERFILE,
            Self::Node => NODE_DOCKERFILE,
            Self::Rust | Self::NodeRust => RUST_DOCKERFILE,
        }
    }

    /// The kits from the base up to this one, this one last.
    fn layers(self) -> Vec<Self> {
        let mut layers = vec![self];
        while let Some(below) = layers.last().and_then(|kit| kit.below()) {
            layers.push(below);
        }
        layers.reverse();
        layers
    }

    /// The build arguments of this kit's own layer, after `BASE` and `RECIPE`: its pins, then for
    /// a rust layer the targets; cargo-ndk's pin goes in as `CARGO_TOOL_VERSION`. The recipe
    /// hashes their values in this order.
    fn build_args(self, pins: &ToolPins) -> Vec<(&'static str, String)> {
        match self {
            Self::Base => Vec::new(),
            Self::Node => vec![
                ("NODE_VERSION", pins.node.clone()),
                ("NODE_SHA256_LINUX_X64", pins.node_sha256_linux_x64.clone()),
            ],
            Self::Rust | Self::NodeRust => vec![
                ("RUSTUP_VERSION", pins.rustup.clone()),
                (
                    "RUSTUP_INIT_SHA256_LINUX_X64",
                    pins.rustup_init_sha256_linux_x64.clone(),
                ),
                ("IMAGE_RUST", pins.rust.clone()),
                ("CARGO_TOOL_VERSION", pins.cargo_ndk.clone()),
                ("RUST_TARGETS", RUST_ANDROID_TARGETS.join(",")),
            ],
        }
    }
}

/// droidless's own image for one JDK and kit: its tag, what it is made from, and whether an image
/// with that tag and recipe is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnImage {
    pub tag: String,
    pub jdk_major: u32,
    pub kit: Kit,
    /// What the Dockerfile's `BASE` gets: the base pin for droidless's build image, the tag of
    /// the image under it for a kit.
    pub base: String,
    /// The 12 hex digits the image is labelled with: of SHA-256(every Dockerfile from the base up
    /// ‖ the base pin ‖ each kit layer's pins, and `RUST_ANDROID_TARGETS` for a rust layer).
    pub recipe: String,
    pub present: bool,
    /// The images under it, from the base up; empty for the base. Each of those has an empty
    /// chain of its own.
    pub chain: Vec<OwnImage>,
    /// The build arguments after `BASE` and `RECIPE`.
    args: Vec<(&'static str, String)>,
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

    /// `droidless:<version>-jdk<major>-<recipe>` for the base, `droidless:<version>-jdk<major>-
    /// <kit>-<recipe>` for a kit, the recipe being [`image_recipe`]'s, so an image made from
    /// another recipe is never trusted.
    #[must_use]
    pub fn image_tag(version: &str, jdk_major: u32, kit: Kit, recipe: &str) -> String {
        match kit {
            Kit::Base => format!("droidless:{version}-jdk{jdk_major}-{recipe}"),
            kit => format!("droidless:{version}-jdk{jdk_major}-{}-{recipe}", kit.name()),
        }
    }

    /// The image the build container runs: `project_image`, the `image:` of `droidless.yml`, as
    /// it is, else droidless's own for `jdk_major` and `kit`, built first when it is not there,
    /// with the layers under it that are not. `droidless` and `droidless:latest` name droidless's
    /// own.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `project_image` is not an image name, names droidless's
    /// repository with another tag, or `jdk_major` has no droidless image, and in the `run` stage
    /// when `docker build` fails.
    pub fn ensure_image(
        &self,
        project_image: Option<&str>,
        jdk_major: u32,
        kit: Kit,
        ui: &Ui<'_>,
    ) -> Result<String> {
        match self.image_for(project_image, jdk_major, kit)? {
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
    pub fn image_for(
        &self,
        project_image: Option<&str>,
        jdk_major: u32,
        kit: Kit,
    ) -> Result<ImageChoice> {
        if let Some(name) = project_image {
            if !is_image_name(name) {
                return Err(Error::new(
                    Stage::Config,
                    "image in droidless.yml is not a docker image name",
                )
                .with_fix("fix image"));
            }
            if !OWN_NAMES.contains(&name) {
                // Only droidless makes `droidless:*` images here: the tag of droidless's own is
                // trusted by its recipe label, which anyone can compute (pre-flight 33).
                if hub_repository(name) == "droidless" {
                    return Err(Error::new(
                        Stage::Config,
                        format!(
                            "image in droidless.yml names {name}, but only droidless makes \
                             droidless images"
                        ),
                    )
                    .with_fix(
                        "write image: droidless for droidless's own, or name an image of another \
                         repository",
                    ));
                }
                return Ok(ImageChoice::Project(name.to_owned()));
            }
        }
        Ok(ImageChoice::Own(self.own_image(jdk_major, kit)?))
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

    /// droidless's own image for `jdk_major` and `kit`, with the images under it, and whether
    /// each is there with its recipe's label. It only asks; it builds nothing.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `jdk_major` has no droidless image, and in the `run` stage
    /// when `docker` cannot be run.
    pub fn own_image(&self, jdk_major: u32, kit: Kit) -> Result<OwnImage> {
        let pin = image_base(Some(jdk_major))?;
        let pins = tool_pins()?;
        let mut images: Vec<OwnImage> = Vec::new();
        for layer in kit.layers() {
            let base = images
                .last()
                .map_or_else(|| pin.clone(), |below| below.tag.clone());
            let recipe = recipe(layer, &pin, &pins);
            let tag = Self::image_tag(VERSION, jdk_major, layer, &recipe);
            let present = self.labelled(&tag, &recipe)?;
            images.push(OwnImage {
                tag,
                jdk_major,
                kit: layer,
                base,
                recipe,
                present,
                chain: Vec::new(),
                args: layer.build_args(&pins),
            });
        }
        let mut image = images.pop().ok_or_else(|| {
            Error::new(Stage::Run, "droidless's image has no layer")
                .with_fix("report this as a bug")
        })?;
        image.chain = images;
        Ok(image)
    }

    /// Whether an image tagged `tag` is here, labelled with `recipe`.
    fn labelled(&self, tag: &str, recipe: &str) -> Result<bool> {
        let inspect = self
            .command()
            .arg("image")
            .arg("inspect")
            .arg("--format")
            .arg(format!("{{{{index .Config.Labels \"{RECIPE_LABEL}\"}}}}"))
            .arg(tag)
            .timeout(ASK_TIMEOUT);
        let output = self.runner.run(&inspect)?;
        Ok(output.status == 0 && String::from_utf8_lossy(&output.stdout).trim() == recipe)
    }

    /// Builds `image` for `linux/amd64`, with the images under it from the lowest that is missing
    /// or stale up, each `FROM` the one under it: its Dockerfile on stdin, no build context, its
    /// pins as build arguments, and Docker's output on stderr.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when a `docker build` fails.
    pub fn build_image(&self, image: &OwnImage, ui: &Ui<'_>) -> Result<()> {
        let layers: Vec<&OwnImage> = image.chain.iter().chain([image]).collect();
        // The image itself is built even when it says it is here: the caller asked for it.
        let first = layers
            .iter()
            .position(|layer| !layer.present)
            .unwrap_or(layers.len().saturating_sub(1));
        for layer in layers.into_iter().skip(first) {
            self.build_layer(layer, ui)?;
        }
        Ok(())
    }

    /// Builds the one layer `image`, `FROM` its `base`.
    fn build_layer(&self, image: &OwnImage, ui: &Ui<'_>) -> Result<()> {
        let named = match image.kit {
            Kit::Base => String::new(),
            kit => format!(" {}", kit.name()),
        };
        ui.messages().line(&format!(
            "Building the droidless{named} image (JDK {}) once…",
            image.jdk_major
        ));
        let mut build = self
            .command()
            .arg("build")
            .arg("--platform")
            .arg("linux/amd64")
            .arg("--build-arg")
            .arg(format!("BASE={}", image.base))
            .arg("--build-arg")
            .arg(format!("RECIPE={}", image.recipe));
        for (name, value) in &image.args {
            build = build.arg("--build-arg").arg(format!("{name}={value}"));
        }
        let build = build
            .arg("-t")
            .arg(&image.tag)
            .arg("-")
            .stdin_bytes(image.kit.dockerfile().as_bytes().to_vec())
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

    /// D12, pre-flight 32: on a Linux host that is not x86-64, fails unless Docker runs
    /// `linux/amd64` programs, which needs the kernel's amd64 emulation (binfmt). It runs `true` in
    /// the pinned base of droidless's image for `jdk_major` (the default JDK's when that one has
    /// none), with no network; `pull` says whether Docker may pull that base first, as the image
    /// build would. Called before any image is built or container run, so an image build or a
    /// pack read never fails first with a cause of its own. A check that cannot itself be run, or
    /// fails otherwise, says nothing: what follows reports its own failure.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the base cannot be executed (`exec format error`).
    pub fn require_amd64(
        &self,
        host: Platform,
        jdk_major: Option<u32>,
        pull: Pull,
        ui: &Ui<'_>,
    ) -> Result<()> {
        if host.os != Os::Linux || host.arch == Arch::X86_64 {
            return Ok(());
        }
        let base = image_base(jdk_major).or_else(|_| image_base(None))?;
        if pull == Pull::Missing {
            let name = base.split_once('@').map_or(base.as_str(), |(name, _)| name);
            ui.messages().line(&format!(
                "Checking that docker runs linux/amd64 programs with {name}, pulled first if it \
                 is not here …"
            ));
        }
        if self.cannot_exec_amd64(&base, pull) {
            return Err(cannot_run_amd64());
        }
        Ok(())
    }

    /// Whether `image` fails to run `true` as `linux/amd64` with an `exec format error`, pulled
    /// first only as `pull` allows. A check that cannot itself be run says no.
    #[must_use]
    pub fn cannot_exec_amd64(&self, image: &str, pull: Pull) -> bool {
        let (pull, timeout) = match pull {
            Pull::Never => ("never", PROBE_TIMEOUT),
            Pull::Missing => ("missing", PULLING_PROBE_TIMEOUT),
        };
        let probe = self
            .command()
            .arg("run")
            .arg("--rm")
            .arg("--pull")
            .arg(pull)
            .arg("--platform")
            .arg("linux/amd64")
            .arg("--network")
            .arg("none")
            .arg(image)
            .arg("true")
            .timeout(timeout);
        self.runner.run(&probe).is_ok_and(|output| {
            output.status != 0
                && String::from_utf8_lossy(&output.stderr)
                    .to_ascii_lowercase()
                    .contains("exec format error")
        })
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

/// D12's error for a Linux system whose Docker cannot run `linux/amd64` programs.
#[must_use]
pub fn cannot_run_amd64() -> Error {
    Error::new(
        Stage::Run,
        "this system's docker cannot run linux/amd64 programs (exec format error)",
    )
    .with_fix(
        "install amd64 emulation for docker with binfmt (docker run --privileged --rm \
         tonistiigi/binfmt --install amd64), then run it again",
    )
}

fn not_running() -> Error {
    Error::new(Stage::Run, "docker is not running")
        .with_fix("start Docker Desktop or colima, then run it again")
}

/// The recipe of droidless's image for `jdk_major` and `kit`, as its tag and label carry it.
///
/// # Errors
///
/// Fails in the `config` stage when `jdk_major` has no droidless image, and in the `run` stage
/// when `versions.env` cannot be read, which a test proves it can.
pub fn image_recipe(jdk_major: u32, kit: Kit) -> Result<String> {
    Ok(recipe(kit, &image_base(Some(jdk_major))?, &tool_pins()?))
}

/// The volume of a kit's rustup home, at `/usr/local/rustup`: `droidless-rustup-<recipe>`, so a
/// new kit gets a new volume and a stale toolchain never shadows the image's (M8 D15).
#[must_use]
pub fn rustup_volume(recipe: &str) -> String {
    format!("droidless-rustup-{recipe}")
}

/// The volume Docker mounts over `<js_root>/node_modules` in place: `droidless-node-<12 hex of
/// SHA-256(js_root)>`, `js_root` being canonical, so the container's packages never mix with the
/// host's (M8 D15).
#[must_use]
pub fn node_modules_volume(js_root: &Path) -> String {
    format!(
        "droidless-node-{}",
        digest_bytes(&[js_root.as_os_str().as_encoded_bytes()])
    )
}

/// The first 12 hex digits of SHA-256(every Dockerfile from the base up to `kit` ‖ `base` ‖ each
/// kit layer's pins, and [`RUST_ANDROID_TARGETS`] for a rust layer); for the base,
/// SHA-256(Dockerfile ‖ `base`), as M7b's.
fn recipe(kit: Kit, base: &str, pins: &ToolPins) -> String {
    let layers = kit.layers();
    let mut parts: Vec<String> = layers
        .iter()
        .map(|layer| layer.dockerfile().to_owned())
        .collect();
    parts.push(base.to_owned());
    for layer in &layers {
        parts.extend(layer.build_args(pins).into_iter().map(|(_, value)| value));
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    digest(&parts)
}

/// The first 12 hex digits of SHA-256(`parts` one after another).
fn digest(parts: &[&str]) -> String {
    let bytes: Vec<&[u8]> = parts.iter().map(|part| part.as_bytes()).collect();
    digest_bytes(&bytes)
}

fn digest_bytes(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The repository `name` means on Docker Hub, without its tag, digest, registry or `library/`:
/// `droidless` for `docker.io/library/droidless:1`. Another registry's is left as it is.
fn hub_repository(name: &str) -> &str {
    let name = name.split_once('@').map_or(name, |(name, _)| name);
    let name = match name.rsplit_once(':') {
        Some((repository, tag)) if !tag.contains('/') => repository,
        _ => name,
    };
    let name = ["docker.io/", "index.docker.io/", "registry-1.docker.io/"]
        .iter()
        .find_map(|registry| name.strip_prefix(registry))
        .unwrap_or(name);
    name.strip_prefix("library/").unwrap_or(name)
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
