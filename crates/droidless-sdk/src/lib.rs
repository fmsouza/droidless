//! Finding the Android SDK and the JDK a build uses, and the checks that go with them.

mod build_host;
mod docker;
mod install;
mod jdk;
mod needs;
mod places;
mod sdk;

pub use build_host::require_native_build_host;
pub use docker::{DOCKERFILE, Docker, OwnImage};
pub use install::{
    CMDLINE_TOOLS_BASE, Licences, ToolsDownload, fetch, install_tools, run_sdkmanager, sdkmanager,
    tools_download,
};
pub use jdk::{Jdk, JdkSource, require_jdk};
pub use needs::{Installed, Needs, installed, missing, project_needs};
pub use places::Places;
pub use sdk::{
    Sdk, SdkSource, check_local_properties, find_sdk, local_properties_sdk, require_sdk,
};
