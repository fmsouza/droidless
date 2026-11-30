use std::path::Path;

#[cfg(unix)]
use droidless_core::Stage;
use droidless_testkit::SequenceRandom;

use super::*;

/// A runtime directory under `/tmp`: the macOS `TMPDIR` is long enough to crowd a socket path.
fn runtime() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("dl-")
        .tempdir_in("/tmp")
        .unwrap()
}

fn dirs_with_runtime(runtime: &Path) -> Dirs {
    Dirs {
        config: runtime.join("config"),
        data: runtime.join("data"),
        state: runtime.join("state"),
        runtime: Some(runtime.to_path_buf()),
    }
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
#[test]
fn terminal_is_agent_sock_in_a_0700_directory_when_the_runtime_directory_is_set() {
    // Arrange
    let runtime = runtime();
    let dirs = dirs_with_runtime(runtime.path());
    // Act
    let endpoint = Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap();
    // Assert
    let dir = runtime.path().join("droidless-agent");
    assert_eq!(endpoint.path, dir.join("agent.sock"));
    assert!(!endpoint.lease);
    assert_eq!(mode_of(&dir), 0o700);
}

#[test]
fn lease_is_named_by_eight_hex_digits_when_the_random_source_counts_from_zero() {
    // Arrange
    let runtime = runtime();
    let dirs = dirs_with_runtime(runtime.path());
    // Act
    let endpoint =
        Endpoint::lease(&dirs, droidless_sys::user_id(), &SequenceRandom::new()).unwrap();
    // Assert
    assert_eq!(
        endpoint.path,
        runtime
            .path()
            .join("droidless-agent")
            .join("lease-00010203.sock")
    );
    assert!(endpoint.lease);
}

#[test]
fn agent_dir_falls_back_in_order_when_there_is_no_runtime_directory() {
    // Arrange
    let runtime = Path::new("/run/user/501/x");
    // Act
    let chosen = [
        agent_dir(Some(runtime), 501, true),
        agent_dir(None, 501, true),
        agent_dir(None, 501, false),
    ];
    // Assert
    assert_eq!(
        chosen,
        [
            Path::new("/run/user/501/x/droidless-agent").to_path_buf(),
            Path::new("/run/user/501/droidless-agent").to_path_buf(),
            Path::new("/tmp/droidless-agent-501").to_path_buf(),
        ]
    );
}

#[test]
fn from_session_variable_is_a_lease_when_droidless_session_names_a_path() {
    // Arrange
    let set = Env::from_pairs([("DROIDLESS_SESSION", "/tmp/a/lease-00010203.sock")]);
    let empty = Env::from_pairs([("DROIDLESS_SESSION", "")]);
    // Act
    let endpoints = [
        Endpoint::from_session_variable(&set),
        Endpoint::from_session_variable(&empty),
        Endpoint::from_session_variable(&Env::default()),
    ];
    // Assert
    assert_eq!(
        endpoints,
        [
            Some(Endpoint {
                path: "/tmp/a/lease-00010203.sock".into(),
                lease: true,
            }),
            None,
            None,
        ]
    );
}

#[cfg(unix)]
#[test]
fn endpoint_is_a_config_error_when_the_directory_is_open_to_others() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let runtime = runtime();
    let dir = runtime.path().join("droidless-agent");
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dirs = dirs_with_runtime(runtime.path());
    // Act
    let err = Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap_err();
    // Assert
    assert_eq!(err.stage(), Stage::Config);
    assert!(
        err.to_string()
            .contains("droidless-agent can be read or written by others"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn endpoint_is_a_config_error_when_the_directory_is_a_symlink() {
    // Arrange
    let runtime = runtime();
    let elsewhere = runtime.path().join("elsewhere");
    droidless_core::fs::create_private_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, runtime.path().join("droidless-agent")).unwrap();
    let dirs = dirs_with_runtime(runtime.path());
    // Act
    let err = Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap_err();
    // Assert
    assert_eq!(err.stage(), Stage::Config);
    assert!(
        err.to_string().contains("droidless-agent is a symlink"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn endpoint_is_a_config_error_when_the_socket_path_is_too_long() {
    // Arrange
    let runtime = runtime();
    let long = runtime.path().join("a".repeat(100));
    let dirs = dirs_with_runtime(&long);
    let path = long.join("droidless-agent").join("agent.sock");
    // Act
    let err = Endpoint::terminal(&dirs, droidless_sys::user_id()).unwrap_err();
    // Assert
    assert_eq!(err.stage(), Stage::Config);
    assert_eq!(
        err.to_string(),
        format!(
            "[config] the agent's socket path is too long ({}) — set XDG_RUNTIME_DIR to a \
             shorter directory",
            path.display()
        )
    );
    assert!(!droidless_core::fs::exists(&long), "nothing is created");
}

#[cfg(unix)]
#[test]
fn socket_path_fits_when_it_leaves_room_for_the_terminating_nul() {
    // Arrange
    let fits = Path::new("/").join("a".repeat(SOCKET_PATH_LIMIT - 2));
    let over = Path::new("/").join("a".repeat(SOCKET_PATH_LIMIT - 1));
    // Act
    let answers = [check_length(&fits).is_ok(), check_length(&over).is_ok()];
    // Assert
    assert_eq!(answers, [true, false]);
}
