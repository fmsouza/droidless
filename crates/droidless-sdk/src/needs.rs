use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, SdkPins, Stage, fs};

/// The SDK packages a Gradle module needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needs {
    /// The API level of `platforms;android-<n>`.
    pub platform: u32,
    pub build_tools: String,
    /// The NDK version when the module has native code or its type needs one (M8 D7).
    pub ndk: Option<String>,
    /// The CMake version when the project's type builds C++ through it (M8 D7).
    pub cmake: Option<String>,
    /// One message for each value the scan could not read and took from the pins (D5).
    pub defaults: Vec<String>,
}

/// What a project's type needs from the SDK whatever its build files say (M8 D7): React Native
/// both, Tauri and Cargo the NDK, Gradle nothing more than its module's scan finds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Requires {
    pub ndk: bool,
    pub cmake: bool,
}

/// What an SDK directory holds, read from its directory names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub platforms: BTreeSet<u32>,
    pub build_tools: BTreeSet<String>,
    pub ndk: BTreeSet<String>,
    pub cmake: BTreeSet<String>,
    /// Whether `cmdline-tools/latest/bin/sdkmanager` is there.
    pub cmdline_tools: bool,
}

impl Installed {
    /// What a list of `sdkmanager` ids holds, such as an SDK pack's manifest: `platforms;android-<n>`,
    /// `build-tools;<v>`, `ndk;<v>`, `cmake;<v>` and `cmdline-tools;latest`. Any other id is not
    /// counted.
    #[must_use]
    pub fn from_ids(ids: &[String]) -> Installed {
        let mut have = Installed::default();
        for id in ids {
            match id.split_once(';') {
                Some(("platforms", platform)) => {
                    if let Some(level) = platform
                        .strip_prefix("android-")
                        .and_then(|n| n.parse().ok())
                    {
                        have.platforms.insert(level);
                    }
                }
                Some(("build-tools", version)) => {
                    have.build_tools.insert(version.to_owned());
                }
                Some(("ndk", version)) => {
                    have.ndk.insert(version.to_owned());
                }
                Some(("cmake", version)) => {
                    have.cmake.insert(version.to_owned());
                }
                Some(("cmdline-tools", "latest")) => have.cmdline_tools = true,
                _ => {}
            }
        }
        have
    }
}

/// A piece of a build file the scan looks at; comments and spaces are gone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A name, a dotted path (`libs.versions.sdk`) or a string with an interpolation in it.
    Word(String),
    Number(String),
    /// A string with no interpolation.
    Text(String),
    Symbol(char),
}

/// Reads what `module` of the Gradle project at `gradle_dir` needs from the SDK (D9): a token
/// scan of its build file, never a run of Gradle. A value in the module's file that is not a
/// literal is looked for in the Gradle root's build file, where React Native's template keeps it
/// (M8 D7); a value neither has is the pin's, with a message in [`Needs::defaults`] (D5).
/// `requires` adds what the project's type needs whatever the files say. Before the Gradle
/// project exists (`expo prebuild` or `tauri android init` makes it), the pins are used, with a
/// message.
///
/// # Errors
///
/// Fails in the `config` stage when the module has no build file, and when a file cannot be
/// read.
pub fn project_needs(
    gradle_dir: &Path,
    module: &str,
    pins: &SdkPins,
    requires: Requires,
) -> Result<Needs> {
    if !fs::exists(gradle_dir) {
        return Ok(Needs {
            platform: pins.platform,
            build_tools: pins.build_tools.clone(),
            ndk: requires.ndk.then(|| pins.ndk.clone()),
            cmake: requires.cmake.then(|| pins.cmake.clone()),
            defaults: vec![format!(
                "{} does not exist yet; droidless uses the pinned packages — run droidless \
                 prepare, then droidless setup, for the project's own",
                gradle_dir.display()
            )],
        });
    }
    let dir = module
        .split([':', '/', '\\'])
        .filter(|part| !part.is_empty())
        .fold(gradle_dir.to_path_buf(), |path, part| path.join(part));
    let (file, bytes) = read_build_file(&dir)?.ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!(
                "{module} has no build.gradle or build.gradle.kts in {}",
                gradle_dir.display()
            ),
        )
        .with_fix("set gradle.module in droidless.yml")
    })?;
    let tokens = tokenize(&String::from_utf8_lossy(&bytes));
    // The Gradle root's file, read only when the module's has a value that is not a literal.
    let mut root = Root::new(gradle_dir);
    let shown = format!("{}/{file}", module.trim_matches(':'));
    let mut defaults = Vec::new();

    let platform = match compile_sdk(&tokens) {
        Found::Value(n) => Some(n),
        Found::Unreadable => match compile_sdk(root.tokens()?) {
            Found::Value(n) => Some(n),
            Found::Unreadable | Found::Absent => None,
        },
        Found::Absent => None,
    }
    .unwrap_or_else(|| {
        defaults.push(fallback(
            "compileSdk",
            &shown,
            &format!("platforms;android-{}", pins.platform),
        ));
        pins.platform
    });
    let build_tools = match text_value(&tokens, "buildToolsVersion") {
        Found::Value(v) => v,
        Found::Absent => pins.build_tools.clone(),
        Found::Unreadable => match text_value(root.tokens()?, "buildToolsVersion") {
            Found::Value(v) => v,
            Found::Absent | Found::Unreadable => {
                defaults.push(fallback(
                    "buildToolsVersion",
                    &shown,
                    &format!("build-tools;{}", pins.build_tools),
                ));
                pins.build_tools.clone()
            }
        },
    };
    let native = requires.ndk
        || tokens.contains(&Token::Word("externalNativeBuild".to_owned()))
        || fs::is_dir(&dir.join("src").join("main").join("cpp"));
    let ndk = if native {
        Some(match text_value(&tokens, "ndkVersion") {
            Found::Value(v) => v,
            Found::Absent => pins.ndk.clone(),
            Found::Unreadable => match text_value(root.tokens()?, "ndkVersion") {
                Found::Value(v) => v,
                Found::Absent | Found::Unreadable => {
                    defaults.push(fallback("ndkVersion", &shown, &format!("ndk;{}", pins.ndk)));
                    pins.ndk.clone()
                }
            },
        })
    } else {
        None
    };
    Ok(Needs {
        platform,
        build_tools,
        ndk,
        cmake: requires.cmake.then(|| pins.cmake.clone()),
        defaults,
    })
}

/// What an SDK at `sdk` has installed. A directory that is not there holds nothing.
///
/// # Errors
///
/// Fails when a directory exists and cannot be listed.
pub fn installed(sdk: &Path) -> Result<Installed> {
    let names = |part: &str| -> Result<Vec<String>> {
        Ok(fs::list(&sdk.join(part))?
            .into_iter()
            .filter(|path| fs::is_dir(path))
            .filter_map(|path| path.file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .collect())
    };
    let bin = sdk.join("cmdline-tools").join("latest").join("bin");
    Ok(Installed {
        platforms: names("platforms")?
            .iter()
            .filter_map(|name| name.strip_prefix("android-")?.parse().ok())
            .collect(),
        build_tools: names("build-tools")?.into_iter().collect(),
        ndk: names("ndk")?.into_iter().collect(),
        cmake: names("cmake")?.into_iter().collect(),
        cmdline_tools: ["sdkmanager", "sdkmanager.bat"]
            .iter()
            .any(|name| fs::exists(&bin.join(name))),
    })
}

/// The `sdkmanager` ids `needs` asks for that `installed` lacks: the platform, the build tools,
/// the NDK, then CMake.
#[must_use]
pub fn missing(needs: &Needs, installed: &Installed) -> Vec<String> {
    let mut absent = Vec::new();
    if !installed.platforms.contains(&needs.platform) {
        absent.push(format!("platforms;android-{}", needs.platform));
    }
    if !installed.build_tools.contains(&needs.build_tools) {
        absent.push(format!("build-tools;{}", needs.build_tools));
    }
    if let Some(ndk) = needs.ndk.as_ref().filter(|v| !installed.ndk.contains(*v)) {
        absent.push(format!("ndk;{ndk}"));
    }
    if let Some(cmake) = needs
        .cmake
        .as_ref()
        .filter(|v| !installed.cmake.contains(*v))
    {
        absent.push(format!("cmake;{cmake}"));
    }
    absent
}

/// The Gradle root's build file as tokens, read the first time it is asked for; a root with no
/// build file has none.
struct Root<'p> {
    dir: &'p Path,
    read: Option<Vec<Token>>,
}

impl<'p> Root<'p> {
    fn new(dir: &'p Path) -> Self {
        Self { dir, read: None }
    }

    fn tokens(&mut self) -> Result<&[Token]> {
        if self.read.is_none() {
            self.read = Some(
                read_build_file(self.dir)?
                    .map(|(_, bytes)| tokenize(&String::from_utf8_lossy(&bytes)))
                    .unwrap_or_default(),
            );
        }
        Ok(self.read.as_deref().unwrap_or_default())
    }
}

fn fallback(key: &str, file: &str, package: &str) -> String {
    format!("droidless could not read {key} from {file}; it installs {package}, its pinned default")
}

/// The module's build file name and bytes: the Kotlin one is looked for first.
fn read_build_file(dir: &Path) -> Result<Option<(&'static str, Vec<u8>)>> {
    for name in ["build.gradle.kts", "build.gradle"] {
        let path: PathBuf = dir.join(name);
        if let Some(bytes) = fs::read_optional(&path)? {
            return Ok(Some((name, bytes)));
        }
    }
    Ok(None)
}

enum Found<T> {
    Value(T),
    /// The key is there and its value is not a literal.
    Unreadable,
    Absent,
}

fn compile_sdk(tokens: &[Token]) -> Found<u32> {
    let mut seen = false;
    for at in key_positions(tokens, &["compileSdk", "compileSdkVersion"]) {
        seen = true;
        if let Some(Token::Number(n)) = value_after(tokens, at)
            && let Ok(level) = n.parse()
        {
            return Found::Value(level);
        }
    }
    if seen {
        Found::Unreadable
    } else {
        Found::Absent
    }
}

fn text_value(tokens: &[Token], key: &str) -> Found<String> {
    let mut seen = false;
    for at in key_positions(tokens, &[key]) {
        seen = true;
        if let Some(Token::Text(text)) = value_after(tokens, at)
            && !text.is_empty()
        {
            return Found::Value(text.clone());
        }
    }
    if seen {
        Found::Unreadable
    } else {
        Found::Absent
    }
}

/// The index after each token that is one of `keys`.
fn key_positions<'a>(tokens: &'a [Token], keys: &'a [&str]) -> impl Iterator<Item = usize> + 'a {
    tokens.iter().enumerate().filter_map(move |(i, token)| {
        matches!(token, Token::Word(w) if keys.contains(&w.as_str())).then_some(i + 1)
    })
}

/// The value a key at `at - 1` is given: past `=`, `(`, the AGP 9 block (`{ version = release(`)
/// and `release(`.
fn value_after(tokens: &[Token], mut at: usize) -> Option<&Token> {
    loop {
        match tokens.get(at)? {
            Token::Symbol('=' | '(' | '{') => at += 1,
            Token::Word(w) if w == "version" || w == "release" => at += 1,
            other => return Some(other),
        }
    }
}

/// Splits build file text into tokens, dropping `//` and `/* */` comments and spaces. A comment
/// marker inside a string is part of the string.
fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && next == Some('/') {
            while chars.get(i).is_some_and(|&c| c != '\n') {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while chars.get(i).is_some()
                && !(chars.get(i) == Some(&'*') && chars.get(i + 1) == Some(&'/'))
            {
                i += 1;
            }
            i += 2;
        } else if c == '"' || c == '\'' {
            let (token, end) = string(&chars, i);
            tokens.push(token);
            i = end;
        } else if c.is_ascii_digit() {
            let end = run(&chars, i, |c| {
                c.is_ascii_alphanumeric() || c == '.' || c == '_'
            });
            tokens.push(Token::Number(slice(&chars, i, end)));
            i = end;
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let end = run(&chars, i, |c| {
                c.is_alphanumeric() || c == '.' || c == '_' || c == '$'
            });
            tokens.push(Token::Word(slice(&chars, i, end)));
            i = end;
        } else {
            tokens.push(Token::Symbol(c));
            i += 1;
        }
    }
    tokens
}

fn slice(chars: &[char], from: usize, to: usize) -> String {
    chars
        .get(from..to)
        .map(|part| part.iter().collect())
        .unwrap_or_default()
}

fn run(chars: &[char], from: usize, keep: impl Fn(char) -> bool) -> usize {
    let mut end = from;
    while chars.get(end).is_some_and(|&c| keep(c)) {
        end += 1;
    }
    end
}

/// The string opening at `start` and the index after it. A string with `$` in it is a [`Token::Word`]:
/// its value is not a literal.
fn string(chars: &[char], start: usize) -> (Token, usize) {
    let quote = chars.get(start).copied().unwrap_or('"');
    let triple = chars.get(start + 1) == Some(&quote) && chars.get(start + 2) == Some(&quote);
    let open = if triple { 3 } else { 1 };
    let mut i = start + open;
    let mut body = String::new();
    while let Some(&c) = chars.get(i) {
        if c == '\\' && !triple {
            if let Some(&escaped) = chars.get(i + 1) {
                body.push(escaped);
            }
            i += 2;
        } else if c == quote
            && (!triple || (chars.get(i + 1) == Some(&quote) && chars.get(i + 2) == Some(&quote)))
        {
            i += open;
            break;
        } else if c == '\n' && !triple {
            break;
        } else {
            body.push(c);
            i += 1;
        }
    }
    let token = if body.contains('$') {
        Token::Word(body)
    } else {
        Token::Text(body)
    };
    (token, i.min(chars.len()))
}

#[cfg(test)]
#[path = "needs_test.rs"]
mod tests;
