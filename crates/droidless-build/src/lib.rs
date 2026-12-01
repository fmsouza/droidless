//! The build: the staged directory under `<project>/.droidless/build` (D15), the Gradle init
//! script that sets the version and switches Gradle's signing off (D12), the Gradle command
//! (D14), and the checks on the bundle Gradle wrote (D13).

mod gradle;
mod init_script;
mod stages;

pub use gradle::{
    GradleBuild, bundle_task, find_output, gradle_command, gradle_failed, verify_built,
};
pub use init_script::init_script;
pub use stages::{BuildDir, FileRecord, Partial, StageName, StageRecord};
