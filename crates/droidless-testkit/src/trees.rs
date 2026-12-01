//! An Android SDK and a JDK as directory trees, for the tests that look for them.

use std::path::Path;

use droidless_core::{Result, fs};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// An SDK at `dir` holding each of `packages` as sdkmanager names it: `platforms;android-35` is
/// the directory `platforms/android-35`. With no package it is an empty directory.
pub fn fake_sdk(dir: &Path, packages: &[&str]) -> Result<()> {
    fs::create_dirs(dir)?;
    for package in packages {
        let path = package
            .split(';')
            .fold(dir.to_path_buf(), |p, part| p.join(part));
        fs::create_dirs(&path)?;
    }
    Ok(())
}

/// A JDK at `dir`: a `release` file naming `version` and `bin/java`, `bin/keytool` and
/// `bin/jarsigner`, each a file that can be run.
pub fn fake_jdk(dir: &Path, version: &str) -> Result<()> {
    fake_java_home(dir, version, &["java", "keytool", "jarsigner"])
}

/// As [`fake_jdk`] with only the named tools in `bin`: a JRE has no `jarsigner`.
pub fn fake_java_home(dir: &Path, version: &str, tools: &[&str]) -> Result<()> {
    let bin = dir.join("bin");
    fs::create_dirs(&bin)?;
    fs::create_file(
        &dir.join("release"),
        format!("IMPLEMENTOR=\"Test\"\nJAVA_VERSION=\"{version}\"\n").as_bytes(),
    )?;
    for tool in tools {
        let file = fs::create_with_mode(&bin.join(format!("{tool}{EXE}")), 0o755)?;
        drop(file);
    }
    Ok(())
}
