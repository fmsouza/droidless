use assert_cmd::Command;

#[test]
fn version_is_printed_on_stdout_when_asked() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.arg("--version").output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "droidless 0.0.0\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn exit_is_64_and_stdout_is_empty_when_an_option_is_unknown_under_json() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .args(["--json", "--no-such-option"])
        .output()
        .unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[usage] "));
    assert!(stderr.trim_end().ends_with("— run droidless --help"));
}

#[test]
fn exit_is_64_when_no_command_is_given() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}

#[test]
fn exit_is_64_and_stdout_is_empty_when_json_is_given_without_a_command() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.arg("--json").output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[usage] "));
    assert!(stderr.trim_end().ends_with("— run droidless --help"));
}

#[test]
fn exit_is_10_when_the_no_input_variable_is_not_a_boolean() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .env("DROIDLESS_NO_INPUT", "maybe")
        .args(["--json", "lock"])
        .output()
        .unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(10));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[config] "));
    assert!(stderr.contains("DROIDLESS_NO_INPUT"));
    assert!(stderr.contains("maybe"));
}

#[test]
fn help_names_the_secrets_commands_when_asked() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.args(["secrets", "--help"]).output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("migrate")
    );
}

#[test]
fn agent_runs_without_a_home_when_it_is_started_with_an_empty_environment() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .env_clear()
        .args([
            "__agent",
            "--endpoint",
            "/nonexistent/droidless/agent.sock",
            "--maximum",
            "60",
        ])
        .output()
        .unwrap();
    // Assert
    // It needs no directories: it fails on its own socket, not on a missing HOME.
    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("HOME"), "{stderr}");
}

#[cfg(feature = "test-endpoint")]
mod api {
    use assert_cmd::Command;
    use droidless_testkit::LoopbackServer;

    #[test]
    fn api_get_answers_with_the_document_when_run_as_ci_runs_it() {
        // Arrange
        let server = LoopbackServer::start().unwrap();
        server.then(
            200,
            &[("content-type", "application/json")],
            br#"{"access_token":"t0k","expires_in":3600}"#,
        );
        server.then(
            200,
            &[("content-type", "application/json")],
            br#"{"id":"1","expiryTimeSeconds":"9"}"#,
        );
        let home = tempfile::tempdir().unwrap();
        let key = home.path().join("key.json");
        std::fs::write(
            &key,
            droidless_testkit::service_account_json("sa@p1.iam.gserviceaccount.com"),
        )
        .unwrap();
        let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
        droidless
            .env_clear()
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("DROIDLESS_SERVICE_ACCOUNT_FILE", &key)
            .env("DROIDLESS_NO_SECRET_STORE", "1")
            .env("DROIDLESS_TEST_ENDPOINT", server.endpoint())
            .args([
                "--verbose",
                "api",
                "GET",
                "/androidpublisher/v3/applications/com.example/edits/1",
            ]);
        if let Some(root) = droidless_core::Env::from_process().get("SystemRoot") {
            droidless.env("SystemRoot", root);
        }
        // Act
        let output = droidless.output().unwrap();
        // Assert
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "{\n  \"expiryTimeSeconds\": \"9\",\n  \"id\": \"1\"\n}\n"
        );
        let received = server.received();
        assert_eq!(received[0].target, "/oauth2.googleapis.com/token");
        assert_eq!(
            received[1].target,
            "/androidpublisher.googleapis.com/androidpublisher/v3/applications/com.example/edits/1"
        );
        assert!(
            received[1]
                .headers
                .contains(&("authorization".to_string(), "Bearer t0k".to_string()))
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("> GET ") && !stderr.contains("t0k") && !stderr.contains("PRIVATE KEY")
        );
    }

    #[test]
    fn api_upload_resumes_through_the_real_transport_when_google_answers_308() {
        // Arrange
        const BUNDLES: &str =
            "/upload/androidpublisher/v3/applications/com.example/edits/1/bundles";
        let home = tempfile::tempdir().unwrap();
        let bundle = home.path().join("app.aab");
        let content: Vec<u8> = (0..614_400_u32).map(|n| (n % 251) as u8).collect();
        std::fs::write(&bundle, &content).unwrap();
        let sha256 = droidless_play::file_sha256(&bundle).unwrap();
        let server = LoopbackServer::start().unwrap();
        server.then(
            200,
            &[("content-type", "application/json")],
            br#"{"access_token":"t0k","expires_in":3600}"#,
        );
        let session = format!(
            "https://androidpublisher.googleapis.com{BUNDLES}?uploadType=resumable&upload_id=U1"
        );
        server.then(200, &[("location", session.as_str())], b"");
        server.then(308, &[("range", "bytes=0-299999")], b"");
        server.then(
            200,
            &[("content-type", "application/json")],
            format!(r#"{{"versionCode":7,"sha256":"{sha256}"}}"#).as_bytes(),
        );
        let key = home.path().join("key.json");
        std::fs::write(
            &key,
            droidless_testkit::service_account_json("sa@p1.iam.gserviceaccount.com"),
        )
        .unwrap();
        let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
        droidless
            .env_clear()
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("DROIDLESS_SERVICE_ACCOUNT_FILE", &key)
            .env("DROIDLESS_NO_SECRET_STORE", "1")
            .env("DROIDLESS_TEST_ENDPOINT", server.endpoint())
            .args([
                "--verbose",
                "api",
                "POST",
                BUNDLES,
                "--resumable",
                "--upload",
            ])
            .arg(&bundle);
        if let Some(root) = droidless_core::Env::from_process().get("SystemRoot") {
            droidless.env("SystemRoot", root);
        }
        // Act
        let output = droidless.output().unwrap();
        // Assert
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        let received = server.received();
        assert_eq!(received.len(), 4, "{received:?}");
        assert_eq!(received[1].method, "POST");
        assert_eq!(received[2].method, "PUT");
        assert_eq!(received[3].method, "PUT");
        assert_eq!(
            received[3].header("content-range"),
            Some("bytes 300000-614399/614400")
        );
        assert_eq!(received[3].body, content[300_000..]);
        assert!(stderr.contains("> PUT "), "{stderr}");
        assert!(!stderr.contains("U1"), "{stderr}");
    }

    #[test]
    fn reports_download_writes_the_last_segment_in_the_working_directory_when_out_is_absent() {
        // Arrange
        let home = tempfile::tempdir().unwrap();
        let work = home.path().join("work");
        std::fs::create_dir(&work).unwrap();
        let server = LoopbackServer::start().unwrap();
        server.then(
            200,
            &[("content-type", "application/json")],
            br#"{"access_token":"t0k","expires_in":3600}"#,
        );
        server.then(200, &[("content-type", "application/zip")], b"PK report");
        let key = home.path().join("key.json");
        std::fs::write(
            &key,
            droidless_testkit::service_account_json("sa@p1.iam.gserviceaccount.com"),
        )
        .unwrap();
        let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
        droidless
            .env_clear()
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("DROIDLESS_SERVICE_ACCOUNT_FILE", &key)
            .env("DROIDLESS_NO_SECRET_STORE", "1")
            .env("DROIDLESS_TEST_ENDPOINT", server.endpoint())
            .current_dir(&work)
            .args([
                "reports",
                "download",
                "sales/salesreport_202611.zip",
                "--bucket",
                "gs://pubsite_prod_rev_1",
                "--json",
            ]);
        if let Some(root) = droidless_core::Env::from_process().get("SystemRoot") {
            droidless.env("SystemRoot", root);
        }
        // Act
        let output = droidless.output().unwrap();
        // Assert
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert_eq!(
            std::fs::read(work.join("salesreport_202611.zip")).unwrap(),
            b"PK report"
        );
        let entries: Vec<_> = std::fs::read_dir(&work)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1, "{entries:?}");
        let received = server.received();
        assert_eq!(
            received[1].target,
            "/storage.googleapis.com/storage/v1/b/pubsite_prod_rev_1/o/sales%2Fsalesreport_202611.zip?alt=media"
        );
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(document["path"], "salesreport_202611.zip");
        assert_eq!(document["bytes"], 9);
    }
}

#[cfg(unix)]
mod session {
    use std::path::Path;
    use std::process::Output;
    use std::sync::Arc;
    use std::time::Duration;

    use assert_cmd::Command;
    use droidless_core::{Interaction, OsRandom, SystemClock};
    use droidless_testkit::ScriptedPassphrase;
    use droidless_vault::{KdfParams, VaultDeps, VaultLocation, VaultStore};
    use tempfile::TempDir;

    /// Whether a run was a stall before the binary ran (M8 ledger L21: an exec stall before dyld,
    /// in the OS): killed by a signal (the 60 s bound's), with nothing on either stream, and
    /// without the marker the script writes. A binary that started prints something, or exits.
    fn stalled(signal: Option<i32>, stdout: &[u8], stderr: &[u8], marker_exists: bool) -> bool {
        signal.is_some() && stdout.is_empty() && stderr.is_empty() && !marker_exists
    }

    /// The output of the command `build` makes, run up to `attempts` times, each bounded at
    /// 60 s. An attempt that [`stalled`] is retried; any other is returned at once, so a real
    /// hang or crash that printed anything shows as itself.
    ///
    /// # Panics
    ///
    /// When every attempt stalled.
    #[allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "test support: a plain failure, as an assert is"
    )]
    fn output_retrying_stalls(build: impl Fn() -> Command, marker: &Path, attempts: u32) -> Output {
        for _ in 0..attempts {
            let output = build().timeout(Duration::from_secs(60)).output().unwrap();
            let signal = std::os::unix::process::ExitStatusExt::signal(&output.status);
            if !stalled(signal, &output.stdout, &output.stderr, marker.exists()) {
                return output;
            }
        }
        panic!(
            "the binary stalled before running {attempts} times: killed by the bound with empty \
             output (M8 ledger L21: an exec stall before dyld)"
        );
    }

    #[test]
    fn stalled_is_true_when_killed_with_empty_output_and_no_marker() {
        // Arrange
        let signal = Some(9);
        // Act
        let stalled = stalled(signal, b"", b"", false);
        // Assert
        assert!(stalled);
    }

    #[test]
    fn stalled_is_false_when_killed_after_printing_to_stderr() {
        // Arrange
        let signal = Some(9);
        // Act
        let stalled = stalled(signal, b"", b"[input] asked for a passphrase", false);
        // Assert
        assert!(!stalled);
    }

    #[test]
    fn stalled_is_false_when_killed_after_printing_to_stdout() {
        // Arrange
        let signal = Some(6);
        // Act
        let stalled = stalled(signal, b"output", b"", false);
        // Assert
        assert!(!stalled);
    }

    #[test]
    fn stalled_is_false_when_killed_after_the_script_ran() {
        // Arrange
        let signal = Some(9);
        // Act
        let stalled = stalled(signal, b"", b"", true);
        // Assert
        assert!(!stalled);
    }

    #[test]
    fn stalled_is_false_when_the_binary_exited() {
        // Arrange
        let signal = None;
        // Act
        let stalled = stalled(signal, b"", b"", false);
        // Assert
        assert!(!stalled);
    }

    #[test]
    fn session_refuses_before_the_script_runs_when_there_is_no_terminal() {
        // Arrange
        let home = TempDir::new().unwrap();
        let at = |name: &str| home.path().join(name);
        let env = droidless_core::Env::from_pairs([
            ("HOME", at("home").display().to_string()),
            ("XDG_CONFIG_HOME", at("config").display().to_string()),
            ("XDG_DATA_HOME", at("data").display().to_string()),
            ("XDG_STATE_HOME", at("state").display().to_string()),
        ]);
        let dirs = droidless_core::Dirs::from_env(&env).unwrap();
        droidless_core::fs::create_private_dir(&dirs.config).unwrap();
        std::fs::write(
            dirs.config.join("config.yml"),
            "secrets:\n  backend: vault\n",
        )
        .unwrap();
        let vault = VaultStore::new(
            VaultLocation::from_dirs(&dirs),
            VaultDeps {
                asker: Arc::new(ScriptedPassphrase::new(["correct horse", "correct horse"])),
                interaction: Interaction {
                    yes: false,
                    no_input: false,
                    terminal: true,
                },
                cache: None,
                clock: Arc::new(SystemClock),
                random: Arc::new(OsRandom),
                kdf: KdfParams {
                    log_n: 10,
                    r: 8,
                    p: 1,
                },
                user_id: droidless_sys::user_id(),
            },
        );
        vault.init().unwrap();
        let marker = home.path().join("ran");
        let droidless = || {
            let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
            droidless
                .env_clear()
                .envs(env.pairs())
                .env("PATH", "/usr/bin:/bin")
                .args(["session", "--", "sh", "-c", "touch ran"])
                .current_dir(home.path());
            droidless
        };
        // Act
        let output = output_retrying_stalls(droidless, &marker, 3);
        // Assert
        assert_eq!(output.status.code(), Some(23));
        assert!(!marker.exists());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with("[input] "), "{stderr}");
    }
}

#[test]
fn store_validate_exits_20_naming_the_title_when_run_as_a_binary() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let listing = project.path().join("play/listings/en-US");
    std::fs::create_dir_all(&listing).unwrap();
    std::fs::write(listing.join("title.txt"), "x".repeat(31)).unwrap();
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .args(["store", "validate", "--project"])
        .arg(project.path())
        .output()
        .unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(20));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("play/listings/en-US/title.txt  title is 31 characters"),
        "{stdout}"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("[listing] play/ has 1 problem(s)"),
        "{stderr}"
    );
}
