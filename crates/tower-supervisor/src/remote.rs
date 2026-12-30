//! Tower away from the desk: a small page for your phone, served over your
//! own network (Tailscale or the local network), that lists what needs you
//! and lets you answer it — questions, approvals, pauses — and pause a
//! running goal. Off by default.
//!
//! Async non-blocking runtime (`docs/18-evolution-roadmap.md` P1.3):
//! - Requests are accepted on a non-blocking accept loop and dispatched onto
//!   Tokio tasks with bounded concurrency (`MAX_CONCURRENT_REQUESTS`), so slow
//!   actions like pausing an engine never block `/api/state` or other requests.
//!   An action runs as its own task to its end: `ACTION_TIMEOUT` only bounds
//!   how long the reply waits for it (F-038).
//! - Authenticated `GET /api/events` streams Server-Sent Events (SSE) with
//!   `Authorization: Bearer <token>` (never a URL query token), pushing
//!   `event: state` JSON snapshots on change plus periodic liveness/keepalive
//!   comments.
//!
//! Security properties preserved verbatim:
//! - Every API / SSE request requires the 256-bit pairing token via constant-time
//!   compare; the HTML shell holds no data and reads the token from `location.hash`.
//! - Tailscale-only by default (local network is a separate opt-in switch).
//! - Privilege-widening decisions (`answerable_away == false`) are strictly refused.

use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::{Semaphore, broadcast, watch};
use tower_core::i18n::Choice;
use tower_core::view::{GoalSummary, InboxItem, InboxKind};

use crate::Inner;

/// Bounded concurrency for short-lived HTTP requests (`/`, `/api/state`, `/api/answer`, ...).
const MAX_CONCURRENT_REQUESTS: usize = 32;
/// Bounded concurrency for long-lived `/api/events` SSE subscribers.
const MAX_SSE_CLIENTS: usize = 16;
/// How long the reply to a phone action (`/api/answer`, `/api/pause`) waits for it. The action is not bounded: it
/// runs on after the reply, which then says it is under way (202).
const ACTION_TIMEOUT: Duration = Duration::from_secs(15);
/// Maximum time allowed for reading `/api/state`.
const STATE_TIMEOUT: Duration = Duration::from_secs(5);
/// Poll interval for SSE change detection when no explicit `notify()` fired.
const SSE_POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Liveness probe and keepalive comment interval so closed SSE peers are
/// detected promptly while mobile Safari and Tailscale NAT keep active streams open.
const SSE_PROBE_INTERVAL: Duration = Duration::from_millis(200);
/// How long after the page stops it still waits, starting again, for an address it released (F-144).
const REBIND_WAIT: Duration = Duration::from_secs(2);

/// How long the `tailscale` command may take. Long: the page of one that answers late is stopped until the next check.
const TAILSCALE_WAIT: Duration = Duration::from_secs(10);

/// The running server, kept so it can be stopped, with the address it
/// listens on, why it is not running when it should be, and an event bus
/// that wakes connected SSE phone clients immediately on state changes.
pub(crate) struct Remote {
    servers: Mutex<Vec<Arc<tiny_http::Server>>>,
    /// When the servers last stopped, and where they listened (see `bind`).
    released: Mutex<Option<(Instant, Vec<SocketAddr>)>>,
    hosts: Mutex<Vec<String>>,
    problem: Mutex<Option<String>>,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    events_tx: broadcast::Sender<()>,
    sse_clients: Arc<AtomicUsize>,
}

impl Default for Remote {
    fn default() -> Self {
        let (events_tx, _) = broadcast::channel(32);
        Self {
            servers: Mutex::default(),
            released: Mutex::default(),
            hosts: Mutex::default(),
            problem: Mutex::default(),
            shutdown: Mutex::default(),
            events_tx,
            sse_clients: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl std::fmt::Debug for Remote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remote").field("sse_clients", &self.sse_clients.load(Ordering::Relaxed)).finish_non_exhaustive()
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Serialize)]
struct State {
    goals: Vec<GoalSummary>,
    inbox: Vec<InboxItem>,
    /// Put aside ("remind me later"): not shown, but still open, so a reply's words typed in one stay for its return
    /// (review 24, record only 4).
    snoozed: Vec<InboxItem>,
    lang: String,
    /// How many goals may run at once: the page's runs gauge reads `1/4`, as the desk's title bar does.
    max_running: u32,
}

/// A fresh 256-bit pairing token.
pub(crate) fn new_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Tailscale's address on this Mac, only while Tailscale is connected:
/// the CLI keeps printing the last address after it stops, so the address
/// must also be one this Mac can bind. A CLI that does not answer in
/// `TAILSCALE_WAIT` counts as not connected.
pub(crate) fn tailscale_ip(env: &crate::shell_env::ShellEnv) -> Option<String> {
    let cli = env.which("tailscale").or_else(|| {
        let app = std::path::PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
        app.is_file().then_some(app)
    })?;
    let mut child = std::process::Command::new(cli)
        .args(["ip", "-4"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + TAILSCALE_WAIT;
    while child.try_wait().ok()?.is_none() {
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let o = child.wait_with_output().ok()?;
    let ip = String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or_default().trim().to_string();
    let addr: std::net::Ipv4Addr = ip.parse().ok()?;
    std::net::UdpSocket::bind((addr, 0)).ok()?;
    Some(ip)
}

/// Where to listen: Tailscale's address (the only encrypted way in), plus
/// this Mac's address on the local network when the settings allow it.
/// Empty: there is nowhere safe to listen.
pub(crate) fn listen_hosts(env: &crate::shell_env::ShellEnv, local_network: bool) -> Vec<String> {
    // Never every interface: the addresses a phone uses, by name. With the
    // local network allowed, this Mac's address on it (and loopback).
    let mut hosts: Vec<String> = tailscale_ip(env).into_iter().collect();
    if local_network {
        hosts.extend(local_address());
        hosts.push("127.0.0.1".into());
    }
    let mut seen = Vec::new();
    hosts.retain(|h| {
        let new = !seen.contains(h);
        seen.push(h.clone());
        new
    });
    hosts
}

/// This Mac's address on the local network: the one the system would use to
/// reach the outside (no packet is sent).
fn local_address() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback()).then(|| ip.to_string())
}

/// A QR code (SVG) for `text`.
pub(crate) fn qr_svg(text: &str) -> String {
    qrcode::QrCode::new(text.as_bytes())
        .map(|c| c.render::<qrcode::render::svg::Color<'_>>().min_dimensions(180, 180).quiet_zone(true).build())
        .unwrap_or_default()
}

impl Remote {
    /// Signals all connected `/api/events` SSE clients to push a fresh state snapshot.
    pub(crate) fn notify(&self) {
        let _ = self.events_tx.send(());
    }

    pub(crate) fn stop(&self) {
        if let Some(tx) = self.shutdown.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(true);
        }
        let mut servers = self.servers.lock().unwrap_or_else(PoisonError::into_inner);
        if !servers.is_empty() {
            let mut released = Vec::new();
            for s in servers.drain(..) {
                s.unblock();
                released.extend(s.server_addr().to_ip());
            }
            *self.released.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), released));
        }
        drop(servers);
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// The addresses it listens on (none when it is not running).
    pub(crate) fn hosts(&self) -> Vec<String> {
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Why it is not running although it is turned on.
    pub(crate) fn problem(&self) -> Option<String> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(crate) fn set_problem(&self, problem: Option<String>) {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }

    /// Starts serving on `port` at each of `hosts` with `token`, replacing
    /// running servers.
    pub(crate) fn start(&self, inner: &Arc<Inner>, hosts: &[String], port: u16, token: String) -> io::Result<()> {
        self.stop();
        // One deadline for every host, counted from the stop that released them.
        let (released, until) = match self.released.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            Some((at, released)) => (released, at + REBIND_WAIT),
            None => (Vec::new(), Instant::now()),
        };
        let mut servers = Vec::new();
        for host in hosts {
            match bind(host, port, &released, until) {
                Ok(s) => servers.push(Arc::new(s)),
                Err(e) => {
                    for s in &servers {
                        s.unblock();
                    }
                    return Err(io::Error::other(e.to_string()));
                }
            }
        }
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        *self.shutdown.lock().unwrap_or_else(PoisonError::into_inner) = Some(shutdown_tx);
        *self.hosts.lock().unwrap_or_else(PoisonError::into_inner) = hosts.to_vec();
        self.set_problem(None);

        let req_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS));
        let sse_sem = Arc::new(Semaphore::new(MAX_SSE_CLIENTS));

        for server in &servers {
            let server = server.clone();
            let weak = Arc::downgrade(inner);
            let rt = inner.runtime.clone();
            let token = Arc::new(token.clone());
            let req_sem = req_sem.clone();
            let sse_sem = sse_sem.clone();
            let shutdown_rx = shutdown_rx.clone();
            let events_tx = self.events_tx.clone();
            let sse_clients = self.sse_clients.clone();
            std::thread::spawn(move || {
                for req in server.incoming_requests() {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    let Some(inner) = weak.upgrade() else { break };
                    let path = req.url().split('?').next().unwrap_or("/").to_string();
                    let is_sse = path == "/api/events" && *req.method() == tiny_http::Method::Get;

                    if is_sse {
                        let Ok(permit) = sse_sem.clone().try_acquire_owned() else {
                            let _ = req.respond(json(503, &serde_json::json!({"error": "too many event streams"})));
                            continue;
                        };
                        let token = token.clone();
                        let shutdown_rx = shutdown_rx.clone();
                        let events_rx = events_tx.subscribe();
                        let sse_clients = sse_clients.clone();
                        let rt_handle = rt.clone();
                        rt.spawn(async move {
                            handle_sse(inner, rt_handle, token, req, shutdown_rx, events_rx, sse_clients, permit).await;
                        });
                        continue;
                    }

                    let Ok(permit) = req_sem.clone().try_acquire_owned() else {
                        let _ = req.respond(json(503, &serde_json::json!({"error": "server busy"})));
                        continue;
                    };
                    let token = token.clone();
                    let events_tx = events_tx.clone();
                    rt.spawn(async move {
                        let _permit = permit;
                        handle_async(inner, token, req, events_tx).await;
                    });
                }
            });
        }
        *self.servers.lock().unwrap_or_else(PoisonError::into_inner) = servers;
        Ok(())
    }
}

type Response = tiny_http::Response<io::Cursor<Vec<u8>>>;

fn json(status: u16, body: &impl Serialize) -> Response {
    let mut r = tiny_http::Response::from_data(serde_json::to_vec(body).unwrap_or_default()).with_status_code(status);
    r.add_header(tiny_http::Header::from_bytes("Content-Type", "application/json").expect("static header"));
    r.add_header(tiny_http::Header::from_bytes("Cache-Control", "no-store").expect("static header"));
    r
}

/// Equal-time comparison, so the token cannot be guessed byte by byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn is_authorized(req: &tiny_http::Request, token: &str) -> bool {
    req.headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .is_some_and(|t| same(t, token))
}

fn unauthorized_response(inner: &Inner) -> Response {
    let lang = inner.lang();
    let text = tower_core::tr!(
        lang,
        "这台手机还没有配对：在电脑上打开 Tower 设置里的配对链接或二维码。",
        "This phone is not paired: open the pairing link or QR code from Tower's Settings."
    );
    json(401, &serde_json::json!({"error": text}))
}

/// What the phone page shows. Read from the WAL reader pool: every open
/// page asks for it each second, and it must not queue behind (or hold up)
/// the single writer the supervisor's own work goes through.
fn state(inner: &Inner) -> crate::Result<State> {
    Ok(State {
        goals: inner.read_store(|st| st.summaries())?,
        inbox: inner.read_store(|st| st.open_inbox_items())?,
        snoozed: inner.read_store(|st| st.snoozed_inbox_items())?,
        lang: inner.lang().code().to_string(),
        max_running: inner.settings().max_concurrent,
    })
}

fn state_json(inner: &Inner) -> crate::Result<String> {
    Ok(serde_json::to_string(&state(inner)?).unwrap_or_else(|_| "{}".into()))
}

fn map_result(lang: tower_core::Lang, res: crate::Result<serde_json::Value>) -> Response {
    match res {
        Ok(v) => json(200, &v),
        Err(crate::Error::Store(tower_store::StoreError::NotFound(_))) => {
            let text = tower_core::tr!(
                lang,
                "这一项已经不在了（可能已在电脑上处理）。",
                "This is no longer here (it may have been handled at the desk)."
            );
            json(404, &serde_json::json!({"error": text}))
        }
        Err(e) => json(400, &serde_json::json!({"error": e.to_string()})),
    }
}

/// Non-blocking async handler for `/`, `/api/state`, `/api/answer`, `/api/snooze`, `/api/pause`.
async fn handle_async(
    inner: Arc<Inner>,
    token: Arc<String>,
    mut req: tiny_http::Request,
    events_tx: broadcast::Sender<()>,
) {
    let method = req.method().clone();
    let path = req.url().split('?').next().unwrap_or("/").to_string();

    if path == "/" && method == tiny_http::Method::Get {
        let mut r = tiny_http::Response::from_data(PAGE.as_bytes().to_vec());
        r.add_header(tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8").expect("static header"));
        // docs/11 §11.9: the page is one file, its script and styles inline; pictures only from itself or drawn in it
        // (`data:`, the marks its stylesheet draws); no plug-ins, no base, no form posts, and never inside another
        // site's frame, where its Deny and Pause could be clicked through a disguise.
        r.add_header(
            tiny_http::Header::from_bytes(
                "Content-Security-Policy",
                "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            )
            .expect("static header"),
        );
        r.add_header(tiny_http::Header::from_bytes("X-Frame-Options", "DENY").expect("static header"));
        let _ = tokio::task::spawn_blocking(move || req.respond(r)).await;
        return;
    }

    if !is_authorized(&req, &token) {
        let resp = unauthorized_response(&inner);
        let _ = tokio::task::spawn_blocking(move || req.respond(resp)).await;
        return;
    }

    // Read body (bounded to 64 KiB) off the async executor.
    let (req, body) = match tokio::task::spawn_blocking(move || {
        let mut body = String::new();
        let _ = req.as_reader().take(64 * 1024).read_to_string(&mut body);
        (req, body)
    })
    .await
    {
        Ok(pair) => pair,
        Err(_) => return,
    };

    let lang = inner.lang();
    let arg: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    let s = |k: &str| arg.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();

    let response = match (method, path.as_str()) {
        (tiny_http::Method::Get, "/api/state") => {
            let inner2 = inner.clone();
            match tokio::time::timeout(
                STATE_TIMEOUT,
                tokio::task::spawn_blocking(move || Ok(serde_json::to_value(state(&inner2)?).unwrap_or_default())),
            )
            .await
            {
                Ok(Ok(res)) => map_result(lang, res),
                Ok(Err(e)) => json(500, &serde_json::json!({"error": e.to_string()})),
                Err(_) => json(
                    504,
                    &serde_json::json!({"error": tower_core::tr!(lang, "读取状态超时", "Timed out reading state")}),
                ),
            }
        }
        (tiny_http::Method::Post, "/api/answer") => {
            let inbox_id = s("inbox_id");
            let (response_text, note) = (s("response"), s("note"));
            let check = inner.store(|st| st.inbox_item(&inbox_id)).and_then(|item| {
                if !answerable_away(&item, &response_text) {
                    return Err(crate::invalid(tower_core::tr!(
                        lang,
                        "这类决定只能在电脑上做",
                        "This decision can only be made at the desk"
                    )));
                }
                Ok(item.goal_id)
            });
            match check {
                Err(e) => map_result(lang, Err(e)),
                Ok(goal) => {
                    let i = inner.clone();
                    let action = async move { crate::actions::answer(&i, &inbox_id, &response_text, &note).await };
                    acted(lang, carry_out(&inner, goal, &events_tx, action).await)
                }
            }
        }
        (tiny_http::Method::Post, "/api/snooze") => {
            let inbox_id = s("inbox_id");
            let until = arg.get("until").and_then(|v| v.as_i64());
            let res = inner.store(|st| st.snooze_inbox(&inbox_id, until)).map(|()| {
                inner.emit_inbox();
                let _ = events_tx.send(());
                serde_json::json!({"ok": true})
            });
            map_result(lang, res)
        }
        (tiny_http::Method::Post, "/api/pause") => {
            let goal = s("goal");
            let note = tower_core::tr!(lang, "你在手机上暂停了它", "You paused it from your phone");
            let (i, g) = (inner.clone(), goal.clone());
            let action = async move { crate::run::pause(&i, &g, tower_core::PauseReason::Human, &note).await };
            acted(lang, carry_out(&inner, goal, &events_tx, action).await)
        }
        _ => json(404, &serde_json::json!({"error": tower_core::tr!(lang, "没有这个地址", "No such address")})),
    };

    let _ = tokio::task::spawn_blocking(move || req.respond(response)).await;
}

/// Runs a phone action as its own task, so it always runs to its end (F-038): dropped halfway, a pause or a start
/// would leave the goal as no one meant it (running with no engine, or paused with its card closed and nothing
/// under way). Waits `ACTION_TIMEOUT` for it; `None` when it is still running, and then the page is told again when
/// it ends (and the desk, if it failed).
async fn carry_out(
    inner: &Arc<Inner>,
    goal: String,
    events_tx: &broadcast::Sender<()>,
    action: impl std::future::Future<Output = crate::Result<()>> + Send + 'static,
) -> Option<crate::Result<()>> {
    let ended =
        |r: Result<crate::Result<()>, tokio::task::JoinError>| r.unwrap_or_else(|e| Err(crate::invalid(e.to_string())));
    let mut task = tokio::spawn(action);
    if let Ok(r) = tokio::time::timeout(ACTION_TIMEOUT, &mut task).await {
        let r = ended(r);
        if r.is_ok() {
            let _ = events_tx.send(());
        }
        return Some(r);
    }
    let (inner, events_tx) = (inner.clone(), events_tx.clone());
    tokio::spawn(async move {
        if let Err(e) = ended(task.await) {
            tracing::warn!(goal = %goal, error = %e, "a phone action failed after its reply");
            inner.toast(&goal, crate::ToastLevel::Error, e.to_string());
        }
        let _ = events_tx.send(());
    });
    None
}

/// The reply to a phone action: done, failed, or under way (202, which the page takes as accepted).
fn acted(lang: tower_core::Lang, r: Option<crate::Result<()>>) -> Response {
    match r {
        Some(Ok(())) => json(200, &serde_json::json!({"ok": true})),
        Some(Err(e)) => map_result(lang, Err(e)),
        None => json(202, &serde_json::json!({"ok": true, "pending": true})),
    }
}

/// Binds the page at `host:port`. tiny_http closes a stopped server's listener on its own thread a moment after the
/// server is dropped, so an address the page released when it last stopped can still be taken when it starts again
/// on the same port (a new token, the local network turned on or off, the page turned off and on): "address in use"
/// there is tried again until `until`, `REBIND_WAIT` after that stop (F-144). Any other failure, an address that stop
/// did not release, and one released longer ago, fails at once.
fn bind(
    host: &str,
    port: u16,
    released: &[SocketAddr],
    until: Instant,
) -> Result<tiny_http::Server, Box<dyn std::error::Error + Send + Sync>> {
    let mine = host.parse::<IpAddr>().is_ok_and(|ip| released.contains(&SocketAddr::new(ip, port)));
    loop {
        match tiny_http::Server::http((host, port)) {
            Err(e)
                if mine
                    && Instant::now() < until
                    && e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::AddrInUse) =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            bound => return bound,
        }
    }
}

const SSE_RESPONSE_HEADERS: &[u8] = b"HTTP/1.1 200 OK\r\n\
Content-Type: text/event-stream; charset=utf-8\r\n\
Cache-Control: no-cache, no-store\r\n\
Connection: close\r\n\
X-Accel-Buffering: no\r\n\r\n";

/// Authenticated `GET /api/events` SSE handler using `Request::into_writer()`
/// so every event frame flushes to the phone immediately with zero buffering.
#[allow(clippy::too_many_arguments)]
async fn handle_sse(
    inner: Arc<Inner>,
    rt: tokio::runtime::Handle,
    token: Arc<String>,
    req: tiny_http::Request,
    mut shutdown_rx: watch::Receiver<bool>,
    mut events_rx: broadcast::Receiver<()>,
    sse_clients: Arc<AtomicUsize>,
    permit: tokio::sync::OwnedSemaphorePermit,
) {
    if !is_authorized(&req, &token) {
        let resp = unauthorized_response(&inner);
        let _ = tokio::task::spawn_blocking(move || req.respond(resp)).await;
        return;
    }

    let (chunk_tx, chunk_rx) = std_mpsc::sync_channel::<Vec<u8>>(32);
    let initial = match state_json(&inner) {
        Ok(payload) => payload,
        Err(e) => {
            let resp = json(500, &serde_json::json!({"error": e.to_string()}));
            let _ = tokio::task::spawn_blocking(move || req.respond(resp)).await;
            return;
        }
    };
    let initial_frame = format!("retry: 3000\nevent: state\ndata: {initial}\n\n");
    if chunk_tx.send(initial_frame.into_bytes()).is_err() {
        return;
    }

    if *shutdown_rx.borrow() {
        return;
    }

    struct SseClientGuard(Arc<AtomicUsize>);
    impl Drop for SseClientGuard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    struct AbortOnDrop(tokio::task::JoinHandle<()>);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    sse_clients.fetch_add(1, Ordering::Relaxed);
    // Drop order (reverse of declaration): abort producer, release semaphore permit,
    // then decrement `sse_clients` so the slot is already free once the count drops.
    let _client_guard = SseClientGuard(sse_clients);
    let _permit = permit;

    // Producer task: watches for explicit notifications, periodic state diffs,
    // and server shutdown. Drops `chunk_tx` when done so the writer thread closes cleanly.
    let producer = AbortOnDrop(rt.spawn(async move {
        if *shutdown_rx.borrow() {
            return;
        }
        let mut last_payload = initial;
        let mut poll = tokio::time::interval(SSE_POLL_INTERVAL);
        poll.tick().await;

        loop {
            let push_state = tokio::select! {
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                    false
                }
                ev = events_rx.recv() => {
                    matches!(ev, Ok(()) | Err(broadcast::error::RecvError::Lagged(_)))
                }
                _ = poll.tick() => true,
            };
            if push_state {
                let inner2 = inner.clone();
                let next = match tokio::task::spawn_blocking(move || state_json(&inner2)).await {
                    Ok(Ok(p)) => p,
                    _ => continue,
                };
                if next != last_payload {
                    let frame = format!("event: state\ndata: {next}\n\n");
                    last_payload = next;
                    if chunk_tx.try_send(frame.into_bytes()).is_err() {
                        break;
                    }
                }
            }
        }
    }));

    // Stream unbuffered SSE frames straight to the socket until shutdown or peer close.
    // Periodically write an empty SSE comment (`:\n\n`) so closed peers surface as a write
    // error within ~2 probe intervals while keeping NAT/mobile connections alive.
    let _ = tokio::task::spawn_blocking(move || {
        let mut writer = req.into_writer();
        if writer.write_all(SSE_RESPONSE_HEADERS).is_err() || writer.flush().is_err() {
            return;
        }
        loop {
            match chunk_rx.recv_timeout(SSE_PROBE_INTERVAL) {
                Ok(chunk) => {
                    if chunk.is_empty() || writer.write_all(&chunk).is_err() || writer.flush().is_err() {
                        break;
                    }
                }
                Err(std_mpsc::RecvTimeoutError::Timeout) => {
                    if writer.write_all(b":\n\n").is_err() || writer.flush().is_err() {
                        break;
                    }
                }
                Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    })
    .await;
    drop(producer);
}

/// What a phone may answer, as a list: a choice not named here stays at the desk. Refusing, answering questions and
/// carrying on are fine from a phone. What widens what the agent may do, weakens the verification or writes a new
/// version of the contract (more budget, more time, one more rework) needs the diff and the findings on screen.
fn answerable_away(item: &InboxItem, response: &str) -> bool {
    use tower_core::i18n::Choice::*;
    match item.kind {
        // The options are the agent's or an extension's own words, and words alone are what they ask for.
        InboxKind::Question | InboxKind::Stalled => return true,
        InboxKind::ReviewReady => return false,
        InboxKind::Approval | InboxKind::Assumption | InboxKind::Paused | InboxKind::CiFailed => {}
    }
    match crate::actions::pick_option(&item.options, response).and_then(Choice::parse) {
        None => false,
        Some(Approve) => item.kind == InboxKind::Assumption,
        Some(
            Reject | Deny | Yes | No | Retry | Continue | Reverify | SentinelRework | AnotherWay | SendCiFailures
            | TellFailingNames | Dismiss | KeepWaiting | Pause | Abandon,
        ) => true,
        Some(
            Allow | OverrideSentinel | InstallWithNetwork | ShowHeldOutFailure | RealTestFailure | RaiseSoftCap
            | DoubleBudget | MoreTime | OneMoreRework,
        ) => false,
    }
}

/// The phone page: no data in it, everything fetched with the token from
/// the link's fragment (never sent to the server as part of a URL).
const PAGE: &str = include_str!("remote.html");

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use tower_core::i18n::{Choice, Lang};
    use tower_core::view::{InboxItem, InboxKind};

    use super::{MAX_SSE_CLIENTS, REBIND_WAIT, Remote, answerable_away, new_token, same};

    fn item(kind: InboxKind) -> InboxItem {
        InboxItem {
            id: "i".into(),
            goal_id: "G-0001".into(),
            goal_title: "t".into(),
            kind,
            title: String::new(),
            subject: String::new(),
            body: String::new(),
            options: vec![],
            allow_text: true,
            created_at: 0,
            urgency: 0,
            tones: vec![],
            snoozed_until: None,
            code: None,
        }
    }

    /// docs/redesign/4-pages.md §4.12: what a phone may answer is a list, and every choice is on one side of it.
    #[test]
    fn the_phone_answers_only_what_is_listed() {
        use Choice::*;
        let offering =
            |kind, choice: Choice, lang| InboxItem { options: vec![choice.label(lang).into()], ..item(kind) };
        let away = [
            Reject,
            Retry,
            Continue,
            Reverify,
            SentinelRework,
            AnotherWay,
            Abandon,
            KeepWaiting,
            Pause,
            Yes,
            No,
            Deny,
            SendCiFailures,
            Dismiss,
            TellFailingNames,
        ];
        let desk = [
            OneMoreRework,
            RaiseSoftCap,
            DoubleBudget,
            MoreTime,
            OverrideSentinel,
            Allow,
            InstallWithNetwork,
            ShowHeldOutFailure,
            RealTestFailure,
        ];
        assert_eq!(
            away.len() + desk.len() + 1,
            Choice::ALL.len(),
            "every choice but Approve, which depends on the card"
        );
        for lang in Lang::ALL {
            for choice in away {
                assert!(answerable_away(&offering(InboxKind::Paused, choice, lang), choice.label(lang)), "{choice:?}");
            }
            for choice in desk {
                for kind in [InboxKind::Paused, InboxKind::Approval, InboxKind::Assumption, InboxKind::CiFailed] {
                    assert!(
                        !answerable_away(&offering(kind, choice, lang), choice.label(lang)),
                        "{choice:?} on {kind:?}"
                    );
                }
            }
            assert!(answerable_away(&offering(InboxKind::Assumption, Approve, lang), Approve.label(lang)));
            assert!(!answerable_away(&offering(InboxKind::Approval, Approve, lang), Approve.label(lang)));
            // A question's options are the agent's or an extension's own words, whatever they read like.
            assert!(answerable_away(&offering(InboxKind::Question, DoubleBudget, lang), DoubleBudget.label(lang)));
        }
        // The other language's words for an option of the card are that option.
        assert!(answerable_away(&offering(InboxKind::Paused, Continue, Lang::Zh), "Continue"));
        assert!(!answerable_away(
            &offering(InboxKind::Paused, DoubleBudget, Lang::Zh),
            "Double the budget and continue"
        ));

        // Words alone are an answer only where words are asked for: a question, an extension's input box, a stall.
        let words = "use the order id";
        assert!(answerable_away(&item(InboxKind::Question), words));
        assert!(answerable_away(&offering(InboxKind::Stalled, KeepWaiting, Lang::En), words));
        for kind in [InboxKind::Paused, InboxKind::CiFailed, InboxKind::Assumption, InboxKind::Approval] {
            assert!(!answerable_away(&offering(kind, Continue, Lang::En), words), "{kind:?}");
            // Nor is a choice the card does not offer.
            assert!(!answerable_away(&offering(kind, Continue, Lang::En), "Retry"), "{kind:?}");
        }
        assert!(!answerable_away(&item(InboxKind::ReviewReady), "Continue"));
    }

    #[test]
    fn constant_time_compare_and_token_entropy() {
        let tok = new_token();
        assert_eq!(tok.len(), 64);
        assert!(same(&tok, &tok));
        assert!(!same(&tok, "short"));
        let mut wrong = tok.clone();
        wrong.replace_range(0..1, if tok.starts_with('a') { "b" } else { "a" });
        assert!(!same(&tok, &wrong));
    }

    /// The port `start` served the page on (it returns why it did not). A port that was free can be taken before the
    /// page binds it (tests run side by side), so a page that lost its port that way gets another.
    pub(crate) fn on_a_free_port(start: impl Fn(u16) -> Option<String>) -> u16 {
        loop {
            let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            match start(port) {
                None => return port,
                Some(problem) => assert!(problem.contains("Address already in use"), "{problem}"),
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sse_endpoint_requires_bearer_token_and_does_not_block_api_state() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = crate::Config {
            paths: crate::Paths::new(tmp.path()),
            extension_source: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(vec![("PATH".into(), "/usr/bin:/bin".into())])),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        let token = new_token();
        let remote = Remote::default();
        let port = on_a_free_port(|port| {
            remote.start(&sup.inner, &["127.0.0.1".into()], port, token.clone()).err().map(|e| e.to_string())
        });

        // 1. Unauthenticated /api/events must return 401.
        let p = port;
        let status_unauth = tokio::task::spawn_blocking(move || {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            write!(s, "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
            let mut line = String::new();
            BufReader::new(s).read_line(&mut line).unwrap();
            line
        })
        .await
        .unwrap();
        assert!(status_unauth.contains("401"), "{status_unauth}");

        // 2. Open an authenticated SSE stream AND concurrently hit /api/state —
        //    /api/state must succeed immediately while the SSE stream stays open.
        let tok_sse = token.clone();
        let sse_handle = tokio::task::spawn_blocking(move || {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            write!(
                s,
                "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok_sse}\r\nAccept: text/event-stream\r\n\r\n"
            )
            .unwrap();
            let mut reader = BufReader::new(s);
            let mut lines = Vec::new();
            for _ in 0..16 {
                let mut l = String::new();
                match reader.read_line(&mut l) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        lines.push(l.clone());
                        if l.starts_with("data: ") {
                            break;
                        }
                    }
                }
            }
            (reader, lines.join(""))
        });

        let (sse_reader, first_chunk) = sse_handle.await.unwrap();
        assert!(first_chunk.contains("200"), "{first_chunk}");
        assert!(first_chunk.to_ascii_lowercase().contains("text/event-stream"), "{first_chunk}");
        assert!(first_chunk.contains("event: state"), "{first_chunk}");
        assert!(first_chunk.contains("\"goals\""), "{first_chunk}");

        // While SSE stream is still held open (`sse_reader` alive), /api/state answers concurrently.
        let tok_state = token.clone();
        let state_resp = tokio::task::spawn_blocking(move || {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            write!(
                s,
                "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok_state}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut buf = String::new();
            std::io::Read::read_to_string(&mut s, &mut buf).unwrap();
            buf
        })
        .await
        .unwrap();
        assert!(state_resp.contains("200") && state_resp.contains("\"max_running\""), "{state_resp}");

        drop(sse_reader);
        remote.stop();
    }

    /// The phone page's state (polled every second per open page) is read
    /// from the WAL reader pool, so it neither waits for nor holds up the
    /// single writer the supervisor's own work goes through.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_phone_state_is_read_without_the_writer() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = crate::Config {
            paths: crate::Paths::new(tmp.path()),
            extension_source: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(vec![("PATH".into(), "/usr/bin:/bin".into())])),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        assert!(sup.inner.read_pool.is_some(), "a file-backed store has a reader pool");
        let inner = sup.inner.clone();
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let writer = std::thread::spawn(move || {
            let _guard = inner.store.lock().unwrap();
            held_tx.send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(10));
        });
        held_rx.recv().unwrap();
        let inner = sup.inner.clone();
        let read = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::task::spawn_blocking(move || super::state_json(&inner)),
        )
        .await;
        release_tx.send(()).unwrap();
        writer.join().unwrap();
        let json = read.expect("state read while the writer is busy").unwrap().unwrap();
        assert!(json.contains("\"goals\"") && json.contains("\"max_running\""), "{json}");
    }

    /// A `tailscale` in `bin` that answers `ip -4` with loopback (an address this Mac can bind) and that can be
    /// held: while `bin/hold` exists it marks `bin/entered` and waits for `bin/go` (or for `bin` to be gone, so a
    /// failed test leaves nothing waiting). The check Tower makes every 20 seconds can so be stopped inside working
    /// out where to listen, after it has read the settings (F-143).
    fn held_tailscale(bin: &std::path::Path) {
        use std::os::unix::fs::PermissionsExt;
        let d = bin.display();
        let script = format!(
            "#!/bin/sh\nif [ -e '{d}/hold' ]; then touch '{d}/entered'; while [ -d '{d}' ] && [ ! -e '{d}/go' ]; do sleep 0.01; done; fi\necho 127.0.0.1\n"
        );
        let p = bin.join("tailscale");
        std::fs::write(&p, script).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A Tower whose phone page is on, on loopback through the held `tailscale`, without the local network.
    async fn phone_page_on(tmp: &std::path::Path) -> (crate::Supervisor, std::path::PathBuf, u16, String) {
        let bin = tmp.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        held_tailscale(&bin);
        let cfg = crate::Config {
            paths: crate::Paths::new(tmp.join("data")),
            extension_source: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(vec![(
                "PATH".into(),
                format!("{}:/usr/bin:/bin", bin.display()),
            )])),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        let port = on_a_free_port(|remote_port| {
            sup.save_settings(tower_core::view::Settings {
                remote_enabled: true,
                remote_local_network: false,
                remote_port,
                ..sup.settings()
            })
            .unwrap();
            sup.inner.remote.problem()
        });
        assert_eq!(sup.inner.remote.hosts(), vec!["127.0.0.1".to_string()]);
        let token = sup.settings().remote_token;
        assert!(!token.is_empty());
        assert!(api_state_says(port, &token, " 200").contains(" 200"), "the page is on");
        (sup, bin, port, token)
    }

    /// The status line `/api/state` answers with this token, "refused" when nothing listens, or what went wrong
    /// (a listener being replaced can take the connection and close it).
    fn api_state(port: u16, token: &str) -> String {
        let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else { return "refused".into() };
        s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let request = format!(
            "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        );
        if let Err(e) = s.write_all(request.as_bytes()) {
            return format!("write failed: {e}");
        }
        let mut line = String::new();
        let _ = BufReader::new(s).read_line(&mut line);
        line
    }

    /// `api_state` until it says `want`, for at most 3 seconds; the last answer either way.
    fn api_state_says(port: u16, token: &str, want: &str) -> String {
        let end = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let last = api_state(port, token);
            if last.contains(want) || std::time::Instant::now() > end {
                return last;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(std::time::Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Nothing listens on the port: this test can bind it itself.
    fn port_free(port: u16) -> bool {
        std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
    }

    /// Saves on a blocking thread for at most 10 seconds: a save that waited for the held check would fail the test
    /// instead of hanging it (the check is let go as the failing test unwinds).
    async fn save_within(sup: &crate::Supervisor, settings: tower_core::view::Settings) {
        let saver = crate::Supervisor { inner: sup.inner.clone() };
        let saving = tokio::task::spawn_blocking(move || saver.save_settings(settings));
        let Ok(saved) = tokio::time::timeout(Duration::from_secs(10), saving).await else {
            panic!("the save waited for the check's look at Tailscale");
        };
        saved.unwrap().unwrap();
    }

    /// Lets a held check go on when dropped, so a failing assertion does not leave the runtime waiting for it.
    struct Release(std::path::PathBuf);

    impl Drop for Release {
        fn drop(&mut self) {
            let _ = std::fs::write(self.0.join("go"), "");
        }
    }

    /// The check, as the 20-second loop makes it, held inside working out where to listen.
    fn held_check(
        sup: &crate::Supervisor,
        bin: &std::path::Path,
    ) -> (tokio::task::JoinHandle<crate::Result<()>>, Release) {
        std::fs::write(bin.join("hold"), "").unwrap();
        let release = Release(bin.to_path_buf());
        let check = crate::Supervisor { inner: sup.inner.clone() };
        let handle = tokio::task::spawn_blocking(move || check.apply_remote());
        wait_until("the check never asked where to listen", || bin.join("entered").exists());
        (handle, release)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_ordinary_save_preserves_the_current_pairing() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _, _, _) = phone_page_on(tmp.path()).await;
        let mut pending = sup.settings();
        let (rev, current) = sup.reset_remote_token().unwrap();
        let current = current.remote_token;
        assert!(pending.remote_token != current);
        pending.editor = "new editor".into();
        let (next, saved) = sup.save_settings(pending).unwrap();
        assert!(next > rev && saved.remote_token == current);
        assert!(sup.settings().remote_token == current);
        assert_eq!(sup.settings().editor, "new editor");
        sup.shutdown().await;
    }

    /// A new token is served as soon as it is saved, on the same port: the page started again does not lose the
    /// port to the listener it replaced, which tiny_http closes on its own thread a moment later (F-144).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_token_is_served_on_the_same_port_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, old) = phone_page_on(tmp.path()).await;
        let new = sup.reset_remote_token().unwrap().1.remote_token;

        assert_eq!(sup.inner.remote.problem(), None);
        assert_eq!(sup.inner.remote.hosts(), vec!["127.0.0.1".to_string()]);
        let with_new = api_state_says(port, &new, " 200");
        assert!(with_new.contains(" 200"), "the new token: {with_new:?}");
        let with_old = api_state_says(port, &old, " 401");
        assert!(with_old.contains(" 401"), "the old token: {with_old:?}");
    }

    /// The desktop app calls these on its main thread, which runs no async runtime: what they start in the background
    /// must not need one there (it panicked, and took the app with it).
    #[tokio::test(flavor = "multi_thread")]
    async fn settings_and_checks_work_from_a_thread_without_a_runtime() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, _old) = phone_page_on(tmp.path()).await;
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let init =
            "git init -q -b main && git -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m init";
        assert!(std::process::Command::new("sh").args(["-c", init]).current_dir(&repo).status().unwrap().success());
        let project = sup.add_project(repo.to_str().unwrap()).await.unwrap().id;
        let desk = crate::Supervisor { inner: sup.inner.clone() };
        let new = std::thread::spawn(move || {
            desk.save_settings(desk.settings()).unwrap();
            let token = desk.reset_remote_token().unwrap().1.remote_token;
            desk.check_project(&project).unwrap();
            token
        })
        .join()
        .expect("neither needs a runtime on the caller's thread");

        let answer = api_state_says(port, &new, " 200");
        assert!(answer.contains(" 200"), "the page follows the save: {answer:?}");
    }

    /// Issuing a new token stops the page that takes the old one at once, not after Tailscale has answered (F-146).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_token_ends_the_old_page_before_tailscale_answers() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, bin, port, old) = phone_page_on(tmp.path()).await;
        std::fs::write(bin.join("hold"), "").unwrap();
        let release = Release(bin.clone());
        let saver = crate::Supervisor { inner: sup.inner.clone() };
        let saving = tokio::task::spawn_blocking(move || saver.reset_remote_token());
        wait_until("the save never asked where to listen", || bin.join("entered").exists());

        wait_until("the old token is still taken", || !api_state(port, &old).contains(" 200"));
        drop(release);
        let new = saving.await.unwrap().unwrap().1.remote_token;
        let answer = api_state_says(port, &new, " 200");
        assert!(answer.contains(" 200"), "{answer:?}");
    }

    /// A port another program holds is not waited for: only an address the page itself just released is (F-144).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_port_another_program_holds_fails_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, _token) = phone_page_on(tmp.path()).await;
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let other = taken.local_addr().unwrap().port();
        let started = Instant::now();
        let saved = sup.save_settings(tower_core::view::Settings { remote_port: other, ..sup.settings() });
        assert!(saved.is_ok(), "saved either way: {saved:?}");
        assert!(started.elapsed() < REBIND_WAIT, "waited {:?} for a port the page never had", started.elapsed());
        let problem = sup.inner.remote.problem().unwrap_or_default();
        assert!(problem.contains(&other.to_string()), "{problem}");
        assert!(sup.inner.remote.hosts().is_empty());
        wait_until("the page still holds its old port", || port_free(port));
    }

    /// An address the page released longer than `REBIND_WAIT` ago, and another program holds now, is not waited for
    /// when the page is turned on again (F-144).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_port_taken_after_the_page_stopped_fails_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, _token) = phone_page_on(tmp.path()).await;
        sup.save_settings(tower_core::view::Settings { remote_enabled: false, ..sup.settings() }).unwrap();
        // Taken as soon as the page lets it go, so no other test can take it in the meantime.
        let mut taken = None;
        wait_until("the page still holds its port", || {
            taken = std::net::TcpListener::bind(("127.0.0.1", port)).ok();
            taken.is_some()
        });
        std::thread::sleep(REBIND_WAIT);

        let started = Instant::now();
        sup.save_settings(tower_core::view::Settings { remote_enabled: true, ..sup.settings() }).unwrap();
        assert!(started.elapsed() < REBIND_WAIT, "waited {:?} for a port another program holds", started.elapsed());
        let problem = sup.inner.remote.problem().unwrap_or_default();
        assert!(problem.contains(&port.to_string()), "{problem}");
        assert!(sup.inner.remote.hosts().is_empty());
    }

    /// The page turned off and at once on again comes back on its port with its token (F-144).
    #[tokio::test(flavor = "multi_thread")]
    async fn the_page_turned_off_and_on_again_comes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, token) = phone_page_on(tmp.path()).await;
        sup.save_settings(tower_core::view::Settings { remote_enabled: false, ..sup.settings() }).unwrap();
        sup.save_settings(tower_core::view::Settings { remote_enabled: true, ..sup.settings() }).unwrap();

        assert_eq!(sup.inner.remote.problem(), None);
        assert_eq!(sup.inner.remote.hosts(), vec!["127.0.0.1".to_string()]);
        let answer = api_state_says(port, &token, " 200");
        assert!(answer.contains(" 200"), "{answer}");
    }

    /// Turning the phone page off while the 20-second check is working out where to listen leaves it off: the
    /// check does not start it again with the settings it read before you saved, which the loop, once the page is
    /// off, would never correct (F-143).
    #[tokio::test(flavor = "multi_thread")]
    async fn the_phone_page_turned_off_during_a_check_stays_off() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, bin, port, token) = phone_page_on(tmp.path()).await;
        let (check, release) = held_check(&sup, &bin);

        save_within(&sup, tower_core::view::Settings { remote_enabled: false, ..sup.settings() }).await;
        // The listener the save stopped is gone before the check goes on, so the check could bind the port again.
        wait_until("the page the save stopped still holds its port", || port_free(port));
        drop(release);
        let _ = check.await.unwrap();

        let hosts = sup.inner.remote.hosts();
        assert!(hosts.is_empty(), "the check started the page again with the settings it read before: {hosts:?}");
        assert!(!sup.remote_info().enabled);
        wait_until("the page still holds its port", || port_free(port));
        assert_eq!(api_state(port, &token), "refused");
    }

    /// A token issued while the 20-second check is working out where to listen is the one the page takes: the
    /// check does not bring the old one back (F-143).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_token_issued_during_a_check_is_the_one_the_page_takes() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, bin, port, old) = phone_page_on(tmp.path()).await;
        let (check, release) = held_check(&sup, &bin);

        // The check is past its look at `hold`: the save's own look at Tailscale is not held.
        std::fs::remove_file(bin.join("hold")).unwrap();
        let saver = crate::Supervisor { inner: sup.inner.clone() };
        let reset = tokio::task::spawn_blocking(move || saver.reset_remote_token());
        let (_, current) = tokio::time::timeout(Duration::from_secs(10), reset).await.unwrap().unwrap().unwrap();
        let new = current.remote_token;
        let saved = api_state_says(port, &new, " 200");
        assert!(saved.contains(" 200"), "the save started the page with the new token: {saved:?}");
        drop(release);
        let _ = check.await.unwrap();

        let with_new = api_state_says(port, &new, " 200");
        assert!(with_new.contains(" 200"), "the new token after the check: {with_new:?}");
        let with_old = api_state_says(port, &old, " 401");
        assert!(with_old.contains(" 401"), "the old token after the check: {with_old:?}");
    }

    /// Connects to `GET /api/events` with `token`, reads through the first `data:` line, and
    /// returns the live reader alongside the received headers and initial SSE frame.
    fn open_sse_stream(port: u16, token: &str) -> (BufReader<TcpStream>, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(
            s,
            "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n\r\n"
        )
        .unwrap();
        let mut reader = BufReader::new(s);
        let mut lines = Vec::new();
        for _ in 0..16 {
            let mut l = String::new();
            match reader.read_line(&mut l) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    lines.push(l.clone());
                    if l.starts_with("data: ") {
                        break;
                    }
                }
            }
        }
        (reader, lines.join(""))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sse_disconnected_clients_reclaim_slots_within_500ms() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = crate::Config {
            paths: crate::Paths::new(tmp.path()),
            extension_source: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(vec![("PATH".into(), "/usr/bin:/bin".into())])),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        let token = new_token();
        let remote = Remote::default();
        let port = on_a_free_port(|port| {
            remote.start(&sup.inner, &["127.0.0.1".into()], port, token.clone()).err().map(|e| e.to_string())
        });

        // Keep one control SSE client open across all churn cycles.
        let tok = token.clone();
        let (control_reader, control_first) =
            tokio::task::spawn_blocking(move || open_sse_stream(port, &tok)).await.unwrap();
        assert!(control_first.contains("200") && control_first.contains("event: state"), "{control_first}");

        // Churn 16 connect -> initial state read -> TCP close cycles while the control client
        // stays open. The first 15 saturate all 16 slots; after they reclaim, run the 16th cycle.
        for batch in [0..(MAX_SSE_CLIENTS - 1), (MAX_SSE_CLIENTS - 1)..MAX_SSE_CLIENTS] {
            for i in batch {
                let tok = token.clone();
                let first = tokio::task::spawn_blocking(move || {
                    let (reader, first) = open_sse_stream(port, &tok);
                    drop(reader);
                    first
                })
                .await
                .unwrap();
                assert!(first.contains("200") && first.contains("event: state"), "cycle {i}: {first}");
            }
            let deadline = Instant::now() + Duration::from_millis(500);
            while remote.sse_clients.load(Ordering::Relaxed) > 1 {
                assert!(
                    Instant::now() < deadline,
                    "sse_clients stayed at {} after 500ms",
                    remote.sse_clients.load(Ordering::Relaxed)
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }

        // Control client is still open, so count must be 1 and a 17th stream must succeed with 200 OK.
        assert_eq!(remote.sse_clients.load(Ordering::Relaxed), 1);
        let tok = token.clone();
        let (seventeenth_reader, seventeenth_first) =
            tokio::task::spawn_blocking(move || open_sse_stream(port, &tok)).await.unwrap();
        assert!(
            seventeenth_first.contains("200") && seventeenth_first.contains("event: state"),
            "17th stream: {seventeenth_first}"
        );

        // Close both remaining clients and confirm sse_clients returns to 0 within 500 ms.
        drop(seventeenth_reader);
        drop(control_reader);
        let deadline = Instant::now() + Duration::from_millis(500);
        while remote.sse_clients.load(Ordering::Relaxed) != 0 {
            assert!(
                Instant::now() < deadline,
                "sse_clients stayed at {} after closing all clients",
                remote.sse_clients.load(Ordering::Relaxed)
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        sup.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shutdown_and_drop_release_remote_port_within_500ms() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _bin, port, _token) = phone_page_on(tmp.path()).await;

        sup.shutdown().await;
        drop(sup);

        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
                break;
            }
            assert!(Instant::now() < deadline, "port {port} still bound 500ms after shutdown and drop");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shutdown_prevents_in_flight_remote_check_from_restarting_server() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, bin, port, _token) = phone_page_on(tmp.path()).await;
        let (check, release) = held_check(&sup, &bin);

        sup.shutdown().await;
        drop(release);
        let _ = check.await.unwrap();
        assert!(sup.inner.remote.hosts().is_empty(), "in-flight check restarted remote after shutdown");
        drop(sup);

        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
                break;
            }
            assert!(Instant::now() < deadline, "port {port} still bound after shutdown with in-flight check");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}
