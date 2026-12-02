use std::path::{Path, PathBuf};

use droidless_core::{Env, EnvPolicy, Stage, Streams, child_env};
use droidless_sdk::{Jdk, JdkSource, Sdk, SdkSource};

use super::*;

fn sdk() -> Sdk {
    Sdk {
        path: "/sdk".into(),
        source: SdkSource::Flag,
    }
}

fn jdk() -> Jdk {
    Jdk {
        home: "/jdk".into(),
        major: 17,
        version: "17.0.9".to_owned(),
        source: JdkSource::Flag,
    }
}

fn tool(dir: &str) -> Tool {
    Tool {
        program: "npm".to_owned(),
        args: vec!["ci".to_owned(), "--no-audit".to_owned()],
        dir: PathBuf::from(dir),
        env: Vec::new(),
        capture: false,
    }
}

fn value<'a>(env: &'a [(String, String)], name: &str) -> Option<&'a str> {
    env.iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn host_command_strips_the_upload_key_names_when_droidless_yml_names_a_custom_key() {
    // Arrange
    let (sdk, jdk) = (sdk(), jdk());
    let host = HostTools {
        sdk: Some(&sdk),
        jdk: Some(&jdk),
        ndk: None,
        env: &[],
        scrub: vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()],
    };
    let root = Path::new("/work");
    // Act
    let command = host_command(root, &tool("app"), &host);
    // Assert
    let parent = Env::from_pairs([
        ("MY_KEY", "keystore"),
        ("MY_KEY_PASSWORD", "hunter2"),
        ("MY_KEY_FILE", "/k"),
        ("DROIDLESS_UPLOAD_KEYSTORE", "x"),
        ("PATH", "/bin"),
    ]);
    let env = child_env(&parent, &command);
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    for secret in ["MY_KEY", "MY_KEY_PASSWORD", "MY_KEY_FILE"] {
        assert!(!names.contains(&secret), "{secret} in {names:?}");
    }
    let droidless: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| name.starts_with("DROIDLESS_"))
        .collect();
    assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
    assert!(!command.args.iter().any(|arg| arg.contains("hunter2")));
    assert_eq!(command.program, "npm");
    assert_eq!(command.args, ["ci", "--no-audit"]);
    assert_eq!(command.cwd, Some(root.join("app")));
    assert_eq!(command.env_policy, EnvPolicy::Tool);
    assert_eq!(command.streams, Streams::Stderr);
    assert_eq!(value(&env, "ANDROID_HOME"), Some("/sdk"));
    assert_eq!(value(&env, "ANDROID_SDK_ROOT"), Some("/sdk"));
    assert_eq!(value(&env, "JAVA_HOME"), Some("/jdk"));
    assert_eq!(value(&env, "PATH"), Some("/bin"));
}

#[test]
fn host_command_passes_env_values_when_droidless_yml_has_env() {
    // Arrange
    let env = [("APP_FLAVOUR".to_owned(), "beta".to_owned())];
    let host = HostTools {
        sdk: None,
        jdk: None,
        ndk: None,
        env: &env,
        scrub: Vec::new(),
    };
    let mut captured = tool(".");
    captured.capture = true;
    captured.env = vec![("CI".to_owned(), "1".to_owned())];
    // Act
    let command = host_command(Path::new("/work"), &captured, &host);
    // Assert
    let child = child_env(&Env::from_pairs([("PATH", "/bin")]), &command);
    assert_eq!(value(&child, "APP_FLAVOUR"), Some("beta"));
    assert_eq!(value(&child, "CI"), Some("1"));
    assert_eq!(value(&child, "ANDROID_HOME"), None);
    assert_eq!(value(&child, "JAVA_HOME"), None);
    assert_eq!(command.cwd, Some(PathBuf::from("/work")));
    assert_eq!(command.streams, Streams::Captured);
}

#[test]
fn host_command_sets_both_ndk_variables_when_an_ndk_is_given() {
    // Arrange
    let sdk = sdk();
    let ndk = Path::new("/sdk").join("ndk").join("28.2.13676358");
    let host = HostTools {
        sdk: Some(&sdk),
        jdk: None,
        ndk: Some(ndk.clone()),
        env: &[],
        scrub: Vec::new(),
    };
    // Act
    let command = host_command(Path::new("/work"), &tool("."), &host);
    // Assert
    let child = child_env(&Env::from_pairs([("PATH", "/bin")]), &command);
    let shown = ndk.to_string_lossy();
    assert_eq!(value(&child, "ANDROID_NDK_HOME"), Some(shown.as_ref()));
    assert_eq!(value(&child, "NDK_HOME"), Some(shown.as_ref()));
}

#[test]
fn step_failed_is_exit_19_naming_run_from_prepare_when_the_stage_is_prepare() {
    // Arrange / Act
    let error = step_failed(StageName::Prepare, "prepare.run: npm run gen", 3);
    // Assert
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] prepare.run: npm run gen failed with exit 3 — read its output above, fix it, \
         then run droidless run --from prepare"
    );
}

#[test]
fn step_failed_is_exit_12_naming_run_from_build_when_the_stage_is_build() {
    // Arrange / Act
    let error = step_failed(StageName::Build, "tauri android build", 1);
    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(
        error.to_string(),
        "[build] tauri android build failed with exit 1 — read its output above, fix it, then \
         run droidless run --from build"
    );
}

#[test]
fn step_failed_keeps_one_dash_when_the_command_holds_one() {
    // Arrange / Act
    let error = step_failed(StageName::Prepare, "prepare.run: echo a — b\nc", 2);
    // Assert
    assert_eq!(error.to_string().matches(" — ").count(), 1);
    assert!(
        error
            .to_string()
            .starts_with("[prepare] prepare.run: echo a; b c failed"),
        "{error}"
    );
}

#[test]
fn run_steps_stops_at_the_first_failure_when_a_step_fails() {
    // Arrange
    let steps = prepare_run_steps(&["true".to_owned(), "exit 4".to_owned(), "never".to_owned()]);
    let mut ran = Vec::new();
    // Act
    let error = run_steps(&steps, StageName::Prepare, &mut |step| {
        ran.push(step.what.clone());
        let status = if step.what.ends_with("exit 4") { 4 } else { 0 };
        Ok(droidless_core::Output {
            status,
            stdout: Vec::new().into(),
            stderr: Vec::new().into(),
        })
    })
    .unwrap_err();
    // Assert
    assert_eq!(ran, ["prepare.run: true", "prepare.run: exit 4"]);
    assert_eq!(
        error.cause(),
        "prepare.run: exit 4 failed with exit 4",
        "{error}"
    );
}

#[test]
fn prepare_run_steps_runs_each_command_with_sh_when_given_commands() {
    // Arrange / Act
    let steps = prepare_run_steps(&["npm run gen".to_owned()]);
    // Assert
    assert_eq!(
        steps,
        [Step {
            what: "prepare.run: npm run gen".to_owned(),
            tool: Tool {
                program: "sh".to_owned(),
                args: vec!["-c".to_owned(), "npm run gen".to_owned()],
                dir: PathBuf::from("."),
                env: Vec::new(),
                capture: false,
            },
        }]
    );
    assert_eq!(shown(&steps[0].tool), "sh -c npm run gen");
}
