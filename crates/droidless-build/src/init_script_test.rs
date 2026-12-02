use droidless_core::Stage;

use super::*;

#[test]
fn init_script_sets_code_and_name_and_nulls_signing_when_rendered() {
    // Arrange
    let expected = include_str!("init_script_expected.gradle");
    // Act
    let script = init_script("app", 42, Some("1.2.3")).unwrap();
    // Assert
    assert_eq!(script, expected);
}

#[test]
fn init_script_leaves_the_name_alone_when_none_is_given() {
    // Arrange / Act
    let script = init_script(":feature:app", 7, None).unwrap();
    // Assert
    assert!(script.contains("p.path == ':feature:app'"));
    assert!(script.contains("o.versionCode.set(7)"));
    assert!(!script.contains("versionName"));
}

#[test]
fn init_script_escapes_quotes_and_backslashes_when_the_name_has_them() {
    // Arrange / Act
    let script = init_script("app", 1, Some(r"a'b\c")).unwrap();
    // Assert
    assert!(script.contains(r"o.versionName.set('a\'b\\c')"));
}

#[test]
fn init_script_is_exit_10_when_the_name_has_a_control_character() {
    // Arrange / Act
    let error = init_script("app", 1, Some("1.0\n2")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.to_string(),
        "[config] version in droidless.yml holds a control character — remove it from version"
    );
}

#[test]
fn init_script_is_exit_10_when_the_module_has_a_space() {
    // Arrange / Act
    let error = init_script("my app", 1, None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn init_script_never_assigns_a_bare_null_signing_config_when_rendered() {
    // Arrange / Act
    let script = init_script("app", 1, None).unwrap();
    // Assert
    assert!(!script.contains("signingConfig = null\n"), "{script}");
    assert!(
        script
            .contains("it.parameterTypes[0].name == 'com.android.build.api.dsl.ApkSigningConfig'"),
        "{script}"
    );
    for unsigned in [
        "unsign(ext.defaultConfig)",
        "ext.productFlavors.each { unsign(it) }",
        "ext.buildTypes.each { unsign(it) }",
    ] {
        assert!(script.contains(unsigned), "{unsigned} in {script}");
    }
}
