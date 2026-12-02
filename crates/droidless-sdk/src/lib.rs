//! Finding the Android SDK and the JDK a build uses, and the checks that go with them.

mod build_host;
mod docker;
mod install;
mod jdk;
mod needs;
mod pack;
mod places;
mod sdk;

pub use build_host::require_native_build_host;
pub use docker::{
    CARGO_VOLUME, DOCKER_VARIABLES, DOCKERFILE, Docker, ImageChoice, Kit, NODE_DOCKERFILE,
    NPM_VOLUME, OwnImage, RUST_ANDROID_TARGETS, RUST_DOCKERFILE, cannot_run_amd64, image_recipe,
    node_modules_volume, rustup_volume,
};
pub use install::{
    CMDLINE_TOOLS_BASE, Licences, ToolsDownload, fetch, install_tools, run_sdkmanager, sdkmanager,
    tools_download,
};
pub use jdk::{Jdk, JdkSource, require_jdk};
pub use needs::{Installed, Needs, Requires, installed, missing, project_needs};
pub use pack::{
    PACK_DROIDLESS, PACK_PATH, PACK_TOOLS, PACK_VOLUME, PackManifest, PackSource, PackState, Pull,
    check_linux_sdk, copy_into_pack, fill_pack, is_linux_sdk, pack_exists, pack_packages,
    pack_state, read_pack, require_pack, require_pack_volume, unpack_tools, write_pack_manifest,
};
pub use places::Places;
pub use sdk::{
    Sdk, SdkSource, check_local_properties, find_sdk, local_properties_sdk, require_sdk,
};
