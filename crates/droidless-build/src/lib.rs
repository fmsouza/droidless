//! The build: the staged directory under `<project>/.droidless/build` (D15), the Gradle init
//! script that sets the version and switches Gradle's signing off (D12), the Gradle command
//! (D14), the same build in a container (M7b D9), the sign container (M7b D11), and the checks on
//! the bundle Gradle wrote (D13).

mod container;
mod gradle;
mod init_script;
mod stages;

pub use container::{
    BuildContainer, GRADLE_VOLUME, SIGN_INPUT, SIGN_SCRIPT, build_container_command,
    build_container_failed, require_local_daemon, require_sendable, sign_container_command,
    sign_container_name, sign_in_container,
};
pub use gradle::{
    GradleBuild, bundle_task, find_output, gradle_command, gradle_failed, verify_built,
};
pub use init_script::init_script;
pub use stages::{BuildDir, FileRecord, Partial, StageName, StageRecord};
