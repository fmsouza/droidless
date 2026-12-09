//! The build: the staged directory under `<project>/.droidless/build` (D15), the Gradle init
//! script that sets the version and switches Gradle's signing off (D12), the Gradle command
//! (D14), the same build in a container (M7b D9), the sign container (M7b D11), the checks on
//! the bundle Gradle wrote (D13), the tools a prepare or a build runs (M8 D5), an overlay's work
//! copy (M8 D3), a React Native project's JavaScript side (M8 D8, D9), a Tauri project's CLI,
//! steps and Gradle home (M8 D10), and a Cargo project's package and Gradle shell (M8 D11).

mod cargo;
mod container;
mod gradle;
mod init_script;
mod layout;
mod node;
mod stages;
mod steps;
mod tauri;
mod tools;
mod workcopy;

pub use cargo::{
    Abi, CargoApp, DEFAULT_ABIS, DEFAULT_MIN_SDK, Shell, cargo_app, check_shell_keys,
    metadata_step, ndk_step, write_shell,
};
pub use container::{
    GRADLE_VOLUME, SIGN_INPUT, SIGN_SCRIPT, ToolContainer, build_container_failed, gradle_step,
    in_container, require_local_daemon, require_sendable, rustup_targets_step,
    sign_container_command, sign_container_name, sign_in_container, tool_container_command,
    tool_container_failed,
};
pub use gradle::{
    DebugFiles, GradleBuild, MAPPING_FILE, NATIVE_SYMBOLS_FILE, bundle_task, clear_bundles,
    clear_debug_files, find_debug_files, find_output, gradle_command, gradle_failed, verify_built,
};
pub use init_script::init_script;
pub use layout::{Layout, SHELL_DIR, kit, layout};
pub use node::{
    JsManager, JsProject, checkout_root, install_step, js_project, needs_prebuild, prebuild_step,
    react_native_steps, should_install,
};
pub use stages::{BuildDir, FileRecord, Partial, StageName, StageRecord};
pub use steps::{
    HostTools, Step, Tool, host_command, prepare_run_steps, run_steps, shown, step_failed,
};
pub use tauri::{
    GRADLE_INIT_APPLIER, GRADLE_INIT_VARIABLE, SRC_TAURI, TAURI_TARGETS, require_src_tauri,
    tauri_build_step, tauri_cli, tauri_steps, write_gradle_home,
};
pub use tools::{Probe, ToolStatus, cargo_tool_report, require_tools, tool_report, unprepared_cwd};
pub use workcopy::{
    Synced, WorkCopyLock, lock_work_copy, remove_tree_below, skipped_line, sync, work_copy_path,
};
