//! The page console against the fixture Console (`fixtures/`) in the installed Chrome, opt-in:
//! it runs only with `DROIDLESS_TEST_BROWSER=1`. The pages are opened as `file://` URLs; the
//! loopback server answers only the read's `fetch`, its CORS preflight first, with the headers a
//! file page's null origin needs. Nothing reaches Google.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use droidless_browser::{Browser, BrowserPage, LaunchOptions, Page, find_browser};
use droidless_core::{
    Child, Command, DevtoolsPipe, Env, Output, ProcessHooks, ProcessRunner, Result, Secret,
    Sleeper, SystemClock, SystemProcessRunner, ThreadSleeper,
};
use droidless_testkit::LoopbackServer;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::{Host, Rpc};

/// The pid of the browser droidless started, which leads its process group.
static LEADER: AtomicU32 = AtomicU32::new(0);

const SAVED_NOTICE: Control = Control {
    name: "saved notice",
    selectors: &["[role=status]"],
};

/// Its first selector matches nothing, so `present` reports the fallback.
const WEBSITE: Control = Control {
    name: "privacy policy field",
    selectors: &[
        r#"input[formcontrolname="privacyPolicyUrl"]"#,
        r#"input[formcontrolname="websiteUrl"]"#,
    ],
};

const PASSWORD: Control = Control {
    name: "password field",
    selectors: &[r#"input[formcontrolname="password"]"#],
};

const CONSENT: Control = Control {
    name: "consent checkbox",
    selectors: &[r#"[formcontrolname="consent"]"#],
};

const REPORT: Control = Control {
    name: "report link",
    selectors: &[r#"[debug-id="download-report"]"#],
};

const SAVE: Control = Control {
    name: "Save button",
    selectors: &[r#"[debug-id="save-button"]"#],
};

const DONE: Control = Control {
    name: "Done button",
    selectors: &[r#"[debug-id="done-button"]"#],
};

/// The real runner as droidless's own: the browser in a session and process group of its own,
/// killed with its group. Chrome's own traffic is turned off (pre-flight 25).
#[derive(Debug)]
struct Quiet(SystemProcessRunner);

impl Quiet {
    fn new(env: Env) -> Self {
        Self(SystemProcessRunner::new(env).with_hooks(ProcessHooks {
            pre_spawn: droidless_sys::unix::own_session,
            kill_tree: droidless_sys::unix::kill_group,
            started: |pid| LEADER.store(pid, Ordering::SeqCst),
            ended: |_| {},
        }))
    }
}

impl ProcessRunner for Quiet {
    fn run(&self, command: &Command) -> Result<Output> {
        self.0.run(command)
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        self.0.spawn(command)
    }

    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        let quiet = command
            .clone()
            .arg("--disable-background-networking")
            .arg("--disable-component-update")
            .arg("--use-mock-keychain");
        self.0.spawn_with_devtools_pipe(&quiet)
    }
}

/// `file://` and the fixture directory, ending in `/`.
fn fixtures() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    format!("file://{}/", dir.display()).replace(' ', "%20")
}

/// The answers to one read from a file page: the CORS preflight, then the call.
fn answer_one_read(server: &LoopbackServer) {
    let cors = [
        ("Access-Control-Allow-Origin", "null"),
        ("Access-Control-Allow-Credentials", "true"),
    ];
    server.then(
        204,
        &[
            cors[0],
            cors[1],
            ("Access-Control-Allow-Methods", "GET, POST"),
            ("Access-Control-Allow-Headers", "content-type"),
            ("Access-Control-Allow-Private-Network", "true"),
        ],
        b"",
    );
    server.then(
        200,
        &[cors[0], cors[1], ("Content-Type", "application/json")],
        br#"[["2222222222222222222","io.example.app"]]"#,
    );
}

/// What one fixture form gave: the read's body, the fallback index, the downloaded file, the
/// saved notices on the page once each of two saves in a row was waited for, and the address
/// Done landed on.
struct Run {
    body: serde_json::Value,
    fallback: Option<usize>,
    download: PathBuf,
    notices: [serde_json::Value; 2],
    landed: String,
}

/// How many saved notices the page shows.
fn notices(console: &mut PageConsole<BrowserPage>) -> serde_json::Value {
    console
        .page
        .evaluate("document.querySelectorAll('[role=status]').length")
        .unwrap()
}

/// Drives one fixture form through every step of the console.
fn run_form(
    console: &mut PageConsole<BrowserPage>,
    server: &LoopbackServer,
    form: &str,
    downloads: &Path,
) -> Run {
    console.open(form).unwrap();
    answer_one_read(server);
    let body = console
        .read(&Rpc {
            host: Host::Apps,
            method: "POST",
            path: "v1/developers/1111111111111111111/apps:list".to_owned(),
            body: Some(json!([1])),
        })
        .unwrap();
    let fallback = console.present(&WEBSITE).unwrap();
    console
        .fill(&WEBSITE, "https://example.com/privacy")
        .unwrap();
    console
        .fill_secret(&PASSWORD, &Secret::from("fixture-pass".to_owned()))
        .unwrap();
    console.set_checked(&CONSENT, true).unwrap();
    // Already on: a second click would turn it off, and Save would send `consent=false`.
    console.set_checked(&CONSENT, true).unwrap();
    let download = console.download(&REPORT, downloads).unwrap();
    console.press(&SAVE).unwrap();
    console.wait_saved().unwrap();
    let first = notices(console);
    // The first save's notice is still showing: the second wait must hold out for its own.
    console.fill(&WEBSITE, "https://example.com/terms").unwrap();
    console.press(&SAVE).unwrap();
    console.wait_saved().unwrap();
    let second = notices(console);
    console.press(&DONE).unwrap();
    console.wait_saved().unwrap();
    let landed = console.page.url().unwrap();
    Run {
        body,
        fallback,
        download,
        notices: [first, second],
        landed,
    }
}

/// The lines of `ps` for processes of the group `leader` leads, or whose command names `profile`.
fn survivors(runner: &Quiet, leader: u32, profile: &Path) -> Vec<String> {
    let listed = runner
        .run(&Command::new("ps").arg("-axo").arg("pgid=,pid=,command="))
        .unwrap();
    let profile = profile.display().to_string();
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|line| {
            line.split_whitespace().next() == Some(leader.to_string().as_str())
                || line.contains(&profile)
        })
        .map(str::to_owned)
        .collect()
}

#[test]
#[ignore = "runs the installed Chrome on fixture pages; CI's browser job sets DROIDLESS_TEST_BROWSER=1"]
fn fills_saves_and_downloads_when_the_fixture_console_runs_in_a_real_browser() {
    // Arrange
    let env = Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_BROWSER"), Some("1"));
    let runner = Quiet::new(env.clone());
    let path = find_browser(&env).unwrap();
    let profile = TempDir::new().unwrap();
    let downloads = TempDir::new().unwrap();
    let server = LoopbackServer::start().unwrap();
    let clock: Arc<dyn droidless_core::Clock> = Arc::new(SystemClock);
    let sleeper: Arc<dyn Sleeper> = Arc::new(ThreadSleeper);
    let browser = Browser::launch(
        &runner,
        &path,
        &LaunchOptions {
            profile: profile.path().to_path_buf(),
            headless: true,
            url: "about:blank".to_owned(),
        },
        Arc::clone(&clock),
        Arc::clone(&sleeper),
    )
    .unwrap();
    let page = browser.into_page().unwrap();
    let mut console = PageConsole::new(
        page,
        "1111111111111111111".to_owned(),
        SAVED_NOTICE,
        clock,
        Arc::clone(&sleeper),
    )
    .at_fixtures(fixtures(), server.endpoint());
    let leader = LEADER.load(Ordering::SeqCst);
    // Act
    let english = run_form(
        &mut console,
        &server,
        "form.html",
        &downloads.path().join("en"),
    );
    let portuguese = run_form(
        &mut console,
        &server,
        "form-pt.html",
        &downloads.path().join("pt"),
    );
    let group_while_open = survivors(&runner, leader, profile.path());
    console.close().unwrap();
    let mut left = survivors(&runner, leader, profile.path());
    for _ in 0..50 {
        if left.is_empty() && !droidless_sys::unix::group_has_a_process(leader) {
            break;
        }
        sleeper.sleep(Duration::from_millis(100));
        left = survivors(&runner, leader, profile.path());
    }
    // Assert
    for (run, lang) in [(&english, "en"), (&portuguese, "pt-BR")] {
        assert_eq!(run.body, json!([["2222222222222222222", "io.example.app"]]));
        assert_eq!(run.fallback, Some(1));
        assert_eq!(run.notices, [json!(1), json!(2)]);
        assert_eq!(run.download.file_name().unwrap(), "report.csv");
        assert_eq!(
            std::fs::read_to_string(&run.download).unwrap(),
            "package,installs\nio.example,1\n"
        );
        let (page, sent) = run.landed.split_once('#').unwrap();
        assert!(page.ends_with("/fixtures/saved.html"), "{page}");
        assert_eq!(
            sent,
            format!(
                "websiteUrl=https%3A%2F%2Fexample.com%2Fterms&consent=true&password=12&lang={lang}"
            )
        );
    }
    let received = server.received();
    let methods: Vec<&str> = received.iter().map(|r| r.method.as_str()).collect();
    assert_eq!(methods, ["OPTIONS", "POST", "OPTIONS", "POST"]);
    let read = &received[1];
    assert_eq!(read.target, "/v1/developers/1111111111111111111/apps:list");
    assert_eq!(
        read.header("content-type"),
        Some("application/json+protobuf")
    );
    assert_eq!(read.body, b"[1]");
    assert!(
        group_while_open.len() > 1,
        "the browser's helpers are not in its group: {group_while_open:?}"
    );
    assert!(left.is_empty(), "left after close: {left:?}");
    assert!(!droidless_sys::unix::group_has_a_process(leader));
}
