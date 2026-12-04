//! Running child processes through a seam, with an environment policy and a choice of streams.

use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use zeroize::Zeroizing;

use crate::env::NO_SECRET_STORE;
use crate::{Env, Error, Os, Result, Secret, Stage};

/// What of droidless's environment a child gets. See [`child_env`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EnvPolicy {
    /// A tool droidless drives: everything but secrets, and no secret store.
    #[default]
    Tool,
    /// As `Tool`, but only the named variables of the parent's; a trailing `*` is a prefix.
    Only(Vec<String>),
    /// The user's own script under `session`, and nothing else: the parent's as they are.
    Trusted,
    /// Exactly the command's own variables.
    Empty,
}

/// Where a child's standard streams go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Streams {
    /// Stdout and stderr are collected into [`Output`]; stdin is the null device.
    #[default]
    Captured,
    /// The child shares droidless's stdin, stdout and stderr.
    Inherited,
    /// All three are the null device.
    Null,
    /// Stdin is the null device, or the command's bytes; stdout and stderr both go to droidless's
    /// stderr, so a long child shows its output while droidless's stdout stays its own.
    Stderr,
}

/// A program to run.
#[derive(Clone, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Variables that hold a secret, set in this child's environment only (added after the
    /// environment policy, as `env` is) and wiped when the command is dropped.
    pub secret_env: Vec<(String, Zeroizing<String>)>,
    pub cwd: Option<PathBuf>,
    pub stdin: Option<Zeroizing<Vec<u8>>>,
    pub env_policy: EnvPolicy,
    pub streams: Streams,
    /// Names of variables that hold a secret under a name the user chose; each one, and the
    /// same name with `_FILE`, is kept from the child.
    pub scrub: Vec<String>,
    pub timeout: Option<Duration>,
}

/// Program, arguments and directory are shown (arguments never carry secrets); the
/// environment, secret or not, by name only, and stdin by its length.
impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.env.iter().map(|(name, _)| name.as_str()).collect();
        let secret_names: Vec<&str> = self
            .secret_env
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        let mut s = f.debug_struct("Command");
        s.field("program", &self.program)
            .field("args", &self.args)
            .field("env", &names)
            .field("secret_env", &secret_names)
            .field("cwd", &self.cwd);
        match &self.stdin {
            Some(bytes) => s.field("stdin", &format_args!("Some(<{} bytes>)", bytes.len())),
            None => s.field("stdin", &format_args!("None")),
        };
        s.field("env_policy", &self.env_policy)
            .field("streams", &self.streams)
            .field("scrub", &self.scrub)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl Command {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            secret_env: Vec::new(),
            cwd: None,
            stdin: None,
            env_policy: EnvPolicy::default(),
            streams: Streams::default(),
            scrub: Vec::new(),
            timeout: None,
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

    #[must_use]
    pub fn env_policy(mut self, policy: EnvPolicy) -> Self {
        self.env_policy = policy;
        self
    }

    #[must_use]
    pub fn streams(mut self, streams: Streams) -> Self {
        self.streams = streams;
        self
    }

    /// Adds names of variables that hold a secret; see [`Command::scrub`](Self#structfield.scrub).
    #[must_use]
    pub fn scrub<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.scrub.extend(names.into_iter().map(Into::into));
        self
    }

    #[must_use]
    pub fn timeout(mut self, limit: Duration) -> Self {
        self.timeout = Some(limit);
        self
    }

    /// Sets `name` in this child's environment only; the value is zeroized on drop and never
    /// shown. It is set whatever the name, as `env` is.
    #[must_use]
    pub fn secret_env(mut self, name: impl Into<String>, value: &Secret) -> Self {
        let text = String::from_utf8_lossy(value.expose()).into_owned();
        self.secret_env.push((name.into(), Zeroizing::new(text)));
        self
    }

    /// Plain bytes on the child's stdin (not a secret), such as `sdkmanager`'s licence answers.
    #[must_use]
    pub fn stdin_bytes(mut self, bytes: Vec<u8>) -> Self {
        self.stdin = Some(Zeroizing::new(bytes));
        self
    }

    /// Feeds the secret to the child on its stdin. The copy is wiped when the command is dropped.
    #[must_use]
    pub fn stdin_secret(mut self, secret: &Secret) -> Self {
        self.stdin = Some(Zeroizing::new(secret.expose().to_vec()));
        self
    }
}

/// What a finished process produced. `status` is -1 when it ended without an exit code.
#[derive(Clone, PartialEq, Eq)]
pub struct Output {
    pub status: i32,
    pub stdout: Zeroizing<Vec<u8>>,
    pub stderr: Zeroizing<Vec<u8>>,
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

/// A child that was started and not waited for.
pub trait Child: Send + std::fmt::Debug {
    fn id(&self) -> u32;
    /// Waits for the child to end; its status is -1 when it ended without an exit code.
    fn wait(&mut self) -> Result<i32>;
    /// The child's status if it has ended, as `wait` gives it, without waiting; `None` while it
    /// runs. A child that cannot tell always says it runs.
    fn try_wait(&mut self) -> Result<Option<i32>> {
        Ok(None)
    }
    fn kill(&mut self) -> Result<()>;
}

/// This process's ends of a child's DevTools pipe: what is written to `to_child` the child reads
/// on its fd 3, and what it writes on its fd 4 is read from `from_child` (Chrome's
/// `--remote-debugging-pipe`).
pub struct DevtoolsPipe {
    pub to_child: Box<dyn Write + Send>,
    pub from_child: Box<dyn Read + Send>,
}

impl fmt::Debug for DevtoolsPipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DevtoolsPipe").finish_non_exhaustive()
    }
}

pub trait ProcessRunner: Send + Sync + std::fmt::Debug {
    /// Runs the command to its end. Its streams are `Captured`, `Inherited` or `Stderr`.
    fn run(&self, command: &Command) -> Result<Output>;
    /// Starts the command and returns at once. Its streams are `Inherited` or `Null`.
    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>>;
    /// As `spawn`, for a child that must not outlive droidless: the runner's `started` hook is
    /// told its pid, so an interrupt ends it with its group, `ended` once it is reaped, and its
    /// `kill` ends its group too. A runner that watches nothing spawns it as `spawn` does.
    fn spawn_watched(&self, command: &Command) -> Result<Box<dyn Child>> {
        self.spawn(command)
    }
    /// As `spawn`, with a [`DevtoolsPipe`] on the child's fds 3 and 4. A runner that cannot give
    /// one refuses.
    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        Err(Error::new(
            Stage::Run,
            format!("{} cannot be given a devtools pipe", command.program),
        )
        .with_fix("start it through a runner that gives one"))
    }
}

/// A runner that keeps the variables `names` from every command it runs, as each command's own
/// [`Command::scrub`](Command#structfield.scrub) does: for the questions a stage asks besides its
/// steps (git, a tool's version), so none of them sees a secret the steps never see.
#[derive(Debug)]
pub struct Scrubbing {
    runner: Arc<dyn ProcessRunner>,
    names: Vec<String>,
}

impl Scrubbing {
    #[must_use]
    pub fn new(runner: Arc<dyn ProcessRunner>, names: Vec<String>) -> Self {
        Self { runner, names }
    }

    /// `command`, with `names` added to its own.
    fn scrubbed(&self, command: &Command) -> Command {
        command.clone().scrub(self.names.iter().cloned())
    }
}

impl ProcessRunner for Scrubbing {
    fn run(&self, command: &Command) -> Result<Output> {
        self.runner.run(&self.scrubbed(command))
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        self.runner.spawn(&self.scrubbed(command))
    }

    fn spawn_watched(&self, command: &Command) -> Result<Box<dyn Child>> {
        self.runner.spawn_watched(&self.scrubbed(command))
    }

    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        self.runner
            .spawn_with_devtools_pipe(&self.scrubbed(command))
    }
}

/// What a platform adds around a real child: `pre_spawn` adjusts it before it starts (for `Tool`
/// and `Only` children unless their streams are `Inherited`, so an interactive child stays in the
/// terminal's foreground group, and for every child whose streams are `Null`, which is how a
/// detached child is spawned), and `kill_tree` stops it and what it started when it overruns its
/// timeout, or when a child spawned watched or with a devtools pipe is killed. `started` and
/// `ended` are told the pid of every child `run` starts, and of every child spawned watched or
/// with a devtools pipe, and when it is done, for the signal cleanup.
#[derive(Debug, Clone, Copy)]
pub struct ProcessHooks {
    pub pre_spawn: fn(&mut std::process::Command),
    pub kill_tree: fn(u32),
    pub started: fn(u32),
    pub ended: fn(u32),
}

impl ProcessHooks {
    /// Nothing before the start; at a timeout only the child itself is killed.
    const NONE: Self = Self {
        pre_spawn: |_| {},
        kill_tree: |_| {},
        started: |_| {},
        ended: |_| {},
    };
}

/// The error for a program that could not be started.
#[doc(hidden)]
#[must_use]
pub fn start_error(program: &str, reason: &str) -> Error {
    Error::new(Stage::Run, format!("could not run {program}: {reason}"))
        .with_fix(format!("check that {program} is installed and on PATH"))
}

/// Refuses a command `run` cannot take: one with its streams on the null device. Every
/// [`ProcessRunner`] calls it, so a scripted runner refuses what the real one refuses.
#[doc(hidden)]
pub fn check_run_streams(command: &Command) -> Result<()> {
    if command.streams == Streams::Null {
        return Err(Error::new(
            Stage::Run,
            format!(
                "{} cannot be run with its streams on the null device",
                command.program
            ),
        )
        .with_fix("spawn it instead, or capture or inherit its streams"));
    }
    Ok(())
}

/// Refuses a command `spawn` cannot take: one with its streams captured or sent to droidless's
/// stderr. Every [`ProcessRunner`] calls it, so a scripted runner refuses what the real one refuses.
#[doc(hidden)]
pub fn check_spawn_streams(command: &Command) -> Result<()> {
    let what = match command.streams {
        Streams::Captured => "captured",
        Streams::Stderr => "sent to droidless's stderr",
        Streams::Inherited | Streams::Null => return Ok(()),
    };
    Err(Error::new(
        Stage::Run,
        format!(
            "{} cannot be spawned with its streams {what}",
            command.program
        ),
    )
    .with_fix("run it instead, or inherit its streams or send them to the null device"))
}

/// Variables that hold a secret whatever command runs.
const SECRET_NAMES: [&str; 5] = [
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_OAUTH_ACCESS_TOKEN",
    "CLOUDSDK_AUTH_ACCESS_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_URL",
];
const SECRET_PREFIX: &str = "DROIDLESS_";

/// Names compared as `os` compares them: without ASCII case on Windows.
fn same_name(os: Os, a: &str, b: &str) -> bool {
    if os == Os::Windows {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn has_prefix(os: Os, name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|head| same_name(os, head, prefix))
}

/// `name` without `suffix`, when it ends in it.
fn strip_suffix<'a>(os: Os, name: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = name.len().checked_sub(suffix.len())?;
    let tail = name.get(cut..)?;
    same_name(os, tail, suffix)
        .then(|| name.get(..cut))
        .flatten()
}

fn is_secret(os: Os, name: &str, scrub: &[String]) -> bool {
    has_prefix(os, name, SECRET_PREFIX)
        || SECRET_NAMES
            .iter()
            .any(|secret| same_name(os, name, secret))
        || scrub.iter().any(|secret| {
            same_name(os, name, secret)
                || strip_suffix(os, name, "_FILE").is_some_and(|base| same_name(os, base, secret))
        })
}

/// Whether `name` is one of `wanted`, where a trailing `*` makes a prefix.
fn is_wanted(os: Os, name: &str, wanted: &[String]) -> bool {
    wanted
        .iter()
        .any(|pattern| match pattern.strip_suffix('*') {
            Some(prefix) => has_prefix(os, name, prefix),
            None => same_name(os, name, pattern),
        })
}

/// The environment a child gets, by the command's [`EnvPolicy`], with names compared as the
/// parent's system compares them.
///
/// `Tool`: the parent's variables minus secrets (the `DROIDLESS_` prefix, Google and CI
/// credentials, and each name in [`Command::scrub`](Command#structfield.scrub) with its `_FILE`
/// twin), then the command's own, which win, then `DROIDLESS_NO_SECRET_STORE=1`, so a child
/// never opens the secret store. `Only`: as `Tool`, of the parent's only those named.
/// `Trusted`: the parent's as they are, then the command's. `Empty`: exactly the command's.
/// On Windows a command variable replaces a parent variable whose name differs only in case.
#[must_use]
pub fn child_env(parent: &Env, command: &Command) -> Vec<(String, String)> {
    let os = parent.os();
    let inherited: Vec<(&str, &str)> = match &command.env_policy {
        EnvPolicy::Tool => parent
            .pairs()
            .filter(|(name, _)| !is_secret(os, name, &command.scrub))
            .collect(),
        EnvPolicy::Only(wanted) => parent
            .pairs()
            .filter(|(name, _)| is_wanted(os, name, wanted) && !is_secret(os, name, &command.scrub))
            .collect(),
        EnvPolicy::Trusted => parent.pairs().collect(),
        EnvPolicy::Empty => Vec::new(),
    };
    let marker = match command.env_policy {
        EnvPolicy::Tool | EnvPolicy::Only(_) => Some((NO_SECRET_STORE, "1")),
        EnvPolicy::Trusted | EnvPolicy::Empty => None,
    };
    let own = command.env.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let vars = Env::for_os(os, inherited.into_iter().chain(own).chain(marker));
    vars.pairs()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The command's secret variables as the real runner sets them. Never part of [`child_env`], which
/// tests read and print.
#[must_use]
pub(crate) fn child_secret_env(command: &Command) -> Vec<(&str, &str)> {
    command
        .secret_env
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

/// Runs real processes. Its `Debug` goes through `Env`'s, which shows names only.
#[derive(Debug, Clone)]
pub struct SystemProcessRunner {
    parent: Env,
    hooks: ProcessHooks,
}

impl SystemProcessRunner {
    #[must_use]
    pub fn new(parent: Env) -> Self {
        Self {
            parent,
            hooks: ProcessHooks::NONE,
        }
    }

    #[must_use]
    pub fn with_hooks(self, hooks: ProcessHooks) -> Self {
        Self { hooks, ..self }
    }

    /// The real command, with its environment, directory, stdin and hooks; stdout and stderr are
    /// left to the caller.
    fn prepare(&self, command: &Command) -> std::process::Command {
        let mut process = std::process::Command::new(&command.program);
        process
            .args(&command.args)
            .env_clear()
            .envs(child_env(&self.parent, command))
            .envs(child_secret_env(command));
        if let Some(cwd) = &command.cwd {
            process.current_dir(cwd);
        }
        process.stdin(match (&command.stdin, command.streams) {
            (Some(_), _) => Stdio::piped(),
            (None, Streams::Inherited) => Stdio::inherit(),
            (None, Streams::Captured | Streams::Null | Streams::Stderr) => Stdio::null(),
        });
        // A detached child (`Null` streams, as on Windows below) gets the hook whatever its
        // environment: it is what puts the child in a session of its own. An interactive child
        // does not get it: it stays in the terminal's foreground group.
        if command.streams == Streams::Null
            || (command.streams != Streams::Inherited
                && matches!(command.env_policy, EnvPolicy::Tool | EnvPolicy::Only(_)))
        {
            (self.hooks.pre_spawn)(&mut process);
        }
        process
    }

    /// Starts `process`, prepared from `command`, with its stdout and stderr by the command's
    /// streams, and returns at once. `process` is dropped once the child is started.
    fn start(&self, command: &Command, mut process: std::process::Command) -> Result<SystemChild> {
        let fail = |e: std::io::Error| start_error(&command.program, &e.to_string());
        let streams = || {
            if command.streams == Streams::Null {
                Stdio::null()
            } else {
                Stdio::inherit()
            }
        };
        process.stdout(streams()).stderr(streams());
        // On Windows a detached child still inherits every inheritable handle of this process
        // (std passes `bInheritHandles = TRUE`). The core makes no Win32 call, so the caller of a
        // `Null` spawn makes this process's standard handles not inheritable first: the agent's
        // launch does, through `droidless_sys::windows::stop_inheriting_standard_handles`.
        #[cfg(windows)]
        if command.streams == Streams::Null {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            process.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }
        let mut child = process.spawn().map_err(fail)?;
        feed_stdin(&mut child, command);
        Ok(SystemChild {
            program: command.program.clone(),
            child,
            ended: None,
            kill_tree: None,
        })
    }

    /// Tells the `started` hook the child's pid, and has it tell `ended` once reaped and take
    /// its group with it when killed.
    fn watch(&self, child: &mut SystemChild) {
        (self.hooks.started)(child.id());
        child.ended = Some(self.hooks.ended);
        child.kill_tree = Some(self.hooks.kill_tree);
    }
}

/// Tells the `ended` hook that a child `run` started is done, on every way out of `run`.
struct Ended {
    hook: fn(u32),
    pid: u32,
}

impl Drop for Ended {
    fn drop(&mut self) {
        (self.hook)(self.pid);
    }
}

/// Feeds stdin from its own thread, so a large input cannot deadlock against full output pipes.
/// The thread is never joined: a child that does not read its input must not hold droidless.
fn feed_stdin(child: &mut std::process::Child, command: &Command) {
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), command.stdin.clone()) {
        std::thread::spawn(move || {
            // A child that exits without reading its input closes the pipe; that is not our error.
            let _ = pipe.write_all(&bytes);
        });
    }
}

/// What the threads around a running child report.
enum Event {
    Stdout(Zeroizing<Vec<u8>>),
    Stderr(Zeroizing<Vec<u8>>),
    Expired,
}

/// Reads a pipe to its end on a thread, then reports it. A read error ends the stream early.
fn read_on_thread<R: Read + Send + 'static>(
    mut pipe: R,
    events: Sender<Event>,
    wrap: fn(Zeroizing<Vec<u8>>) -> Event,
) {
    std::thread::spawn(move || {
        let mut bytes = Zeroizing::new(Vec::new());
        let _ = pipe.read_to_end(&mut bytes);
        let _ = events.send(wrap(bytes));
    });
}

/// How often a child with a deadline is checked for its end.
const POLL: Duration = Duration::from_millis(10);

impl ProcessRunner for SystemProcessRunner {
    fn run(&self, command: &Command) -> Result<Output> {
        check_run_streams(command)?;
        let fail = |e: std::io::Error| start_error(&command.program, &e.to_string());
        let mut process = self.prepare(command);
        let captured = command.streams == Streams::Captured;
        let (out, err) = match command.streams {
            Streams::Stderr => (
                Stdio::from(std::io::stderr()),
                Stdio::from(std::io::stderr()),
            ),
            _ if captured => (Stdio::piped(), Stdio::piped()),
            _ => (Stdio::inherit(), Stdio::inherit()),
        };
        let mut child = process.stdout(out).stderr(err).spawn().map_err(fail)?;
        (self.hooks.started)(child.id());
        let _ended = Ended {
            hook: self.hooks.ended,
            pid: child.id(),
        };
        feed_stdin(&mut child, command);

        let (events, received) = mpsc::channel();
        if let Some(pipe) = child.stdout.take() {
            read_on_thread(pipe, events.clone(), Event::Stdout);
        }
        if let Some(pipe) = child.stderr.take() {
            read_on_thread(pipe, events.clone(), Event::Stderr);
        }
        // Dropping the cancel side when `run` returns stops the deadline thread early.
        let (_cancel, cancelled) = mpsc::channel::<()>();
        if let Some(limit) = command.timeout {
            let events = events.clone();
            std::thread::spawn(move || {
                if cancelled.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                    let _ = events.send(Event::Expired);
                }
            });
        }
        drop(events);

        let mut pending = usize::from(captured) * 2;
        let mut stdout = Zeroizing::new(Vec::new());
        let mut stderr = Zeroizing::new(Vec::new());
        let mut status = None;
        loop {
            if status.is_none() {
                status = child.try_wait().map_err(fail)?;
            }
            if status.is_some() && pending == 0 {
                break;
            }
            // Without a deadline nothing needs a poll: the end of the readers is enough.
            let event = if status.is_some() || command.timeout.is_none() {
                received.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                received.recv_timeout(POLL)
            };
            match event {
                Ok(Event::Stdout(bytes)) => {
                    stdout = bytes;
                    pending -= 1;
                }
                Ok(Event::Stderr(bytes)) => {
                    stderr = bytes;
                    pending -= 1;
                }
                Ok(Event::Expired) => {
                    (self.hooks.kill_tree)(child.id());
                    let _ = child.kill();
                    // Reaped on its own thread; the reader threads are abandoned with any
                    // grandchild that still holds a pipe.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    let limit = command.timeout.unwrap_or_default().as_secs_f64();
                    return Err(Error::new(
                        Stage::Run,
                        format!("{} did not finish within {limit} s", command.program),
                    )
                    .with_fix(format!("check what {} is waiting for", command.program)));
                }
                Err(RecvTimeoutError::Timeout) => {}
                // No reader and no deadline is left, so nothing can interrupt a plain wait.
                Err(RecvTimeoutError::Disconnected) => {
                    if status.is_none() {
                        status = Some(child.wait().map_err(fail)?);
                    }
                    break;
                }
            }
        }
        Ok(Output {
            status: status.and_then(|s| s.code()).unwrap_or(-1),
            stdout,
            stderr,
        })
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        check_spawn_streams(command)?;
        Ok(Box::new(self.start(command, self.prepare(command))?))
    }

    fn spawn_watched(&self, command: &Command) -> Result<Box<dyn Child>> {
        check_spawn_streams(command)?;
        let mut child = self.start(command, self.prepare(command))?;
        self.watch(&mut child);
        Ok(Box::new(child))
    }

    /// The child reads the first pipe on its fd 3 and writes the second on its fd 4; this process
    /// keeps the other ends. The child's ends close here once it has started, so `from_child`
    /// ends when the child does. The `started` hook is told its pid at once, and the child tells
    /// `ended` once it is reaped, so an interrupt stops it meanwhile. Its `kill` goes through
    /// `kill_tree` too, so the helpers a browser starts in its group go with it.
    #[cfg(unix)]
    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        check_spawn_streams(command)?;
        let fail = |e: std::io::Error| start_error(&command.program, &e.to_string());
        let (child_reads, to_child) = std::io::pipe().map_err(fail)?;
        let (from_child, child_writes) = std::io::pipe().map_err(fail)?;
        let mut process = self.prepare(command);
        droidless_sys::unix::devtools_fds(&mut process, child_reads.into(), child_writes.into());
        let mut child = self.start(command, process)?;
        self.watch(&mut child);
        Ok((
            Box::new(child),
            DevtoolsPipe {
                to_child: Box::new(to_child),
                from_child: Box::new(from_child),
            },
        ))
    }

    #[cfg(windows)]
    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        check_spawn_streams(command)?;
        Err(console_session_on_windows())
    }
}

/// The refusal of the Play Console session on Windows, where droidless cannot give the headless
/// browser its DevTools pipe yet (exit 24).
#[must_use]
pub fn console_session_on_windows() -> Error {
    Error::new(
        Stage::WebSession,
        "the Console session is not available on Windows yet",
    )
    .with_fix(
        "Console automation on Windows comes in milestone 6b; until then, run the Console steps \
         on Linux or macOS",
    )
}

/// A real child that was spawned. `ended`, when set, is the hook told its pid once it is reaped:
/// by `wait`, by a `try_wait` that sees its end, or by `kill`, which then reaps it. `kill_tree`,
/// when set, is the hook `kill` gives its pid first, to stop what it started, until it is reaped:
/// after that the pid may name another process's group.
#[derive(Debug)]
struct SystemChild {
    program: String,
    child: std::process::Child,
    ended: Option<fn(u32)>,
    kill_tree: Option<fn(u32)>,
}

impl SystemChild {
    /// Tells the `ended` hook, the first time only, and forgets the child's group.
    fn reaped(&mut self) {
        self.kill_tree = None;
        if let Some(ended) = self.ended.take() {
            ended(self.child.id());
        }
    }

    fn wait_error(&self, e: &std::io::Error) -> Error {
        start_error(&self.program, &e.to_string())
    }
}

impl Child for SystemChild {
    fn id(&self) -> u32 {
        self.child.id()
    }

    fn wait(&mut self) -> Result<i32> {
        let status = self.child.wait().map_err(|e| self.wait_error(&e))?;
        self.reaped();
        Ok(status.code().unwrap_or(-1))
    }

    fn try_wait(&mut self) -> Result<Option<i32>> {
        let status = self.child.try_wait().map_err(|e| self.wait_error(&e))?;
        if status.is_some() {
            self.reaped();
        }
        Ok(status.map(|status| status.code().unwrap_or(-1)))
    }

    fn kill(&mut self) -> Result<()> {
        // Not yet reaped, the child still holds its pid, so its group is still its own.
        if let Some(kill_tree) = self.kill_tree {
            kill_tree(self.child.id());
        }
        self.child.kill().map_err(|e| {
            Error::new(Stage::Run, format!("could not stop {}: {e}", self.program))
                .with_fix("stop it from the system's process list")
        })?;
        // A child the hooks watch is reaped here, so `ended` is told it is gone.
        if self.ended.is_some() {
            self.child.wait().map_err(|e| self.wait_error(&e))?;
            self.reaped();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "process_test.rs"]
mod tests;
