#[cfg(unix)]
use droidless_core::Stage;
use droidless_testkit::SequenceRandom;

use super::*;

/// A runtime directory under `/tmp`: the macOS `TMPDIR` is long enough to crowd a socket path.
#[cfg(unix)]
fn runtime() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::Builder::new()
        .prefix("dl-")
        .tempdir_in("/tmp")
        .unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

#[cfg(unix)]
fn dirs_with_runtime(runtime: &Path) -> Dirs {
    Dirs {
        config: runtime.join("config"),
        data: runtime.join("data"),
        state: runtime.join("state"),
        cache: runtime.join("cache"),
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

#[cfg(unix)]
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

#[cfg(unix)]
#[test]
fn agent_dir_falls_back_in_order_when_there_is_no_runtime_directory() {
    // Arrange
    let runtime = Path::new("/run/user/501/x");
    // Act
    let chosen = [
        agent_dir(Some((runtime, true)), 501, true),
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

#[cfg(unix)]
#[test]
fn agent_dir_carries_the_user_id_when_the_runtime_directory_is_shared() {
    // Arrange
    let runtime = Path::new("/tmp");
    // Act
    let shared = agent_dir(Some((runtime, false)), 501, false);
    let private = agent_dir(Some((runtime, true)), 501, false);
    // Assert
    assert_eq!(shared, Path::new("/tmp/droidless-agent-501"));
    assert_eq!(private, Path::new("/tmp/droidless-agent"));
}

#[cfg(unix)]
#[test]
fn terminal_carries_the_user_id_when_others_can_enter_the_runtime_directory() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let runtime = runtime();
    std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let dirs = dirs_with_runtime(runtime.path());
    let user_id = droidless_sys::user_id();
    // Act
    let endpoint = Endpoint::terminal(&dirs, user_id).unwrap();
    // Assert
    let dir = runtime.path().join(format!("droidless-agent-{user_id}"));
    assert_eq!(endpoint.path, dir.join("agent.sock"));
}

#[cfg(windows)]
#[test]
fn lease_is_a_pipe_of_this_user_when_the_random_source_counts_from_zero() {
    // Arrange
    let dirs = Dirs {
        config: "config".into(),
        data: "data".into(),
        state: "state".into(),
        cache: "cache".into(),
        runtime: None,
    };
    let sid = droidless_sys::windows::pipe::user_sid().unwrap();
    // Act
    let endpoint =
        Endpoint::lease(&dirs, droidless_sys::user_id(), &SequenceRandom::new()).unwrap();
    // Assert
    assert_eq!(
        endpoint.path,
        Path::new(&format!(r"\\.\pipe\droidless-agent-{sid}-lease-00010203"))
    );
    assert!(endpoint.lease);
    assert!(endpoint.check(droidless_sys::user_id()).is_ok());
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

const SID: &str = "S-1-5-21-1004336348-1177238915-682003330-1001";

#[test]
fn pipe_names_carry_the_sid_and_the_lease_hex_when_given_both() {
    // Arrange
    let hex = "0a1b2c3d";
    // Act
    let names = [pipe_name(SID), lease_pipe_name(SID, hex)];
    // Assert
    assert_eq!(
        names,
        [
            format!(r"\\.\pipe\droidless-agent-{SID}"),
            format!(r"\\.\pipe\droidless-agent-{SID}-lease-0a1b2c3d"),
        ]
    );
}

#[test]
fn pipe_kind_tells_the_terminal_from_a_lease_when_the_pipe_is_this_users() {
    // Arrange
    let terminal = pipe_name(SID);
    let lease = lease_pipe_name(SID, "00010203");
    // Act
    let kinds = [pipe_kind(&terminal, SID), pipe_kind(&lease, SID)];
    // Assert
    assert_eq!(kinds, [Some(false), Some(true)]);
}

#[test]
fn pipe_kind_is_none_when_the_name_is_another_users_or_malformed() {
    // Arrange
    let other = "S-1-5-21-1004336348-1177238915-682003330-1002";
    let names = [
        pipe_name(other),
        lease_pipe_name(other, "00010203"),
        format!("{}1", pipe_name(SID)),
        lease_pipe_name(SID, "0001020"),
        lease_pipe_name(SID, "000102030"),
        lease_pipe_name(SID, "0A010203"),
        lease_pipe_name(SID, "0g010203"),
        format!(r"\\server\pipe\droidless-agent-{SID}"),
        format!(r"\\.\pipe\droidless-agent-{SID}-lease-"),
        String::new(),
    ];
    // Act
    let kinds: Vec<Option<bool>> = names.iter().map(|name| pipe_kind(name, SID)).collect();
    // Assert
    assert_eq!(kinds, vec![None; names.len()]);
}

#[test]
fn check_pipe_is_a_config_error_when_the_session_names_another_users_pipe() {
    // Arrange
    let other = "S-1-5-21-1004336348-1177238915-682003330-1002";
    let path = PathBuf::from(lease_pipe_name(other, "00010203"));
    // Act
    let err = check_pipe(&path, SID).unwrap_err();
    // Assert
    assert_eq!(err.stage(), droidless_core::Stage::Config);
    assert_eq!(
        err.to_string(),
        format!(
            "[config] {} is not a pipe of this user's unlock agent — unset DROIDLESS_SESSION, \
             or run droidless unlock again",
            path.display()
        )
    );
}

#[test]
fn check_pipe_is_ok_when_the_session_names_a_lease_of_this_user() {
    // Arrange
    let path = PathBuf::from(lease_pipe_name(SID, "00010203"));
    // Act
    let checked = check_pipe(&path, SID);
    // Assert
    assert!(checked.is_ok(), "{checked:?}");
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
