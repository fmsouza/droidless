use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Command, EnvPolicy, Error, Os, ProcessRunner, Result, Stage, fs};

use crate::Places;

/// Apple's stand-in for `java`, which opens a dialog instead of running a JDK.
const APPLE_STUB: &str = "/usr/bin/java";
const JAVA_HOME_TOOL: &str = "/usr/libexec/java_home";
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// Where a JDK was named, in the order the search looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JdkSource {
    Flag,
    DroidlessEnv,
    UserConfig,
    JavaHome,
    Path,
}

impl JdkSource {
    /// How a message names the place: what the user would change to fix it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Flag => "--jdk",
            Self::DroidlessEnv => "DROIDLESS_JDK",
            Self::UserConfig => "jdk.path in the user config",
            Self::JavaHome => "JAVA_HOME",
            Self::Path => "java on PATH",
        }
    }
}

/// A JDK a build uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jdk {
    pub home: PathBuf,
    /// The major version: 17 for `17.0.9`, 8 for `1.8.0_292`.
    pub major: u32,
    /// The `JAVA_VERSION` of its `release` file.
    pub version: String,
    pub source: JdkSource,
}

impl Jdk {
    /// `<home>/bin/<name>`, with `.exe` on Windows.
    #[must_use]
    pub fn tool(&self, name: &str) -> PathBuf {
        self.home.join("bin").join(format!("{name}{EXE}"))
    }
}

/// Finds a JDK of at least `minimum` in the order of D10: the flag, `DROIDLESS_JDK`, `jdk.path`,
/// `JAVA_HOME`, then `java` on `PATH`. On macOS, where `/usr/bin/java` is Apple's stub, the last
/// asks `/usr/libexec/java_home` instead, kept from the variables `places.scrub` names. A place
/// that is set and is no good is an error: it is never skipped for the next one.
///
/// # Errors
///
/// Fails in the `sdk` stage when no JDK is found, or the one found is not a JDK, has no
/// `jarsigner` or is older than `minimum`.
pub fn require_jdk(
    places: &Places<'_>,
    flag: Option<&Path>,
    minimum: u32,
    runner: &dyn ProcessRunner,
) -> Result<Jdk> {
    let named = |name: &str| {
        places
            .env
            .get(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let explicit = [
        (JdkSource::Flag, flag.map(Path::to_path_buf)),
        (JdkSource::DroidlessEnv, named("DROIDLESS_JDK")),
        (JdkSource::UserConfig, places.config.jdk_path.clone()),
        (JdkSource::JavaHome, named("JAVA_HOME")),
    ];
    for (source, home) in explicit {
        if let Some(home) = home {
            return inspect(home, source, minimum);
        }
    }
    match java_on_path(places, minimum, runner)? {
        Some(home) => inspect(home, JdkSource::Path, minimum),
        None => Err(Error::new(Stage::Sdk, "no JDK found").with_fix(format!(
            "install a JDK {minimum} or later and set JAVA_HOME, or pass --jdk <path>"
        ))),
    }
}

/// The home of the first `java` on `PATH`; on macOS `java_home`'s answer when that is the stub.
fn java_on_path(
    places: &Places<'_>,
    minimum: u32,
    runner: &dyn ProcessRunner,
) -> Result<Option<PathBuf>> {
    let os = places.platform.os;
    let (separator, slash, exe) = if os == Os::Windows {
        (';', '\\', ".exe")
    } else {
        (':', '/', "")
    };
    let path = places.env.get("PATH").unwrap_or("");
    for dir in path.split(separator).filter(|dir| !dir.is_empty()) {
        let candidate = PathBuf::from(format!("{dir}{slash}java{exe}"));
        if os == Os::Macos && candidate == Path::new(APPLE_STUB) {
            return ask_java_home(minimum, places.scrub, runner);
        }
        if fs::is_executable_file(&candidate) {
            let resolved = fs::canonicalize(&candidate)?;
            return Ok(resolved
                .parent()
                .and_then(Path::parent)
                .map(Path::to_path_buf));
        }
    }
    Ok(None)
}

fn ask_java_home(
    minimum: u32,
    scrub: &[String],
    runner: &dyn ProcessRunner,
) -> Result<Option<PathBuf>> {
    let command = Command::new(JAVA_HOME_TOOL)
        .arg("-v")
        .arg(format!("{minimum}+"))
        .env_policy(EnvPolicy::Tool)
        .scrub(scrub.iter().cloned())
        .timeout(Duration::from_secs(10));
    let output = runner.run(&command)?;
    if output.status != 0 {
        return Ok(None);
    }
    let printed = String::from_utf8_lossy(&output.stdout);
    let home = printed.trim();
    Ok((!home.is_empty()).then(|| PathBuf::from(home)))
}

/// Checks that `home` is a JDK of at least `minimum`.
fn inspect(home: PathBuf, source: JdkSource, minimum: u32) -> Result<Jdk> {
    let label = source.label();
    let not_a_jdk = || {
        Error::new(
            Stage::Sdk,
            format!("{} (from {label}) is not a JDK", home.display()),
        )
        .with_fix(format!("fix {label}, or pass --jdk <path>"))
    };
    let release = fs::read_optional(&home.join("release"))?.ok_or_else(not_a_jdk)?;
    let version = java_version(&String::from_utf8_lossy(&release)).ok_or_else(not_a_jdk)?;
    let jdk = Jdk {
        major: major_of(&version).ok_or_else(not_a_jdk)?,
        version,
        home: home.clone(),
        source,
    };
    if !fs::is_executable_file(&jdk.tool("java")) {
        return Err(not_a_jdk());
    }
    for tool in ["keytool", "jarsigner"] {
        if !fs::is_executable_file(&jdk.tool(tool)) {
            return Err(Error::new(
                Stage::Sdk,
                format!(
                    "{} (from {label}) has no {tool}; it is a JRE",
                    home.display()
                ),
            )
            .with_fix("install a JDK"));
        }
    }
    if jdk.major < minimum {
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "{} (from {label}) is a JDK {}; this project needs {minimum} or later",
                home.display(),
                jdk.major
            ),
        )
        .with_fix(format!(
            "install a JDK {minimum} or later and pass --jdk <path>, or set jdk: in droidless.yml"
        )));
    }
    Ok(jdk)
}

/// The value of `JAVA_VERSION` in a `release` file.
fn java_version(release: &str) -> Option<String> {
    release.lines().find_map(|line| {
        let value = line.trim().strip_prefix("JAVA_VERSION=")?;
        Some(value.trim().trim_matches('"').to_owned())
    })
}

/// 17 for `17.0.9`; 8 for the older `1.8.0_292`.
fn major_of(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        return parts.next()?.parse().ok();
    }
    Some(first)
}

#[cfg(test)]
#[path = "jdk_test.rs"]
mod tests;
