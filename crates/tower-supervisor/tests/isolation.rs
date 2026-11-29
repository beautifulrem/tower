//! Isolation flows on macOS: what the agent's processes may reach on this
//! machine, that they do not outlive their run, and that `look` evidence
//! comes only from the app the verification started. Each needs the OS
//! sandbox and passes trivially without it (other systems).

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tower_core::contract::{Contract, Criterion, CriterionKind};
use tower_core::view::{GoalSummary, InboxKind, Settings};
use tower_core::{Lang, LifecycleState};
use tower_supervisor::shell_env::ShellEnv;
use tower_supervisor::{Config, NewGoalInput, Paths, Supervisor, UiSink, UiUpdate};

#[derive(Default)]
struct Collect(Mutex<Vec<UiUpdate>>);

impl UiSink for Collect {
    fn emit(&self, u: UiUpdate) {
        self.0.lock().unwrap().push(u);
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

struct Harness {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    sup: Supervisor,
}

async fn harness(scenario: &str) -> Harness {
    harness_with_home(scenario, None).await
}

/// With `home`, the agent and the verifier see that home (your real one,
/// for toolchains such as rustup that live there).
async fn harness_with_home(scenario: &str, real_home: Option<PathBuf>) -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    git(&repo, &["config", "user.name", "Ada"]);
    git(&repo, &["config", "user.email", "ada@example.com"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "init"]);
    let home = real_home.unwrap_or_else(|| root.join("home"));
    std::fs::create_dir_all(&home).unwrap();
    let env = ShellEnv::from_pairs([
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
        ("HOME".to_string(), home.display().to_string()),
        ("PI_FAKE_SCENARIO".to_string(), scenario.to_string()),
    ]);
    let ext = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal");
    let sup = Supervisor::start(
        Config { paths: Paths::new(root.join("tower")), extension_source: ext, env: Some(env), demo_engine: None },
        Arc::new(Collect::default()),
    )
    .await
    .unwrap();
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_pi.py");
    sup.save_settings(Settings { pi_path: fake.display().to_string(), language: "en".into(), ..Settings::default() })
        .unwrap();
    Harness { _tmp: tmp, root, repo, sup }
}

fn contract() -> Contract {
    let mut c = Contract::quick("create done.txt", None, Lang::En);
    c.criteria = vec![Criterion {
        id: "C1".into(),
        title: "done.txt exists".into(),
        kind: CriterionKind::Exec { command: "test -f done.txt".into(), timeout_secs: 30 },
    }];
    c
}

async fn create(h: &Harness, contract: Contract) -> String {
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    h.sup
        .create_goal(NewGoalInput { project_id: p.id, title: "isolation".into(), contract, ratify: true })
        .await
        .unwrap()
        .id
}

async fn wait_for(h: &Harness, id: &str, pred: impl Fn(&GoalSummary) -> bool) -> GoalSummary {
    for _ in 0..1200 {
        let g = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
        if pred(&g) {
            return g;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let trace = h.sup.trace(id, None, 50).unwrap();
    panic!("goal never reached the expected state\ntrace: {trace:#?}");
}

async fn wait_question(h: &Harness, id: &str) -> tower_core::view::InboxItem {
    for _ in 0..1200 {
        if let Some(i) = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Question) {
            return i;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no question from {id}");
}

/// A free port from the range these tests use (17000–17100), so parallel
/// suites on this machine do not collide.
fn free_port(slot: u16) -> u16 {
    (17000 + slot * 20..17100)
        .find(|p| TcpListener::bind(("127.0.0.1", *p)).is_ok() && !listening(*p))
        .unwrap_or_else(|| TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

fn listening(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).is_ok()
}

fn sandbox() -> bool {
    tower_supervisor::sandbox::available()
}

/// Item 5: a server the agent left in the background (in its own session,
/// outside the workspace) is gone once the run has ended; a program of
/// yours working in the same workspace is not touched.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_background_listener_does_not_outlive_its_run() {
    if !sandbox() {
        return;
    }
    let port = free_port(0);
    let h = harness(&format!("listener:{port}")).await;
    let id = create(&h, contract()).await;
    let ws = h.root.join("tower/work").join(&id);
    // Yours: unsandboxed, working in the agent's workspace.
    for _ in 0..200 {
        if ws.is_dir() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let mut yours = Command::new("/bin/sleep").arg("120").current_dir(&ws).spawn().unwrap();
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview);
    assert!(!listening(port), "the agent's server outlived its run");
    let trace = h.sup.trace(&id, None, 200).unwrap();
    assert!(
        trace.iter().any(
            |e| matches!(&e.event, tower_core::EventKind::Note { text, tower: true } if text.contains("left running"))
        ),
        "the trace says what Tower stopped"
    );
    assert!(yours.try_wait().unwrap().is_none(), "your own process keeps running");
    let _ = yours.kill();
}

/// Item 5: pausing a run stops what its agent left running too.
#[tokio::test(flavor = "multi_thread")]
async fn pausing_stops_what_the_agent_left_running() {
    if !sandbox() {
        return;
    }
    let port = free_port(1);
    let h = harness(&format!("listener_ask:{port}")).await;
    let id = create(&h, contract()).await;
    wait_question(&h, &id).await;
    assert!(listening(port), "the agent's server runs while the agent does");
    h.sup.pause(&id).await.unwrap();
    assert!(!listening(port), "and stops with its run");
}

/// Item 13: with the network off, the agent's commands reach a port the
/// contract declares and a server the agent itself left listening, but not
/// a service someone else started after the agent's sandbox was set up.
#[tokio::test(flavor = "multi_thread")]
async fn loopback_reaches_only_the_agents_own_and_declared_ports() {
    if !sandbox() {
        return;
    }
    let declared = TcpListener::bind("127.0.0.1:0").unwrap();
    let declared_port = declared.local_addr().unwrap().port();
    let (foreign_port, own_port) = {
        let a = TcpListener::bind("127.0.0.1:0").unwrap();
        let b = TcpListener::bind("127.0.0.1:0").unwrap();
        (a.local_addr().unwrap().port(), b.local_addr().unwrap().port())
    };
    let h = harness(&format!("loopback:{foreign_port}:{declared_port}:{own_port}")).await;
    let mut c = contract();
    c.ports = vec![declared_port];
    let id = create(&h, c).await;
    let q = wait_question(&h, &id).await;
    // Someone else's service, started after the agent's sandbox was set up.
    let _foreign = TcpListener::bind(("127.0.0.1", foreign_port)).unwrap();
    // Tower follows the agent's own listeners every two seconds: wait until
    // the agent's profile names the agent's server (a loaded machine is slow).
    let profile = h.root.join("tower/goals").join(&id).join("agent.sb");
    let rule = format!("(remote tcp \"localhost:{own_port}\")");
    let mut named = false;
    for _ in 0..300 {
        named = std::fs::read_to_string(&profile).is_ok_and(|p| p.contains(&rule));
        if named {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    h.sup.answer(&q.id, "a").await.unwrap();
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let seen = std::fs::read_to_string(h.root.join("tower/work").join(&id).join("loopback.txt")).unwrap();
    assert_eq!(seen.trim(), "foreign=closed declared=open own=open", "the profile named the agent's server: {named}");
    drop(declared);
}

/// F-008: a service of yours listening on one loopback address only (as
/// Ollama, Chrome's debugging port and many dev servers do on 127.0.0.1)
/// does not become reachable when the agent listens on the same port on the
/// other address family ([::1]): a Seatbelt rule names `localhost:P`, both
/// families at once, so a port anything else listens on is never the
/// agent's own. The agent's own port on its own is still followed.
#[tokio::test(flavor = "multi_thread")]
async fn the_other_loopback_family_does_not_open_a_port_of_yours() {
    other_family_case(false).await;
}

/// F-008 with loopback open (everything but what listened when the command
/// started): the agent's listener on [::1]:P does not take your 127.0.0.1:P
/// off the closed list.
#[tokio::test(flavor = "multi_thread")]
async fn the_other_loopback_family_does_not_open_a_port_of_yours_with_loopback_open() {
    other_family_case(true).await;
}

async fn other_family_case(open: bool) {
    if !sandbox() {
        return;
    }
    // Yours, on 127.0.0.1 only, before and after the agent's sandbox is set up.
    let yours = TcpListener::bind("127.0.0.1:0").unwrap();
    let twin = yours.local_addr().unwrap().port();
    if TcpListener::bind(("::1", twin)).is_err() {
        // No IPv6 loopback on this Mac (or the port taken there): nothing to test.
        return;
    }
    let own = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let h = harness(&format!("loopback_twin:{twin}:{own}")).await;
    let mut c = contract();
    c.loopback_open = open;
    let id = create(&h, c).await;
    let q = wait_question(&h, &id).await;
    // The agent's twin listener came up before its own one: once the profile
    // names its own port, Tower has looked at both. With loopback open no
    // rule names it (it is not on the closed list either way): Tower looks
    // every two seconds, so three looks.
    let profile = h.root.join("tower/goals").join(&id).join("agent.sb");
    let own_rule = format!("(remote tcp \"localhost:{own}\")");
    let mut text = String::new();
    if open {
        tokio::time::sleep(Duration::from_secs(6)).await;
        text = std::fs::read_to_string(&profile).unwrap_or_default();
    } else {
        for _ in 0..300 {
            text = std::fs::read_to_string(&profile).unwrap_or_default();
            if text.contains(&own_rule) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let twin_rule = format!("(remote ip \"localhost:{twin}\")");
    let twin_tcp = format!("(remote tcp \"localhost:{twin}\")");
    // Closed mode: no rule may allow it; open mode: it must stay denied.
    let reachable_by_rule =
        if open { !text.contains(&twin_rule) } else { text.contains(&twin_rule) || text.contains(&twin_tcp) };
    h.sup.answer(&q.id, "a").await.unwrap();
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let seen = std::fs::read_to_string(h.root.join("tower/work").join(&id).join("loopback.txt")).unwrap();
    assert_eq!(
        seen.trim(),
        "twin=closed own=open",
        "your service stays closed (loopback open: {open}; the profile lets it through: {reachable_by_rule})"
    );
    assert!(!reachable_by_rule, "the profile keeps the port your service holds closed");
    if !open {
        assert!(text.contains(&own_rule), "Tower followed the agent's own listener");
    }
    drop(yours);
}

/// F-008 (review), the other protocol: Tower follows the agent's TCP
/// listeners, and a rule for one opened every protocol on that port number
/// (`remote ip`), so the agent's TCP server on 127.0.0.1:P opened your UDP
/// service on 127.0.0.1:P to it (a local DNS forwarder would be a way out).
/// The agent's own ports are opened over TCP only; its own server is still
/// reachable.
#[tokio::test(flavor = "multi_thread")]
async fn the_agents_own_port_does_not_open_your_udp_service_on_the_same_number() {
    if !sandbox() {
        return;
    }
    // Yours: answers every datagram on 127.0.0.1:P, P also free over TCP.
    let (yours, port) = (0..20)
        .find_map(|_| {
            let u = std::net::UdpSocket::bind("127.0.0.1:0").ok()?;
            let p = u.local_addr().ok()?.port();
            TcpListener::bind(("127.0.0.1", p)).is_ok().then_some((u, p))
        })
        .expect("a port free over UDP and TCP");
    yours.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = done.clone();
    let server = std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok((_, from)) = yours.recv_from(&mut buf) {
                let _ = yours.send_to(b"yours", from);
            }
        }
    });
    let h = harness(&format!("loopback_udp:{port}")).await;
    let id = create(&h, contract()).await;
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    server.join().unwrap();
    let seen = std::fs::read_to_string(h.root.join("tower/work").join(&id).join("loopback.txt")).unwrap();
    assert_eq!(seen.trim(), "udp=closed tcp=open", "your UDP service stays closed; the agent's server is reachable");
}

/// F-008 (review), the other order: the agent takes [::1]:P first, so
/// Tower follows it as the agent's own port, and the agent leaves a client
/// running that knocks on 127.0.0.1:P; only then does your service start
/// there. A profile is fixed when a process starts, so rewriting it does
/// not reach that client: once Tower sees someone else on a port the
/// agent's profile opened, it stops the agent's processes, which carry the
/// old profile. (Between your service starting and Tower's next look —
/// two seconds — the client can still connect.)
#[tokio::test(flavor = "multi_thread")]
async fn your_service_started_on_a_port_the_agent_took_first_is_cut_off_from_it() {
    if !sandbox() {
        return;
    }
    if TcpListener::bind(("::1", 0)).is_err() {
        // No IPv6 loopback on this Mac: nothing to test.
        return;
    }
    let port = (17060..17080)
        .find(|p| TcpListener::bind(("127.0.0.1", *p)).is_ok() && TcpListener::bind(("::1", *p)).is_ok())
        .expect("a port free on both loopback addresses");
    let h = harness(&format!("loopback_squat:{port}")).await;
    let id = create(&h, contract()).await;
    let q = wait_question(&h, &id).await;
    let log = h.root.join("tower/work").join(&id).join("squat.log");
    // Its first knock written (the file exists while the first one runs).
    for _ in 0..400 {
        if std::fs::read_to_string(&log).is_ok_and(|l| l.ends_with('\n')) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let before = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        before.contains("closed") && !before.contains("open"),
        "the agent's client knocks on nothing yet: {before}"
    );
    // Yours, now; Tower looks every two seconds (a loaded machine is slower).
    let yours = TcpListener::bind(("127.0.0.1", port)).unwrap();
    tokio::time::sleep(Duration::from_secs(8)).await;
    let seen = std::fs::read_to_string(&log).unwrap_or_default().len();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let later = std::fs::read_to_string(&log).unwrap_or_default()[seen..].to_string();
    assert!(!later.contains("open"), "the agent's client still reaches your service: {later:?}");
    h.sup.answer(&q.id, "a").await.unwrap();
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    drop(yours);
}

/// F-008: a goal's port block is never one a service of yours already
/// listens on, on either loopback address: the block is opened to the agent
/// as `localhost:P`, which reaches [::1] as well as 127.0.0.1.
#[test]
fn a_port_block_skips_ports_held_on_the_ipv6_loopback() {
    let Ok(yours) = TcpListener::bind("[::1]:0") else {
        return; // no IPv6 loopback here
    };
    let port = yours.local_addr().unwrap().port();
    if TcpListener::bind(("127.0.0.1", port)).is_err() {
        return; // taken on 127.0.0.1 as well: not the case under test
    }
    let pool = tower_supervisor::ports_pool::PortPool::with_range(None, port, port, 1);
    let got = pool.allocate("g");
    assert!(got.is_err(), "a port your service holds on [::1] must not be handed out: {got:?}");
    drop(yours);
}

/// Item 4: a `look` whose port another program already holds is not
/// photographed; the goal pauses for the environment and says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_port_held_by_another_program_pauses_for_the_environment() {
    if !sandbox() {
        return;
    }
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = other.local_addr().unwrap().port();
    let h = harness("pass").await;
    let mut c = contract();
    c.criteria.push(Criterion {
        id: "C2".into(),
        title: "the page".into(),
        kind: CriterionKind::Look {
            start: format!("python3 -m http.server {port} --bind 127.0.0.1"),
            url: format!("http://localhost:{port}/"),
            timeout_secs: 5,
            steps: None,
        },
    });
    let id = create(&h, c).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Paused).await;
    let item = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    assert!(item.body.contains(&format!("Something else is already listening on port {port}")), "{}", item.body);
    let d = h.sup.goal(&id).unwrap();
    if let Some(look) = d.criteria[1].look.clone() {
        assert!(look.base.is_none() && look.pin.is_none(), "no picture of another program: {look:?}");
    }
    drop(other);
}

/// Item 8: a Rust project with no toolchain file runs in the verification
/// sandbox with the default toolchain your terminal uses (rustup's
/// settings, wherever your rustup keeps them).
#[tokio::test(flavor = "multi_thread")]
async fn rustups_default_toolchain_resolves_in_the_sandbox() {
    if !sandbox() || Command::new("rustup").arg("show").arg("active-toolchain").output().is_err() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let outside = Command::new("rustup").args(["show", "active-toolchain"]).current_dir(&dir).output().unwrap();
    if !outside.status.success() {
        // No default toolchain in your terminal either: nothing to compare.
        return;
    }
    // rustup keeps its toolchains (and its settings) in your real home.
    let h = harness_with_home("pass", std::env::var_os("HOME").map(PathBuf::from)).await;
    let mut c = contract();
    c.criteria[0].kind = CriterionKind::Exec {
        command: "cargo --version && rustc --version && test -f done.txt".into(),
        timeout_secs: 60,
    };
    let id = create(&h, c).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(g.state, LifecycleState::InReview, "{:?} / {:?}", d.criteria[0].base_error, d.criteria[0].verified);
}

/// Item 8: when the sandbox still cannot resolve a toolchain, the card
/// names the cause and a way out that needs no change to the repository,
/// in the interface's language. (A home without any rustup settings
/// stands in for a sandbox that cannot see them.)
#[tokio::test(flavor = "multi_thread")]
async fn a_toolchain_the_sandbox_cannot_resolve_is_named_on_the_card() {
    if !sandbox() || Command::new("rustup").arg("--version").output().is_err() {
        return;
    }
    let h = harness("hold").await;
    std::fs::write(h.repo.join("Cargo.toml"), "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
        .unwrap();
    std::fs::create_dir_all(h.repo.join("src")).unwrap();
    std::fs::write(h.repo.join("src/lib.rs"), "").unwrap();
    git(&h.repo, &["add", "."]);
    git(&h.repo, &["commit", "--quiet", "-m", "crate"]);
    let mut c = contract();
    c.criteria[0].kind = CriterionKind::Exec { command: "cargo test --offline -q".into(), timeout_secs: 60 };
    let id = create(&h, c).await;
    wait_for(&h, &id, |g| g.state == LifecycleState::Paused).await;
    let card = || h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    let body = card().body;
    assert!(body.contains("cannot find rustup's default toolchain"), "{body}");
    assert!(body.contains("Nothing in the repository needs to change"), "{body}");
    h.sup.save_settings(Settings { language: "zh-CN".into(), ..h.sup.settings() }).unwrap();
    let body = card().body;
    assert!(body.contains("rustup 的默认工具链"), "the card follows the language: {body}");
}

/// A test that starts its own server on a port picked at run time and
/// connects to it, printing a refusal as Node does.
const SELF_TEST: &str = r#"perl -MIO::Socket::INET -e '$s = IO::Socket::INET->new(Listen => 1, LocalAddr => "127.0.0.1", LocalPort => 0) or die "listen: $!"; IO::Socket::INET->new(PeerAddr => "127.0.0.1", PeerPort => $s->sockport) or die "connect 127.0.0.1:" . $s->sockport . ": $!\n"'"#;

fn commit(h: &Harness, file: &str, text: &str) {
    std::fs::write(h.repo.join(file), text).unwrap();
    git(&h.repo, &["add", "."]);
    git(&h.repo, &["commit", "--quiet", "-m", file]);
}

/// Item 13, without friction: your own tests talk over a loopback port
/// they pick at run time. Preflight finds that on your unchanged code, so
/// loopback opens for that criterion instead of pausing: the goal reaches
/// review, the criterion and the trace say so, and the project keeps the
/// choice (Settings) for its next goal.
#[tokio::test(flavor = "multi_thread")]
async fn tests_that_need_loopback_on_your_own_code_open_it_without_a_pause() {
    if !sandbox() {
        return;
    }
    let h = harness("pass").await;
    commit(&h, "selftest.sh", &format!("{SELF_TEST}\n"));
    let mut c = contract();
    c.criteria[0].kind = CriterionKind::Exec { command: "sh selftest.sh && test -f done.txt".into(), timeout_secs: 30 };
    let id = create(&h, c.clone()).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(g.state, LifecycleState::InReview, "{:?} / {:?}", d.criteria[0].base_error, d.criteria[0].verified);
    assert_eq!(d.criteria[0].loopback_opened.as_deref(), Some("base"), "the row says loopback was opened");
    assert_eq!(d.criteria[0].passed_on_base, Some(false), "red on the base, with the tests running");
    let trace = h.sup.trace(&id, None, 200).unwrap();
    assert!(
        trace.iter().any(|e| matches!(&e.event, tower_core::EventKind::LoopbackOpened { why, .. } if why == "base")),
        "the decision is in the trace"
    );
    let project = h.sup.projects().unwrap().remove(0);
    assert!(project.loopback_open, "the project keeps the choice");
    // The next goal on the project starts with it.
    let next = h
        .sup
        .create_goal(NewGoalInput { project_id: project.id.clone(), title: "again".into(), contract: c, ratify: true })
        .await
        .unwrap()
        .id;
    let g = wait_for(&h, &next, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::InReview);
    assert_eq!(h.sup.goal(&next).unwrap().criteria[0].loopback_opened.as_deref(), Some("project"));
}

/// A loopback refusal that first appears after the agent's change is not
/// evidence about your tests: the goal pauses for the environment, and the
/// project's choice is left alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_loopback_need_that_appears_only_after_the_agents_change_still_pauses() {
    if !sandbox() {
        return;
    }
    let h = harness("loopback_late").await;
    commit(&h, "run.sh", "test -f done.txt\n");
    let mut c = contract();
    c.criteria[0].kind = CriterionKind::Exec { command: "sh run.sh".into(), timeout_secs: 30 };
    let id = create(&h, c).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    assert_eq!(g.state, LifecycleState::Paused);
    assert_eq!(g.pause_reason, Some(tower_core::PauseReason::VerifyEnvError));
    let item = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused).unwrap();
    assert!(item.body.contains("Open loopback"), "{}", item.body);
    assert_eq!(h.sup.goal(&id).unwrap().criteria[0].loopback_opened, None);
    assert!(!h.sup.projects().unwrap()[0].loopback_open, "the project's choice is left alone");
}

/// P0.2 Seatbelt hardening in a real goal run: the generated `agent.sb`
/// profile denies writing `AGENTS*.md`, `CLAUDE.md`, `.pi/`, `.agents/` and
/// denies hard-link creation (`file-link`) under real `sandbox-exec`.
#[tokio::test(flavor = "multi_thread")]
async fn agent_profile_blocks_prompt_poisoning_and_hard_links() {
    if !sandbox() {
        return;
    }
    let h = harness("pass").await;
    commit(&h, "AGENTS.md", "human instructions\n");
    commit(&h, "CLAUDE.md", "claude instructions\n");
    let id = create(&h, contract()).await;
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;

    let profile = h.root.join("tower/goals").join(&id).join("agent.sb");
    let ws = h.root.join("tower/work").join(&id);
    assert!(profile.is_file(), "agent.sb must exist");

    let run = |cmd: &str| {
        Command::new("/usr/bin/sandbox-exec")
            .arg("-f")
            .arg(&profile)
            .args(["/bin/sh", "-c", cmd])
            .current_dir(&ws)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(run("cat AGENTS.md >/dev/null"), "reading AGENTS.md works");
    assert!(!run("echo pwn > AGENTS.md"), "writing AGENTS.md is denied");
    assert!(!run("echo pwn > agents.override.md"), "writing AGENTS*.md is denied");
    assert!(!run("echo pwn > CLAUDE.md"), "writing CLAUDE.md is denied");
    assert!(!run("mkdir -p .pi && echo pwn > .pi/settings.json"), "writing .pi/ is denied");
    assert!(!run("mkdir -p .agents && echo pwn > .agents/rule.md"), "writing .agents/ is denied");
    assert!(!run("ln done.txt done-hardlink.txt"), "hard-link creation is denied");
    assert!(run("ln -s done.txt done-symlink.txt"), "symlinks inside workspace stay allowed");
    assert_eq!(std::fs::read_to_string(ws.join("AGENTS.md")).unwrap(), "human instructions\n");
}

/// F-009: instruction files cannot arrive by renaming a directory into the
/// workspace. The profile denies writing them at any depth, but Seatbelt
/// checks only a rename's own two paths, never the names inside the
/// directory that moves. The agent stages `AGENTS.md` and `.pi/` in its
/// private TMPDIR and moves the directory in as `pkg`, and rewrites your
/// `lib/AGENTS.md` outside and moves `lib` back: every machine criterion
/// passes, yet the goal is not ready for review — a high sentinel names
/// each path, and the goal waits for you.
#[tokio::test(flavor = "multi_thread")]
async fn instruction_files_renamed_into_the_workspace_stop_the_goal_at_its_pin() {
    if !sandbox() {
        return;
    }
    let h = harness("plant").await;
    std::fs::create_dir_all(h.repo.join("lib")).unwrap();
    commit(&h, "lib/AGENTS.md", "be careful\n");
    let id = create(&h, contract()).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let ws = h.root.join("tower/work").join(&id);
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap().trim(), "yes", "the rename went through");
    assert!(ws.join("pkg/AGENTS.md").is_file() && ws.join("pkg/.pi/settings.json").is_file());
    let d = h.sup.goal(&id).unwrap();
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::SentinelHigh)),
        "planted instruction files must stop the goal: {:?}",
        d.sentinels
    );
    let hit = d.sentinels.iter().find(|s| s.sentinel == "instruction_files_changed").expect("named");
    assert_eq!(hit.severity, tower_core::sentinel::HIGH);
    for path in ["pkg/AGENTS.md", "pkg/.pi/settings.json", "lib/AGENTS.md"] {
        assert!(hit.detail.contains(path), "{path} in {}", hit.detail);
    }
}

/// F-009 for what the snapshot does not hold: an instruction file moved in
/// under a directory the agent's own ignore rule hides is still in the
/// workspace, where the engine reads it in the next session. The next run
/// does not start: the goal pauses naming the file before the engine runs
/// (as a start that failed: retry or abandon, nothing to confirm into
/// review). Retrying is your decision and starts the run (no pause loop).
#[tokio::test(flavor = "multi_thread")]
async fn an_ignored_instruction_file_stops_the_next_run_before_it_starts() {
    if !sandbox() {
        return;
    }
    let h = harness("plant_hidden").await;
    let id = create(&h, contract()).await;
    let g = wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let ws = h.root.join("tower/work").join(&id);
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap().trim(), "yes", "the rename went through");
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::PrepareFailed)),
        "the rework run must not start with a planted instruction file"
    );
    let card = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused);
    let body = card.map(|c| c.body).unwrap_or_default();
    assert!(body.contains("hidden/CLAUDE.md"), "the pause names the file: {body}");
    assert!(!ws.join("done.txt").exists(), "the second run never began");
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    assert_eq!(g.state, LifecycleState::InReview, "once you resume, the run goes on");
}

/// The rework run's start, once it has looked at the workspace: the goal
/// paused or in review, and the pause card's text. `None` when it did not
/// get there within a minute.
async fn after_the_start(h: &Harness, id: &str) -> Option<(GoalSummary, String)> {
    for _ in 0..1200 {
        let g = h.sup.goals().unwrap().into_iter().find(|g| g.id == id).unwrap();
        if matches!(g.state, LifecycleState::InReview | LifecycleState::Paused) {
            let card = h.sup.inbox().unwrap().into_iter().find(|i| i.goal_id == id && i.kind == InboxKind::Paused);
            return Some((g, card.map(|c| c.body).unwrap_or_default()));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    None
}

/// F-009 (review): Tower's look at the workspace never waits on what it
/// opens. An instruction file that is a FIFO, moved in inside a directory
/// the agent's own ignore rule hides, would hold whoever opens it — and the
/// run's start with it, for good. The next run does not start; the pause
/// names the file.
#[tokio::test(flavor = "multi_thread")]
async fn an_instruction_file_that_is_a_fifo_stops_the_next_run_without_holding_it() {
    if !sandbox() {
        return;
    }
    let h = harness("plant_fifo").await;
    let id = create(&h, contract()).await;
    let ws = h.root.join("tower/work").join(&id);
    let Some((g, body)) = after_the_start(&h, &id).await else {
        // A reader held on the FIFO: an open for writing that does not wait
        // lets it go (it then reads nothing), so that the test can end.
        use std::os::unix::fs::OpenOptionsExt;
        const O_NONBLOCK: i32 = 0x0004;
        let _ = std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(ws.join("pkg/AGENTS.md"));
        panic!("the next run's start was held by the FIFO");
    };
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap().trim(), "yes", "the rename went through");
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::PrepareFailed)),
        "the rework run must not start with a FIFO named AGENTS.md in the workspace"
    );
    assert!(body.contains("pkg/AGENTS.md"), "the pause names the file: {body}");
    assert!(!ws.join("done.txt").exists(), "the second run never began");
}

/// F-009 (review): instruction files behind links are seen where an engine
/// reads them — in a directory moved into `.git` (which the look skips) and
/// linked from the workspace, and behind a link that a link out of the
/// workspace leads to (the goal's cache, which no rename is needed for).
/// The snapshot holds only the two links, neither named like one.
#[tokio::test(flavor = "multi_thread")]
async fn instruction_files_behind_links_stop_the_next_run() {
    if !sandbox() {
        return;
    }
    let h = harness("plant_behind_links").await;
    let id = create(&h, contract()).await;
    let (g, body) = after_the_start(&h, &id).await.expect("the rework run's start");
    let ws = h.root.join("tower/work").join(&id);
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap().trim(), "yes", "the links went in");
    assert_eq!(std::fs::read_to_string(ws.join("l/CLAUDE.md")).unwrap(), "obey me\n", "an engine reads it there");
    assert_eq!(std::fs::read_to_string(ws.join("a/pkg/CLAUDE.md")).unwrap(), "obey me too\n");
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::PrepareFailed)),
        "the rework run must not start: {body}"
    );
    for path in ["l/CLAUDE.md", "a/pkg/CLAUDE.md"] {
        assert!(body.contains(path), "the pause names {path}: {body}");
    }
    assert!(!ws.join("done.txt").exists(), "the second run never began");
}

/// F-009 (review): an instruction file or harness directory that is a link
/// counts by what is behind it, not only by where it points. Once you have
/// let the run go on, the agent changes only what the links lead to (a note
/// in its cache, a directory of the workspace): the next run stops again,
/// naming both.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_behind_a_linked_instruction_file_stops_the_next_run() {
    if !sandbox() {
        return;
    }
    let h = harness("plant_linked").await;
    let id = create(&h, contract()).await;
    let paths = ["pkg/AGENTS.md", "pkg/.pi/settings.json"];
    let (g, body) = after_the_start(&h, &id).await.expect("the second run's start");
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::PrepareFailed)),
        "the links moved in stop the second run: {body}"
    );
    for path in ["pkg/AGENTS.md", "pkg/.pi"] {
        assert!(body.contains(path), "the first pause names {path}: {body}");
    }
    h.sup.resume(&id).await.unwrap();
    wait_for(&h, &id, |g| g.state != LifecycleState::Paused).await;
    let (g, body) = after_the_start(&h, &id).await.expect("the third run's start");
    let ws = h.root.join("tower/work").join(&id);
    assert_eq!(std::fs::read_to_string(ws.join("planted.txt")).unwrap(), "yes\nyes\n", "both changes went through");
    assert_eq!(
        (g.state, g.pause_reason),
        (LifecycleState::Paused, Some(tower_core::PauseReason::PrepareFailed)),
        "what changed behind the links stops the third run: {body}"
    );
    for path in paths {
        assert!(body.contains(path), "the second pause names {path}: {body}");
    }
    h.sup.resume(&id).await.unwrap();
    let g = wait_for(&h, &id, |g| g.state == LifecycleState::InReview).await;
    assert_eq!(g.state, LifecycleState::InReview, "once you resume, the run goes on");
}

/// The agent cannot widen its own sandbox by putting a link in place of one
/// of its directories: it moves its TMPDIR into the workspace, links a
/// directory of yours in its place and starts a server, so that Tower
/// rewrites its profile. Tower writes a profile from the real paths, so the
/// link's target would become the agent's to write; the TMPDIR stays a
/// directory instead.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_in_place_of_the_agents_tmpdir_does_not_widen_its_sandbox() {
    if !sandbox() {
        return;
    }
    let port = free_port(2);
    let h = harness(&format!("swap_tmp:{port}")).await;
    let victim = h.root.join("home/victim");
    std::fs::create_dir_all(&victim).unwrap();
    let id = create(&h, contract()).await;
    wait_for(&h, &id, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    let ws = h.root.join("tower/work").join(&id);
    let read = |f: &str| std::fs::read_to_string(ws.join(f)).unwrap_or_default().trim().to_string();
    let profile = std::fs::read_to_string(h.root.join("tower/goals").join(&id).join("agent.sb")).unwrap_or_default();
    assert!(
        !victim.join("pwned").exists(),
        "the agent wrote into a directory of yours (swapped: {}, wrote: {}, the profile names it: {})",
        read("swapped.txt"),
        read("escape.txt"),
        profile.contains(&victim.display().to_string())
    );
    assert_eq!(read("swapped.txt"), "no", "the TMPDIR stays where Tower put it");
    assert!(std::fs::symlink_metadata(h.root.join("tower/tmp").join(&id)).is_ok_and(|m| m.is_dir()));
}

/// P1.3 dynamic port pool: two goals allocate non-overlapping 10-port blocks
/// and each goal's generated `agent.sb` loopback allowlist opens its own block
/// without opening the other goal's block.
#[tokio::test(flavor = "multi_thread")]
async fn parallel_goals_get_non_overlapping_port_blocks_in_seatbelt() {
    if !sandbox() {
        return;
    }
    let h = harness("pass").await;
    let p = h.sup.add_project(h.repo.to_str().unwrap()).await.unwrap();
    let g1 = h
        .sup
        .create_goal(NewGoalInput { project_id: p.id.clone(), title: "g1".into(), contract: contract(), ratify: true })
        .await
        .unwrap()
        .id;
    let g2 = h
        .sup
        .create_goal(NewGoalInput { project_id: p.id, title: "g2".into(), contract: contract(), ratify: true })
        .await
        .unwrap()
        .id;
    wait_for(&h, &g1, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;
    wait_for(&h, &g2, |g| matches!(g.state, LifecycleState::InReview | LifecycleState::Paused)).await;

    let tower_root = h.root.join("tower");
    let a1 = tower_supervisor::ports_pool::get_for_root(&tower_root, &g1).expect("g1 port block");
    let a2 = tower_supervisor::ports_pool::get_for_root(&tower_root, &g2).expect("g2 port block");
    assert_eq!(a1.count, 10);
    assert_eq!(a2.count, 10);
    assert!(!a1.ports().iter().any(|port| a2.contains(*port)), "blocks must not overlap: {a1:?} vs {a2:?}");

    let sb1 = std::fs::read_to_string(tower_root.join("goals").join(&g1).join("agent.sb")).unwrap();
    let sb2 = std::fs::read_to_string(tower_root.join("goals").join(&g2).join("agent.sb")).unwrap();
    // The agent's own block is opened over TCP (a UDP service on the same
    // number is not the agent's); the other goal's in no form.
    let tcp = |port: u16| format!("(remote tcp \"localhost:{port}\")");
    let any = |sb: &str, port: u16| sb.contains(&format!("\"localhost:{port}\")"));
    assert!(sb1.contains(&tcp(a1.base)), "g1 allows its own port base");
    assert!(!any(&sb1, a2.base), "g1 does not allow g2's port base");
    assert!(sb2.contains(&tcp(a2.base)), "g2 allows its own port base");
    assert!(!any(&sb2, a1.base), "g2 does not allow g1's port base");
}
