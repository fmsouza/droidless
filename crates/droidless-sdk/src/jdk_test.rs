use std::path::{Path, PathBuf};

use droidless_core::{
    Arch, Command, Dirs, Env, EnvPolicy, Os, Output, Platform, Stage, UserConfig,
};
use droidless_testkit::{ScriptedProcessRunner, fake_java_home, fake_jdk};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;
use crate::Places;

const LINUX: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};
const MACOS: Platform = Platform {
    os: Os::Macos,
    arch: Arch::Aarch64,
};

struct World {
    dir: TempDir,
    pairs: Vec<(String, String)>,
    dirs: Dirs,
    config: UserConfig,
    /// The variables the search keeps from what it runs.
    scrub: Vec<String>,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let dirs = Dirs {
        config: root.join("config"),
        data: root.join("data"),
        state: root.join("state"),
        cache: root.join("cache"),
        runtime: None,
    };
    World {
        dir,
        pairs: Vec::new(),
        dirs,
        config: UserConfig::default(),
        scrub: Vec::new(),
    }
}

impl World {
    fn jdk(&self, name: &str, version: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        fake_jdk(&path, version).unwrap();
        path
    }

    fn set(&mut self, name: &str, value: &Path) {
        self.pairs
            .push((name.to_owned(), value.display().to_string()));
    }

    fn require(
        &self,
        platform: Platform,
        flag: Option<&Path>,
        minimum: u32,
        runner: &ScriptedProcessRunner,
    ) -> droidless_core::Result<Jdk> {
        self.require_with_env_os(platform.os, platform, flag, minimum, runner)
    }

    fn require_with_env_os(
        &self,
        env_os: Os,
        platform: Platform,
        flag: Option<&Path>,
        minimum: u32,
        runner: &ScriptedProcessRunner,
    ) -> droidless_core::Result<Jdk> {
        let env = Env::for_os(env_os, self.pairs.clone());
        require_jdk(
            &Places {
                env: &env,
                dirs: &self.dirs,
                config: &self.config,
                platform,
                project: None,
                scrub: &self.scrub,
            },
            flag,
            minimum,
            runner,
        )
    }
}

fn answer(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: Zeroizing::new(stdout.as_bytes().to_vec()),
        stderr: Zeroizing::new(Vec::new()),
    }
}

#[test]
fn require_jdk_takes_java_home_when_no_flag_is_given() {
    // Arrange
    let mut world = world();
    let home = world.jdk("jdk", "21.0.4");
    world.set("JAVA_HOME", &home);

    // Act
    let jdk = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap();

    // Assert
    assert_eq!(jdk.home, home);
    assert_eq!((jdk.major, jdk.version.as_str()), (21, "21.0.4"));
    assert_eq!(jdk.source, JdkSource::JavaHome);
    assert_eq!(
        jdk.tool("jarsigner"),
        home.join("bin").join(if cfg!(windows) {
            "jarsigner.exe"
        } else {
            "jarsigner"
        })
    );
}

#[test]
fn require_jdk_takes_the_flag_when_every_other_place_has_one() {
    // Arrange
    let mut world = world();
    let flag = world.jdk("flag", "17.0.1");
    let other = world.jdk("other", "21.0.4");
    world.set("JAVA_HOME", &other);
    world.set("DROIDLESS_JDK", &other);
    world.config.jdk_path = Some(other);

    // Act
    let jdk = world
        .require(LINUX, Some(&flag), 17, &ScriptedProcessRunner::new())
        .unwrap();

    // Assert
    assert_eq!((jdk.home, jdk.source), (flag, JdkSource::Flag));
}

#[test]
fn require_jdk_takes_the_env_variable_when_the_config_also_names_one() {
    // Arrange
    let mut world = world();
    let named = world.jdk("named", "17.0.1");
    world.set("DROIDLESS_JDK", &named);
    world.config.jdk_path = Some(world.jdk("config", "21.0.4"));

    // Act
    let jdk = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap();

    // Assert
    assert_eq!(jdk.source, JdkSource::DroidlessEnv);
}

#[test]
fn require_jdk_takes_the_user_config_when_java_home_is_also_set() {
    // Arrange
    let mut world = world();
    let home = world.jdk("home", "17.0.1");
    world.set("JAVA_HOME", &home);
    world.config.jdk_path = Some(world.jdk("config", "21.0.4"));

    // Act
    let jdk = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap();

    // Assert
    assert_eq!(jdk.source, JdkSource::UserConfig);
}

#[test]
fn require_jdk_is_exit_11_when_the_jdk_is_older_than_the_minimum() {
    // Arrange
    let mut world = world();
    let home = world.jdk("old", "11.0.2");
    world.set("JAVA_HOME", &home);

    // Act
    let error = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Sdk);
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        format!(
            "{} (from JAVA_HOME) is a JDK 11; this project needs 17 or later",
            home.display()
        )
    );
    assert_eq!(
        error.fix(),
        Some("install a JDK 17 or later and pass --jdk <path>, or set jdk: in droidless.yml")
    );
}

#[test]
fn require_jdk_reads_the_major_when_the_version_is_the_legacy_1_8() {
    // Arrange
    let mut world = world();
    let home = world.jdk("eight", "1.8.0_292");
    world.set("JAVA_HOME", &home);

    // Act
    let error = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap_err();

    // Assert
    assert!(error.cause().contains("is a JDK 8;"));
}

#[test]
fn require_jdk_is_exit_11_when_the_home_has_no_jarsigner() {
    // Arrange
    let mut world = world();
    let home = world.dir.path().join("jre");
    fake_java_home(&home, "21.0.4", &["java", "keytool"]).unwrap();
    world.set("JAVA_HOME", &home);

    // Act
    let error = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        format!(
            "{} (from JAVA_HOME) has no jarsigner; it is a JRE",
            home.display()
        )
    );
    assert_eq!(error.fix(), Some("install a JDK"));
}

#[test]
fn require_jdk_is_exit_11_when_the_home_is_not_a_jdk() {
    // Arrange
    let mut world = world();
    let empty = world.dir.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    world.config.jdk_path = Some(empty.clone());

    // Act
    let error = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        format!(
            "{} (from jdk.path in the user config) is not a JDK",
            empty.display()
        )
    );
    assert_eq!(
        error.fix(),
        Some("fix jdk.path in the user config, or pass --jdk <path>")
    );
}

#[test]
fn require_jdk_is_exit_11_when_there_is_none() {
    // Arrange
    let world = world();

    // Act
    let error = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(error.cause(), "no JDK found");
    assert_eq!(
        error.fix(),
        Some("install a JDK 17 or later and set JAVA_HOME, or pass --jdk <path>")
    );
}

#[cfg(unix)]
#[test]
fn require_jdk_resolves_the_home_when_java_on_path_is_a_symlink() {
    // Arrange
    let mut world = world();
    let home = world.jdk("real", "21.0.4");
    let bin = world.dir.path().join("pathdir");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(home.join("bin").join("java"), bin.join("java")).unwrap();
    world.set("PATH", &bin);

    // Act
    let jdk = world
        .require(LINUX, None, 17, &ScriptedProcessRunner::new())
        .unwrap();

    // Assert
    assert_eq!(jdk.source, JdkSource::Path);
    assert_eq!(jdk.home, std::fs::canonicalize(&home).unwrap());
}

#[test]
fn require_jdk_asks_java_home_when_path_java_is_apples_stub() {
    // Arrange
    let mut world = world();
    let home = world.jdk("installed", "21.0.4");
    world.set("PATH", Path::new("/usr/bin"));
    let runner = ScriptedProcessRunner::new().then(answer(0, &format!("{}\n", home.display())));

    // Act
    let jdk = world.require(MACOS, None, 17, &runner).unwrap();

    // Assert
    assert_eq!((jdk.home, jdk.source), (home, JdkSource::Path));
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].program, "/usr/libexec/java_home");
    assert_eq!(ran[0].args, ["-v", "17+"]);
    assert_eq!(ran[0].env_policy, EnvPolicy::Tool);
    assert_eq!(ran[0].timeout, Some(std::time::Duration::from_secs(10)));
}

#[test]
fn java_home_never_sees_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange
    let mut world = world();
    let home = world.jdk("installed", "21.0.4");
    world.set("PATH", Path::new("/usr/bin"));
    world.scrub = vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()];
    let runner = ScriptedProcessRunner::new().then(answer(0, &format!("{}\n", home.display())));

    // Act
    let jdk = world.require(MACOS, None, 17, &runner);

    // Assert
    assert_eq!(jdk.unwrap().home, home);
    let ran = runner.ran();
    assert_eq!(ran[0].program, "/usr/libexec/java_home");
    let parent = Env::from_pairs([
        ("MY_KEY", "a2V5c3RvcmU="),
        ("MY_KEY_FILE", "/keys/upload.p12"),
        ("MY_KEY_PASSWORD", "hunter2-store-password"),
        ("MY_KEY_PASSWORD_FILE", "/keys/password"),
        ("PATH", "/usr/bin"),
    ]);
    let names: Vec<String> = droidless_core::child_env(&parent, &ran[0])
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["DROIDLESS_NO_SECRET_STORE", "PATH"]);
}

#[test]
fn require_jdk_is_exit_11_when_java_home_finds_no_jdk_for_the_stub() {
    // Arrange
    let mut world = world();
    world.set("PATH", Path::new("/usr/bin"));
    let runner = ScriptedProcessRunner::new().then(answer(1, ""));

    // Act
    let error = world.require(MACOS, None, 17, &runner).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(error.cause(), "no JDK found");
}

#[test]
fn require_jdk_never_runs_a_process_when_a_place_before_path_has_one() {
    // Arrange
    let mut world = world();
    let home = world.jdk("home", "21.0.4");
    world.set("JAVA_HOME", &home);
    world.set("PATH", Path::new("/usr/bin"));
    let runner = ScriptedProcessRunner::new();

    // Act
    world.require(MACOS, None, 17, &runner).unwrap();

    // Assert
    assert_eq!(runner.ran(), Vec::<Command>::new());
}

#[test]
fn require_jdk_asks_java_home_when_the_platform_is_macos_whatever_the_env_reports() {
    // Arrange
    let mut world = world();
    let home = world.jdk("installed", "21.0.4");
    world.set("PATH", Path::new("/usr/bin"));
    let runner = ScriptedProcessRunner::new().then(answer(0, &format!("{}\n", home.display())));

    // Act
    let jdk = world
        .require_with_env_os(Os::Windows, MACOS, None, 17, &runner)
        .unwrap();

    // Assert
    assert_eq!(jdk.home, home);
    assert_eq!(runner.ran().len(), 1);
}
