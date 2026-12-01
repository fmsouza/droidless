use std::path::{Path, PathBuf};

use droidless_core::{Arch, Dirs, Env, Os, Platform, Stage, UserConfig};
use droidless_testkit::fake_sdk;
use tempfile::TempDir;

use super::*;

const LINUX: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};

struct World {
    dir: TempDir,
    pairs: Vec<(String, String)>,
    dirs: Dirs,
    config: UserConfig,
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
        pairs: vec![("HOME".to_owned(), root.join("home").display().to_string())],
        dir,
        dirs,
        config: UserConfig::default(),
    }
}

impl World {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn sdk(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fake_sdk(&path, &["platforms;android-35"]).unwrap();
        path
    }

    fn set(&mut self, name: &str, value: &Path) {
        self.pairs
            .push((name.to_owned(), value.display().to_string()));
    }

    fn find(&self, flag: Option<&Path>, project: Option<&Path>) -> Result<Option<Sdk>> {
        let env = Env::for_os(Os::Linux, self.pairs.clone());
        find_sdk(
            &Places {
                env: &env,
                dirs: &self.dirs,
                config: &self.config,
                platform: LINUX,
                project,
                scrub: &[],
            },
            flag,
        )
    }
}

/// An `sdk.dir` line as Java reads it: a backslash of a Windows path is doubled.
fn properties_line(path: &Path) -> String {
    format!(
        "sdk.dir={}\n",
        path.display().to_string().replace('\\', "\\\\")
    )
}

fn write_local_properties(project: &Path, body: &str) {
    std::fs::create_dir_all(project).unwrap();
    std::fs::write(project.join("local.properties"), body).unwrap();
}

#[test]
fn find_sdk_takes_the_flag_first_when_every_place_has_one() {
    // Arrange
    let mut world = world();
    let flag = world.sdk("flag");
    let project = world.path("project");
    write_local_properties(&project, &properties_line(&world.sdk("props")));
    let (env_sdk, home, root) = (world.sdk("env"), world.sdk("home"), world.sdk("root"));
    world.set("DROIDLESS_ANDROID_SDK", &env_sdk);
    world.set("ANDROID_HOME", &home);
    world.set("ANDROID_SDK_ROOT", &root);
    world.config.sdk_path = Some(world.sdk("config"));
    fake_sdk(&world.dirs.data.join("sdk"), &["platforms"]).unwrap();

    // Act
    let found = world.find(Some(&flag), Some(&project)).unwrap().unwrap();

    // Assert
    assert_eq!(found.path, flag);
    assert_eq!(found.source, SdkSource::Flag);
}

#[test]
fn find_sdk_follows_the_spec_order_when_each_place_before_it_is_unset() {
    // Arrange
    let mut world = world();
    let project = world.path("project");
    write_local_properties(&project, &properties_line(&world.sdk("props")));
    let (home, root) = (world.sdk("home"), world.sdk("root"));
    world.set("ANDROID_SDK_ROOT", &root);

    // Act
    let root_first = world.find(None, Some(&project)).unwrap().unwrap();
    world.set("ANDROID_HOME", &home);
    let home_first = world.find(None, Some(&project)).unwrap().unwrap();

    // Assert
    assert_eq!(root_first.source, SdkSource::AndroidSdkRoot);
    assert_eq!(home_first.source, SdkSource::AndroidHome);
}

#[test]
fn find_sdk_takes_the_user_config_when_android_home_is_also_set() {
    // Arrange
    let mut world = world();
    let home = world.sdk("home");
    world.set("ANDROID_HOME", &home);
    world.config.sdk_path = Some(world.sdk("config"));

    // Act
    let found = world.find(None, None).unwrap().unwrap();

    // Assert
    assert_eq!(found.source, SdkSource::UserConfig);
}

#[test]
fn find_sdk_takes_android_home_when_nothing_before_it_is_set() {
    // Arrange
    let mut world = world();
    let home = world.sdk("home");
    world.set("ANDROID_HOME", &home);

    // Act
    let found = world.find(None, None).unwrap().unwrap();

    // Assert
    assert_eq!(found.path, home);
    assert_eq!(found.source, SdkSource::AndroidHome);
}

#[test]
fn find_sdk_is_an_error_naming_the_source_when_android_home_is_not_an_sdk() {
    // Arrange
    let mut world = world();
    let empty = world.path("empty");
    std::fs::create_dir_all(&empty).unwrap();
    world.set("ANDROID_HOME", &empty);

    // Act
    let error = world.find(None, None).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Sdk);
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        format!(
            "{} (from ANDROID_HOME) is not an Android SDK",
            empty.display()
        )
    );
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "fix ANDROID_HOME, or run droidless setup --download --sdk {}",
                empty.display()
            )
            .as_str()
        )
    );
}

#[test]
fn find_sdk_is_an_error_when_a_windows_path_is_set_on_a_unix_host() {
    // Arrange
    let mut world = world();
    world.config.sdk_path = Some(PathBuf::from("C:\\Android\\Sdk"));

    // Act
    let error = world.find(None, None).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(
        error
            .cause()
            .contains("(from sdk.path in the user config) is not an Android SDK")
    );
}

#[test]
fn find_sdk_skips_android_studios_place_when_it_is_absent() {
    // Arrange
    let world = world();

    // Act
    let found = world.find(None, None).unwrap();

    // Assert
    assert_eq!(found, None);
}

#[test]
fn find_sdk_takes_the_data_directory_when_android_studios_place_also_exists() {
    // Arrange
    let world = world();
    fake_sdk(&world.dirs.data.join("sdk"), &["build-tools;35.0.0"]).unwrap();
    fake_sdk(
        &world.path("home").join("Android").join("Sdk"),
        &["platforms"],
    )
    .unwrap();

    // Act
    let found = world.find(None, None).unwrap().unwrap();

    // Assert
    assert_eq!(found.source, SdkSource::DroidlessData);
    assert_eq!(found.path, world.dirs.data.join("sdk"));
}

#[test]
fn find_sdk_takes_android_studios_place_when_it_is_the_only_one() {
    // Arrange
    let world = world();
    let studio = world.path("home").join("Android").join("Sdk");
    fake_sdk(&studio, &["cmdline-tools;latest"]).unwrap();

    // Act
    let found = world.find(None, None).unwrap().unwrap();

    // Assert
    assert_eq!(found.source, SdkSource::AndroidStudio);
    assert_eq!(found.path, studio);
}

#[test]
fn find_sdk_reads_local_properties_when_only_it_names_one() {
    // Arrange
    let world = world();
    let sdk = world.sdk("props");
    let project = world.path("project");
    write_local_properties(&project, &properties_line(&sdk));

    // Act
    let found = world.find(None, Some(&project)).unwrap().unwrap();

    // Assert
    assert_eq!(found.path, sdk);
    assert_eq!(found.source, SdkSource::LocalProperties);
}

#[test]
fn find_sdk_is_none_when_the_variable_is_empty() {
    // Arrange
    let mut world = world();
    world.set("ANDROID_HOME", Path::new(""));

    // Act
    let found = world.find(None, None).unwrap();

    // Assert
    assert_eq!(found, None);
}

#[test]
fn require_sdk_is_exit_11_when_no_place_has_one() {
    // Arrange
    let world = world();
    let env = Env::for_os(Os::Linux, world.pairs.clone());
    let places = Places {
        env: &env,
        dirs: &world.dirs,
        config: &world.config,
        platform: LINUX,
        project: None,
        scrub: &[],
    };

    // Act
    let error = require_sdk(&places, None).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(error.cause(), "no Android SDK found");
    assert_eq!(
        error.fix(),
        Some("run droidless setup --download, or droidless setup --sdk <path>")
    );
}

#[test]
fn local_properties_sdk_unescapes_a_windows_path_when_the_file_has_escapes() {
    // Arrange
    let world = world();
    let project = world.path("project");
    write_local_properties(
        &project,
        "# Generated\n!other=1\nndk.dir = x\nsdk.dir=C\\:\\\\Users\\\\me\\\\Sdk\n",
    );

    // Act
    let named = local_properties_sdk(&project).unwrap();

    // Assert
    assert_eq!(named, Some(PathBuf::from("C:\\Users\\me\\Sdk")));
}

#[test]
fn local_properties_sdk_is_none_when_there_is_no_file_or_no_key() {
    // Arrange
    let world = world();
    let bare = world.path("bare");
    write_local_properties(&bare, "ndk.dir=/ndk\n");

    // Act
    let missing = local_properties_sdk(&world.path("nowhere")).unwrap();
    let keyless = local_properties_sdk(&bare).unwrap();

    // Assert
    assert_eq!((missing, keyless), (None, None));
}

#[test]
fn check_local_properties_is_exit_11_when_it_names_another_sdk() {
    // Arrange
    let world = world();
    let named = world.sdk("named");
    let chosen = Sdk {
        path: world.sdk("chosen"),
        source: SdkSource::AndroidHome,
    };
    let project = world.path("project");
    write_local_properties(&project, &properties_line(&named));

    // Act
    let error = check_local_properties(&project, &chosen).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Sdk);
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        format!(
            "local.properties names the SDK {}, droidless chose {} (from ANDROID_HOME)",
            named.display(),
            chosen.path.display()
        )
    );
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "remove sdk.dir from local.properties, or pass --sdk {}",
                named.display()
            )
            .as_str()
        )
    );
}

#[test]
fn check_local_properties_passes_when_it_is_absent_or_names_no_sdk() {
    // Arrange
    let world = world();
    let chosen = Sdk {
        path: world.sdk("chosen"),
        source: SdkSource::Flag,
    };
    let project = world.path("project");
    write_local_properties(&project, "org.gradle.jvmargs=-Xmx2g\n");

    // Act
    let without_file = check_local_properties(&world.path("nowhere"), &chosen);
    let without_key = check_local_properties(&project, &chosen);

    // Assert
    assert!(without_file.is_ok() && without_key.is_ok());
}

#[cfg(unix)]
#[test]
fn check_local_properties_passes_when_it_names_the_same_sdk_through_a_symlink() {
    // Arrange
    let world = world();
    let real = world.sdk("real");
    let link = world.path("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let chosen = Sdk {
        path: real,
        source: SdkSource::Flag,
    };
    let project = world.path("project");
    write_local_properties(&project, &properties_line(&link));

    // Act
    let result = check_local_properties(&project, &chosen);

    // Assert
    assert!(result.is_ok());
}
