//! Running child processes through a seam, with a scrubbed environment.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;

use crate::{Env, Error, Result, Stage};

/// A program to run.
#[derive(Clone, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
    pub stdin: Option<Vec<u8>>,
}

/// Program, arguments and directory are shown (arguments never carry secrets); the
/// environment by name only, and stdin by its length.
impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.env.iter().map(|(name, _)| name.as_str()).collect();
        let mut s = f.debug_struct("Command");
        s.field("program", &self.program)
            .field("args", &self.args)
            .field("env", &names)
            .field("cwd", &self.cwd);
        match &self.stdin {
            Some(bytes) => s.field("stdin", &format_args!("Some(<{} bytes>)", bytes.len())),
            None => s.field("stdin", &format_args!("None")),
        };
        s.finish()
    }
}

impl Command {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
            stdin: None,
        }
    }

    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    #[must_use]
    pub fn env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }
}

/// What a finished process produced. `status` is -1 when it ended without an exit code.
#[derive(Clone, PartialEq, Eq)]
pub struct Output {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// The status is shown; the streams by their length only, since a tool may print a secret.
impl fmt::Debug for Output {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Output")
            .field("status", &self.status)
            .field("stdout", &format_args!("<{} bytes>", self.stdout.len()))
            .field("stderr", &format_args!("<{} bytes>", self.stderr.len()))
            .finish()
    }
}

pub trait ProcessRunner: Send + Sync + std::fmt::Debug {
    fn run(&self, command: &Command) -> Result<Output>;
}

/// The error for a program that could not be started.
#[must_use]
pub fn start_error(program: &str, reason: &str) -> Error {
    Error::new(Stage::Run, format!("could not run {program}: {reason}"))
        .with_fix(format!("check that {program} is installed and on PATH"))
}

/// The environment a child gets: the parent's, minus droidless and Google credentials, then
/// the command's own variables, which win. A child never opens the secret store.
#[must_use]
pub fn child_env(parent: &Env, command: &Command) -> Vec<(String, String)> {
    let mut vars: BTreeMap<String, String> = parent
        .pairs()
        .filter(|(name, _)| {
            !name.starts_with("DROIDLESS_") && *name != "GOOGLE_APPLICATION_CREDENTIALS"
        })
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    vars.extend(command.env.iter().cloned());
    vars.insert("DROIDLESS_NO_SECRET_STORE".to_string(), "1".to_string());
    vars.into_iter().collect()
}

/// Runs real processes. Its `Debug` goes through `Env`'s, which shows names only.
#[derive(Debug, Clone)]
pub struct SystemProcessRunner {
    parent: Env,
}

impl SystemProcessRunner {
    #[must_use]
    pub fn new(parent: Env) -> Self {
        Self { parent }
    }
}

impl ProcessRunner for SystemProcessRunner {
    fn run(&self, command: &Command) -> Result<Output> {
        let fail = |e: std::io::Error| start_error(&command.program, &e.to_string());
        let mut process = std::process::Command::new(&command.program);
        process
            .args(&command.args)
            .env_clear()
            .envs(child_env(&self.parent, command))
            .stdin(if command.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &command.cwd {
            process.current_dir(cwd);
        }
        let mut child = process.spawn().map_err(fail)?;
        // Feed stdin from its own thread so a large input cannot deadlock against full output pipes.
        let writer = match (child.stdin.take(), command.stdin.clone()) {
            (Some(mut pipe), Some(bytes)) => Some(std::thread::spawn(move || {
                // A child that exits without reading its input closes the pipe; that is not our error.
                let _ = pipe.write_all(&bytes);
            })),
            _ => None,
        };
        let output = child.wait_with_output().map_err(fail)?;
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        Ok(Output {
            status: output.status.code().unwrap_or(-1),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

#[cfg(test)]
#[path = "process_test.rs"]
mod tests;
