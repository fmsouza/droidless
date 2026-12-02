use super::*;

const GOOD: &str = "PLAY_TARGET_API=36\nPLAY_TARGET_API_WEAR=35\nPLAY_TARGET_API_AUTOMOTIVE=35\n\
PLAY_TARGET_API_TV=34\nPLAY_TARGET_API_XR=34\nPLAY_16KB_TARGET_API=35\nPLAY_16KB_FROM=2027-02-01\n";

#[test]
fn play_floors_parse_when_read_from_versions_env() {
    // Arrange
    let from = parse_date("2027-02-01").unwrap();
    // Act
    let floors = play_floors().unwrap();
    // Assert
    assert_eq!(
        floors,
        PlayFloors {
            phone: 36,
            wear: 35,
            automotive: 35,
            tv: 34,
            xr: 34,
            page_size_target: 35,
            page_size_from: from,
        }
    );
}

#[test]
fn sdk_pins_parse_when_read_from_versions_env() {
    // Arrange
    let want_linux = "4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583";
    // Act
    let pins = sdk_pins().unwrap();
    // Assert
    assert_eq!(pins.platform, 36);
    assert_eq!(pins.build_tools, "36.0.0");
    assert_eq!(pins.ndk, "30.0.16248370");
    assert_eq!(pins.cmake, "3.22.1");
    assert_eq!(pins.cmdline_tools_build, "15859902");
    assert_eq!(pins.cmdline_tools_mb, 182);
    assert_eq!(pins.cmdline_tools_sha256_linux, want_linux);
    assert_eq!(
        pins.cmdline_tools_sha256_mac_x86_64,
        "c5a6378ab5cf7e0d5701921405115befff13e9ff7417fb588389338f8bd050f3"
    );
    assert_eq!(
        pins.cmdline_tools_sha256_mac_arm64,
        "835b62a26162b229b441d1f6d4680383815a270809eb33522c0d480fa5002c4e"
    );
    assert_eq!(pins.jdk_min, 17);
}

#[test]
fn parse_sdk_names_the_line_when_a_hash_is_not_a_sha_256() {
    // Arrange
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../versions.env"))
        .unwrap()
        .replace(
            "SDK_CMDLINE_TOOLS_SHA256_LINUX=4e4c",
            "SDK_CMDLINE_TOOLS_SHA256_LINUX=4E4C",
        );
    // Act
    let error = parse_sdk(&text).unwrap_err();
    // Assert
    assert!(error.ends_with("SDK_CMDLINE_TOOLS_SHA256_LINUX is not a SHA-256 in lower-case hex"));
}

#[test]
fn parse_sdk_names_the_key_when_one_is_missing() {
    // Arrange
    let text = GOOD.to_owned();
    // Act
    let error = parse_sdk(&text).unwrap_err();
    // Assert
    assert_eq!(error, "SDK_PLATFORM is missing");
}

#[test]
fn parse_skips_comments_and_blank_lines_when_the_file_has_them() {
    // Arrange
    let text = format!("# a comment\n\n   \n{GOOD}# the end\n");
    // Act
    let floors = parse(&text).unwrap();
    // Assert
    assert_eq!(floors.phone, 36);
}

#[test]
fn parse_names_the_key_when_one_is_missing() {
    // Arrange
    let text = GOOD.replace("PLAY_TARGET_API_TV=34\n", "");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "PLAY_TARGET_API_TV is missing");
}

#[test]
fn parse_names_the_line_when_a_value_is_not_a_number() {
    // Arrange
    let text = GOOD.replace("PLAY_TARGET_API=36", "PLAY_TARGET_API=thirty");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 1: PLAY_TARGET_API is not a number");
}

#[test]
fn parse_names_the_line_when_the_date_is_not_on_the_calendar() {
    // Arrange
    let text = GOOD.replace("2027-02-01", "2027-02-30");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 7: PLAY_16KB_FROM is not a date as YYYY-MM-DD");
}

#[test]
fn parse_names_the_line_when_a_key_is_unknown_or_repeated() {
    // Arrange
    let unknown = format!("{GOOD}PLAY_NEW=1\n");
    let repeated = format!("{GOOD}PLAY_TARGET_API=37\n");
    // Act
    let unknown = parse(&unknown).unwrap_err();
    let repeated = parse(&repeated).unwrap_err();
    // Assert
    assert_eq!(unknown, "line 8: PLAY_NEW is not a key droidless reads");
    assert_eq!(repeated, "line 8: PLAY_TARGET_API is set twice");
}

#[test]
fn parse_names_the_line_when_it_is_not_a_key_and_a_value() {
    // Arrange
    let text = format!("{GOOD}just words\n");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 8: expected KEY=value");
}

const BASE_17: &str = "eclipse-temurin:17-jdk-noble@sha256:\
                       d7e6597b5e806602671f5b29a00360b248b09580e148583cc52506a892c9fd5d";
const BASE_21: &str = "eclipse-temurin:21-jdk-noble@sha256:\
                       73e4d7a361df7eef4997dda5ee4cde2d1d1fbbb78d2b83d38a8902886666b585";

#[test]
fn image_base_is_the_jdk_17_pin_when_no_jdk_is_named() {
    // Arrange
    let majors = [None, Some(17), Some(21)];
    // Act
    let bases: Vec<String> = majors
        .into_iter()
        .map(|major| image_base(major).unwrap())
        .collect();
    // Assert
    assert_eq!(bases, [BASE_17, BASE_17, BASE_21]);
}

#[test]
fn image_base_is_a_config_error_when_jdk_is_11() {
    // Arrange
    let major = Some(11);
    // Act
    let error = image_base(major).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] jdk: 11 has no droidless image — use 17 or 21, or name your own image:"
    );
}

#[test]
fn parse_images_names_the_line_when_a_base_is_not_pinned_by_digest() {
    // Arrange
    let text = format!("IMAGE_BASE_17=eclipse-temurin:17-jdk-noble\nIMAGE_BASE_21={BASE_21}\n");
    // Act
    let error = parse_images(&text).unwrap_err();
    // Assert
    assert_eq!(
        error,
        "line 1: IMAGE_BASE_17 is not an image pinned by @sha256:<digest>"
    );
}

#[test]
fn versions_error_is_a_run_error_with_one_dash_when_the_file_cannot_be_read() {
    // Arrange
    let reason = String::from("PLAY_TARGET_API is missing");
    // Act
    let error = unreadable(&reason);
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] versions.env cannot be read: PLAY_TARGET_API is missing — report this as a bug"
    );
}

#[test]
fn shell_pins_reads_the_three_keys_when_versions_env_has_them() {
    // Arrange
    let want = ShellPins {
        gradle: "9.6.0".to_owned(),
        gradle_sha256: "bbaeb2fef8710818cf0e261201dab964c572f92b942812df0c3620d62a529a01"
            .to_owned(),
        agp: "9.5.3".to_owned(),
    };
    // Act
    let pins = shell_pins().unwrap();
    // Assert
    assert_eq!(pins, want);
}

#[test]
fn tool_pins_reads_the_six_keys_when_versions_env_has_them() {
    // Arrange
    let want = ToolPins {
        node: "24.23.0".to_owned(),
        node_sha256_linux_x64: "2fc22187ff0f84142061112bb34fa8e1f5161172f0735b8aa98ba45917fa2369"
            .to_owned(),
        rustup: "1.29.3".to_owned(),
        rustup_init_sha256_linux_x64:
            "b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55".to_owned(),
        rust: "1.100.1".to_owned(),
        cargo_ndk: "4.1.2".to_owned(),
    };
    // Act
    let pins = tool_pins().unwrap();
    // Assert
    assert_eq!(pins, want);
}

#[test]
fn parse_tools_names_the_line_when_the_node_hash_is_not_a_sha_256() {
    // Arrange
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../versions.env"))
        .unwrap()
        .replace("NODE_SHA256_LINUX_X64=2fc2", "NODE_SHA256_LINUX_X64=2FC2");
    // Act
    let error = parse_tools(&text).unwrap_err();
    // Assert
    assert!(
        error.ends_with("NODE_SHA256_LINUX_X64 is not a SHA-256 in lower-case hex"),
        "{error}"
    );
}
