//! An Android SDK and a JDK as directory trees, for the tests that look for them.

use std::path::Path;

use droidless_core::{Result, SdkPins, fs, sdk_pins};

use crate::{BundleFixture, sha256_hex};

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

/// A small stand-in for Google's command-line tools zip: one top directory, `cmdline-tools`, with
/// an executable `bin/sdkmanager` and a `source.properties`. Its SHA-256 is its own, which no
/// scripted transport could take from Google's real file.
#[must_use]
pub fn tools_zip() -> Vec<u8> {
    const UNIX: u16 = (3 << 8) | 20;
    BundleFixture::new()
        .entry("cmdline-tools/bin/", b"")
        .entry("cmdline-tools/bin/sdkmanager", b"#!/bin/sh\n")
        .attributes(UNIX, 0o100_755 << 16)
        .entry("cmdline-tools/source.properties", b"Pkg.Revision=20.0\n")
        .bytes()
}

/// The real SDK pins with every command-line tools SHA-256 set to that of [`tools_zip`], so a
/// scripted download of it passes the hash check on any system.
///
/// # Errors
///
/// Fails as [`sdk_pins`] does.
pub fn tools_pins() -> Result<SdkPins> {
    let hash = sha256_hex(&tools_zip());
    Ok(SdkPins {
        cmdline_tools_sha256_linux: hash.clone(),
        cmdline_tools_sha256_mac_x86_64: hash.clone(),
        cmdline_tools_sha256_mac_arm64: hash,
        ..sdk_pins()?
    })
}
