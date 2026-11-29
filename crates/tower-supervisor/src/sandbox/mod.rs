//! macOS Seatbelt profiles (S2, `docs/11` §11.6).
//!
//! Closed by default: the base policy (adapted from OpenAI Codex) denies
//! everything and allows only process basics. Tower then adds:
//!
//! - **reads**: an allow-list: system locations and toolchains (without
//!   package managers' configuration), the workspace, the goal's private
//!   directories and explicitly allowed paths; credential stores are denied
//!   even inside those; shared temporary folders are not readable;
//! - **writes**: only inside the workspace, the goal's private TMPDIR and
//!   cache directory (the directories themselves stay where they are);
//! - **network**: none beyond this machine unless the contract allows it;
//!   and on this machine, closed by default too (see [`Loopback`]);
//! - **git**: the satellite's configuration and hooks are read-only, because
//!   Tower itself runs git there outside the sandbox; in a verification
//!   checkout the whole `.git` is (see [`Spec::git_read_only`]).
//!
//! The keychain service is never reachable. With the network allowed, TLS
//! trust evaluation goes through `trustd`, `ocspd` and `TrustEvaluationAgent` only.

use std::path::{Path, PathBuf};

pub mod backend;
mod browser;
pub mod container;
pub mod linux;
mod ports;
mod toolchains;

pub use backend::{
    CleanupTarget, MacSeatbeltBackend, PreparedProfile, SandboxBackend, SandboxCapabilities, SandboxDiagnostic,
    SandboxKind, SandboxPostureSummary, WrappedCommand, all_capabilities, default_backend, posture_summary,
    select_backend,
};
pub use browser::{BrowserSpec, browser_profile};
pub use container::{AppleContainerBackend, AppleContainerConfig, AppleContainerProbe};
pub use linux::{
    BwrapSpec, CgroupSpec, LandlockAccessFs, LandlockRule, LandlockRuleset, LinuxEnvProbe, LinuxSandboxBackend,
    PortBridgeSpec, detect_ubuntu_apparmor_restriction, parse_apparmor_userns_sysctl,
};
pub use ports::{COMMON_PROXY_PORTS, Listener, listeners, listening_ports, port_free, proxy_ports};
pub use toolchains::{developer_dir, path_toolchains, toolchain_env, toolchain_reads};
pub use tower_core::env_cause::loopback_refusal;

const BASE: &str = include_str!("../seatbelt_base.sbpl");
const NETWORK: &str = include_str!("../seatbelt_network.sbpl");

/// System locations every tool may read. Everything else is unreadable unless
/// listed for the goal: not `/private/tmp` or the per-user temporary folders
/// (shared with the user's own processes), not other apps' data in
/// `/Library/Application Support`, not package managers' configuration.
const SYSTEM_READ: &[&str] = &[
    "/System",
    "/usr/bin",
    "/usr/lib",
    "/usr/libexec",
    "/usr/sbin",
    "/usr/share",
    "/usr/standalone",
    "/bin",
    "/sbin",
    "/private/etc",
    "/private/var/db/timezone",
    "/private/var/select",
    // Where `xcode-select` points the /usr/bin shims (git, clang, …).
    "/private/var/db/xcode_select_link",
    "/Library/Developer",
    "/Library/Frameworks",
    "/Library/Java",
    "/Library/Apple",
    "/Library/Fonts",
    "/Library/Perl",
    "/Library/Python",
    "/Library/Ruby",
    // System-wide defaults some runtimes read; not other apps' preferences.
    "/Library/Preferences/.GlobalPreferences.plist",
    "/Library/Preferences/SystemConfiguration",
    "/nix",
];

/// What of `/dev` every tool (and the screenshot browser) may read: the
/// data devices, the process's own descriptors (`/dev/fd/N` and the
/// `/dev/std*` links to them), and the list of names (`ttyname`, on a
/// terminal the sandbox opened itself). Not `/dev` as a whole: your
/// terminals are devices there too, yours to the sandbox's user, so with it
/// the agent could read what you type in another window (F-007). Terminals
/// are in the base profile: `/dev/ptmx`, and a `/dev/ttys*` only once the
/// sandbox opened it itself; the browser's profile has none.
const DEV_READ: &[&str] = &[
    "/dev",
    "/dev/null",
    "/dev/zero",
    "/dev/random",
    "/dev/urandom",
    "/dev/dtracehelper",
    "/dev/stdin",
    "/dev/stdout",
    "/dev/stderr",
    "/dev/fd",
];

/// Package-manager prefixes (Homebrew, MacPorts, /usr/local): only their
/// toolchain parts are readable — not `var` (databases, logs of services
/// the user runs) and not most of `etc` (see below).
const PREFIXES: &[&str] = &["/opt/homebrew", "/usr/local", "/opt/local"];
const PREFIX_PARTS: &[&str] =
    &["bin", "sbin", "Cellar", "Caskroom", "Frameworks", "include", "lib", "libexec", "opt", "share"];

/// Inside the package managers' trees above, their configuration directories
/// may hold tokens (registry or proxy configs); only what TLS, compilers and
/// toolchain choice need stays readable (`rustup` keeps the default
/// toolchain of a Homebrew install in `etc/rustup/settings.toml`).
const PREFIX_ETC: &[&str] = &["/opt/homebrew/etc", "/usr/local/etc", "/opt/local/etc"];
const PREFIX_ETC_ALLOWED: &[&str] = &[
    "ca-certificates",
    "openssl@3",
    "openssl@4",
    "openssl@1.1",
    "openssl",
    "gnutls",
    "gitconfig",
    "paths",
    "clang",
    "rustup",
];

/// The selected developer directory's tools (`xcode-select -p` + `/usr/bin`),
/// e.g. /Library/Developer/CommandLineTools/usr/bin.
pub fn developer_bin() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let out = std::process::Command::new("/usr/bin/xcode-select").arg("-p").output().ok()?;
        let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join("usr/bin");
        (out.status.success() && dir.is_dir()).then_some(dir)
    })
    .clone()
}

/// The compiler toolchain of a full Xcode (where `cc` and `ld` live; the
/// Command Line Tools keep them in the developer `bin` itself).
pub fn toolchain_bin(developer: &Path) -> Option<PathBuf> {
    let dir = developer.join("Toolchains/XcodeDefault.xctoolchain/usr/bin");
    dir.is_dir().then_some(dir)
}

/// The macOS SDK, found once outside the sandbox: compilers and linkers
/// inside it would otherwise ask `xcrun`, which needs the shared cache.
pub fn sdk_root(developer: &Path) -> Option<String> {
    static SDK: std::sync::Mutex<Vec<(PathBuf, Option<String>)>> = std::sync::Mutex::new(Vec::new());
    let mut known = SDK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, sdk)) = known.iter().find(|(d, _)| d == developer) {
        return sdk.clone();
    }
    let sdk = std::process::Command::new("/usr/bin/xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .env("DEVELOPER_DIR", developer)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|p| !p.is_empty());
    known.push((developer.to_path_buf(), sdk.clone()));
    sdk
}

/// `path` with `dev` inserted just before `/usr/bin` (or at the end).
pub fn path_with_developer_tools(path: &str, dev: &Path) -> String {
    let dev = dev.display().to_string();
    let mut parts: Vec<&str> = path.split(':').filter(|p| !p.is_empty() && *p != dev).collect();
    let at = parts.iter().position(|p| *p == "/usr/bin").unwrap_or(parts.len());
    parts.insert(at, &dev);
    parts.join(":")
}

/// Credential stores: denied even when a parent is allowed.
const SECRETS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".config/gh",
    ".config/gcloud",
    ".docker",
    ".kube",
    ".azure",
    ".pi/agent/auth.json",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".tower/tower.db",
    "Library/Keychains",
];

/// Mach services ordinary command-line tools need. The keychain
/// (`com.apple.SecurityServer`, `com.apple.securityd*`) is deliberately absent.
const MACH_SERVICES: &[&str] = &[
    "com.apple.system.notification_center",
    "com.apple.system.logger",
    "com.apple.logd",
    "com.apple.diagnosticd",
    "com.apple.bsd.dirhelper",
    "com.apple.system.opendirectoryd.membership",
    "com.apple.system.DirectoryService.libinfo_v1",
    "com.apple.coreservices.launchservicesd",
    "com.apple.CoreServices.coreservicesd",
];

/// What loopback (this machine's own addresses) a sandbox reaches while the
/// network is off. Seatbelt names one port per rule and no ranges, and a
/// profile is fixed when a process starts, so the list is what is known then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loopback {
    /// Closed by default: only these ports (the ones the contract
    /// declares). A service anyone else starts later is not reachable;
    /// neither is a server a command starts and connects to in one go on a
    /// port it picks at run time (declare the port, or see
    /// [`Loopback::AllBut`]).
    Only(Vec<u16>),
    /// Closed, as [`Loopback::Only`] for `ports`, plus the agent's own over
    /// TCP only: its goal's port block and the ports its sandbox's
    /// processes listened on when the profile was written. Tower knows only
    /// that the agent listens there over TCP (and that the block was free
    /// for TCP), so a UDP service of yours on the same number stays closed
    /// (`remote ip` would open every protocol).
    Agent { ports: Vec<u16>, tcp: Vec<u16> },
    /// Open, except these ports (whatever listened on this Mac when the
    /// profile was written). The contract's choice for test suites that
    /// talk over ports they pick at run time; a service started later by
    /// someone else is reachable.
    AllBut(Vec<u16>),
}

/// What one sandboxed process may touch.
#[derive(Debug, Clone)]
pub struct Spec {
    /// Read-write: the goal's workspace (or the verification checkout).
    pub workspace: PathBuf,
    /// Read-write: the goal's private TMPDIR.
    pub tmp: PathBuf,
    /// Read-write: the goal's private package caches.
    pub cache: PathBuf,
    /// The user's home directory.
    pub home: PathBuf,
    /// Extra read-only paths (e.g. Pi's own resources, toolchains).
    pub read: Vec<PathBuf>,
    /// Tower's own files the command may add to and nothing else: the
    /// transcript the assertion-identity guard reports to. They are
    /// append-only on the file system too, so a run can add a line but
    /// can neither remove nor rewrite what is already there.
    pub append: Vec<PathBuf>,
    /// Write-only: a directory of Tower's, outside every readable path,
    /// where files may be created but never read or listed (per-run proofs
    /// that held-out test files ran, perturbation records).
    pub drop: Option<PathBuf>,
    /// Allow outbound network beyond loopback (loopback included).
    pub network: bool,
    /// Loopback without the network.
    pub loopback: Loopback,
    /// Loopback ports that are proxies to the outside world (from the user's
    /// proxy settings plus common proxy apps). Denied when the network is
    /// off, whatever else says, or loopback would be a way out.
    pub proxy_ports: Vec<u16>,
    /// The workspace is a verification checkout: nothing may be written to
    /// its `.git` or anything under it, and `.git` itself may not be
    /// replaced (FR-02). Code under test runs there (the snapshot's setup,
    /// the criteria), and whatever it leaves in `.git` (an index mark, an
    /// object under another's id, a replacement in `packed-refs`) is what
    /// git in a later criterion reads. Off for the agent's workspace, where
    /// the agent's own commits write there. Seatbelt only: the Linux and
    /// MicroVM backends do not read it.
    pub git_read_only: bool,
}

fn q(p: &Path) -> String {
    format!("\"{}\"", p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""))
}

/// Escapes regex metacharacters for a POSIX ERE literal path prefix in SBPL `#"..."`.
pub(crate) fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|' | '"' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Instruction and harness-config files inside any workspace that the agent
/// may read (so project rules apply) but must never overwrite or poison for
/// future sessions (`docs/00` §0.5.1, `docs/18` P0.2).
pub const PROTECTED_INSTRUCTION_DESC: &[&str] = &["AGENTS*.md", "CLAUDE.md", ".pi/", ".agents/"];

/// Emits Seatbelt rules denying writes to prompt-instruction files and harness
/// metadata directories at any depth inside `workspace` (case-insensitive to
/// match macOS default case-insensitive APFS) and denying all hard-link
/// creation (`file-link`) so path-based read denials cannot be bypassed.
fn write_hardening_rules(s: &mut String, workspace: &Path) {
    let ws_str = workspace.to_string_lossy();
    let ws_trimmed = ws_str.trim_end_matches('/');
    let ws_re = regex_escape(ws_trimmed);
    // Case-insensitive character classes (SBPL uses POSIX ERE without `(?i)`).
    s.push_str(&format!(
        "(deny file-write*\n  \
         (regex #\"^{ws_re}(/.*)?/[Aa][Gg][Ee][Nn][Tt][Ss][^/]*\\.[Mm][Dd]$\")\n  \
         (regex #\"^{ws_re}(/.*)?/[Cc][Ll][Aa][Uu][Dd][Ee](\\.[^/]+)?\\.[Mm][Dd]$\")\n  \
         (regex #\"^{ws_re}(/.*)?/\\.[Pp][Ii](/|$)\")\n  \
         (regex #\"^{ws_re}(/.*)?/\\.[Aa][Gg][Ee][Nn][Tt][Ss](/|$)\")\n)\n"
    ));
    // Deny hard-link creation (`link(2)` -> Seatbelt `file-link`, distinct from
    // `ln -s` symbolic links) so path-based denials cannot be sidestepped by
    // linking a denied file to an allowed path.
    s.push_str("(deny file-link)\n");
}

/// Tower runs git in the workspace outside the sandbox, so what decides
/// which configuration and hooks that git uses is closed to the agent: the
/// config and hooks themselves, `.git` (which a `gitdir:` file or a link
/// could replace), `commondir` (which names another directory whose config
/// git then reads) and the per-worktree config. Case-insensitively, as the
/// disk is: git would read `.git/COMMONDIR` too.
///
/// Also what would let that git see another tree than the one on disk
/// (defence in depth beside Tower's git ignoring it): replacement objects
/// as loose refs (`refs/replace/`), repository-wide attributes, grafts,
/// alternate object stores and the shallow list — and the directories that
/// hold them, so none arrives inside a directory renamed into place (nor
/// with a whole workspace: see [`root_rules`]). Not a replacement written
/// into `packed-refs`, which the agent's own `gc` and `pack-refs` must
/// write: only Tower's git not reading replacements stops that one. Only
/// these: the agent's own `git gc` and `repack` write `objects/info/packs`,
/// the commit graph and `info/refs`.
fn git_rules(s: &mut String, workspace: &Path) {
    let ws = regex_escape(workspace.to_string_lossy().trim_end_matches('/'));
    let git = ci(".git");
    let files = [
        "config",
        "config.lock",
        "commondir",
        "config.worktree",
        "info/attributes",
        "info/grafts",
        "objects/info/alternates",
        "shallow",
        "refs",
        "info",
        "objects",
        "objects/info",
    ]
    .map(ci)
    .join("|");
    let dirs = ["hooks", "tower-empty-hooks", "refs/replace"].map(ci).join("|");
    s.push_str(&format!(
        "(deny file-write*\n  (regex #\"^{ws}/{git}$\")\n  (regex #\"^{ws}/{git}/({files})$\")\n  \
         (regex #\"^{ws}/{git}/({dirs})(/|$)\"))\n"
    ));
}

/// A name as a regex that matches it in any letter case, as the disk does.
fn ci(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            c if c.is_ascii_alphabetic() => format!("[{}{}]", c.to_ascii_uppercase(), c.to_ascii_lowercase()),
            '.' => "\\.".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// A verification checkout's `.git`, the directory and everything under it,
/// in any letter case: no write of any kind (creating, writing, renaming,
/// removing, changing a mode or a time). Reading git still works (`status`,
/// `diff`, `ls-files`, `describe --dirty`, `rev-parse`); `add`, `commit`,
/// `stash` and `fetch` fail. So code under test cannot change what git in a
/// later command reads from `.git` (an index mark, an object under another's
/// id, a ref, a replacement in `packed-refs`): that stays what Tower's own
/// git left there (FR-02, review round 3). What reaches git from outside
/// `.git` (the `PATH` it is found on, attribute files, untracked files) is
/// not covered.
fn read_only_git(s: &mut String, workspace: &Path) {
    let ws = regex_escape(workspace.to_string_lossy().trim_end_matches('/'));
    s.push_str(&format!("(deny file-write*\n  (regex #\"^{ws}/{}(/|$)\"))\n", ci(".git")));
}

pub fn profile(spec: &Spec) -> String {
    let home = &spec.home;
    let rw = [&spec.workspace, &spec.tmp, &spec.cache];
    let mut s = String::with_capacity(BASE.len() + 4096);
    s.push_str(BASE);
    s.push_str("\n;; ---- Tower ----\n");

    s.push_str("(allow mach-lookup\n");
    for m in MACH_SERVICES {
        s.push_str(&format!("  (global-name \"{m}\")\n"));
    }
    s.push_str(")\n");

    // Reads: an allow-list. System locations and toolchains, minus package
    // managers' configuration, then the goal's own directories.
    // dyld reads the root directory itself (its entries, not their contents);
    // any installed Xcode (Xcode.app, Xcode_16.4.app, Xcode-beta.app) serves
    // the /usr/bin developer tools.
    s.push_str(
        "(allow file-read* (literal \"/\") (regex #\"^/Applications/Xcode[^/]*\\.app(/|$)\"))\n(allow file-read*\n",
    );
    for p in SYSTEM_READ {
        s.push_str(&format!("  (subpath \"{p}\")\n"));
    }
    for p in DEV_READ {
        s.push_str(&format!("  (literal \"{p}\")\n"));
    }
    s.push_str("  (regex #\"^/dev/fd/\")\n");
    for prefix in PREFIXES {
        for part in PREFIX_PARTS {
            s.push_str(&format!("  (subpath \"{prefix}/{part}\")\n"));
        }
    }
    s.push_str(")\n(allow file-read*\n");
    for p in PREFIX_ETC {
        for a in PREFIX_ETC_ALLOWED {
            s.push_str(&format!("  (subpath \"{p}/{a}\")\n"));
        }
    }
    s.push_str(")\n(allow file-read*\n");
    for p in rw {
        s.push_str(&format!("  (subpath {})\n", q(p)));
    }
    for t in toolchains::HOME_TOOLCHAINS {
        s.push_str(&format!("  (subpath {})\n", q(&home.join(t))));
    }
    for p in &spec.read {
        s.push_str(&format!("  (subpath {})\n", q(p)));
    }
    s.push_str(")\n");
    // Ancestors of allowed paths must be traversable (metadata only), and the
    // usual symlinks at the root resolvable.
    s.push_str("(allow file-read-metadata\n  (literal \"/Users\")\n  (literal \"/Volumes\")\n");
    s.push_str("  (literal \"/private\")\n  (literal \"/private/var\")\n  (literal \"/etc\")\n  (literal \"/tmp\")\n  (literal \"/var\")\n");
    s.push_str("  (literal \"/Library\")\n  (literal \"/Applications\")\n  (literal \"/opt\")\n  (literal \"/usr\")\n");
    s.push_str("  (literal \"/Library/Preferences\")\n");
    for prefix in PREFIXES {
        s.push_str(&format!("  (literal \"{prefix}\")\n  (literal \"{prefix}/etc\")\n"));
    }
    s.push_str(&format!("  (literal {})\n", q(home)));
    let mut ancestors: Vec<PathBuf> = Vec::new();
    let homes = toolchains::HOME_TOOLCHAINS.iter().map(|t| home.join(t)).collect::<Vec<_>>();
    for p in rw.iter().copied().chain(spec.read.iter()).chain(homes.iter()).chain(spec.drop.iter()) {
        for a in p.ancestors().skip(1) {
            if !ancestors.iter().any(|x| x == a) {
                ancestors.push(a.to_path_buf());
            }
        }
    }
    for a in &ancestors {
        s.push_str(&format!("  (literal {})\n", q(a)));
    }
    s.push_str(")\n");
    // Node and npm look for `node_modules` in every folder above the
    // project; one they may not read is an error, not "absent" (a stray
    // `~/node_modules` broke every run). Third-party packages, not secrets.
    s.push_str("(allow file-read*\n");
    let mut seen = Vec::new();
    for p in rw.iter().copied().chain(spec.read.iter()) {
        for a in p.ancestors().skip(1) {
            let nm = a.join("node_modules");
            if !seen.contains(&nm) {
                s.push_str(&format!("  (subpath {})\n", q(&nm)));
                seen.push(nm);
            }
        }
    }
    s.push_str(")\n");
    s.push_str("(deny file-read*\n");
    for d in SECRETS {
        s.push_str(&format!("  (subpath {})\n", q(&home.join(d))));
    }
    s.push_str(")\n");

    // Writes.
    s.push_str("(allow file-write*\n");
    for p in rw {
        s.push_str(&format!("  (subpath {})\n", q(p)));
    }
    // Not `/private/var/folders`: the per-user temporary folders are shared
    // with the user's own, unsandboxed processes.
    s.push_str(
        "  (literal \"/dev/null\")\n  (literal \"/dev/zero\")\n  (literal \"/dev/tty\")\n  (regex #\"^/dev/fd/\"))\n",
    );
    git_rules(&mut s, &spec.workspace);
    if spec.git_read_only {
        read_only_git(&mut s, &spec.workspace);
    }
    // Tower's own transcript: data may be added and nothing else — no
    // truncation, no unlink, no change of the append-only flag. What the
    // command reports about itself can therefore grow, never shrink.
    if !spec.append.is_empty() {
        s.push_str("(allow file-write-data\n");
        for p in &spec.append {
            s.push_str(&format!("  (literal {})\n", q(p)));
        }
        s.push_str(")\n");
    }
    // The drop box: created into, never read or listed from inside.
    if let Some(d) = &spec.drop {
        s.push_str(&format!("(allow file-write* (subpath {0}))\n(deny file-read* (subpath {0}))\n", q(d)));
    }
    root_rules(&mut s, rw.iter().copied().chain(spec.drop.as_ref()));
    write_hardening_rules(&mut s, &spec.workspace);
    network_rules(&mut s, spec, &rw);
    s
}

/// The directories a profile opens for writing stay where Tower put them.
/// `(subpath d)` covers `d` itself, so without this the agent could move
/// one away (or remove it once empty) and put a directory it staged in its
/// place — a workspace with its own `.git/config`, which Tower's git reads
/// outside the sandbox — or a link: Tower writes the next profile from the
/// real path ([`crate::paths::real`]), so the link's target, anywhere in
/// your home, would become the agent's to write. Unlinking the node is what
/// moving it away, replacing it by a rename (onto it, or a swap) and
/// removing it all need; as it never leaves, nothing can be created in its
/// place. Only the node itself: everything inside it, and its own times and
/// mode, stay writable — and "may create files here", which
/// [`crate::procs::Identity`] asks of these directories to know the
/// sandbox's processes, stays true.
fn root_rules<'a>(s: &mut String, roots: impl Iterator<Item = &'a PathBuf>) {
    s.push_str("(deny file-write-unlink\n");
    for p in roots {
        s.push_str(&format!("  (literal {})\n", q(p)));
    }
    s.push_str(")\n");
}

/// Network: servers may listen on loopback; what they may reach there is
/// [`Spec::loopback`]; the outside world only when allowed.
fn network_rules(s: &mut String, spec: &Spec, rw: &[&PathBuf; 3]) {
    s.push_str("(allow network-bind network-inbound (local ip \"localhost:*\"))\n");
    // Unix sockets only inside the goal's own directories: never the Docker
    // socket or other privileged local daemons.
    s.push_str("(allow network-outbound\n");
    for p in rw {
        s.push_str(&format!("  (remote unix-socket (subpath {}))\n", q(p)));
    }
    s.push_str(")\n");
    if spec.network {
        // The internet, by IP, and the system resolver's socket (DNS): never a
        // bare `network-outbound`, which would also open every Unix socket on
        // the Mac — ssh-agent (your SSH keys), Docker, gpg-agent.
        s.push_str(NETWORK);
        s.push_str(
            "\n(allow network-outbound (remote ip))\n\
             (allow network-outbound (remote unix-socket (path-literal \"/private/var/run/mDNSResponder\")))\n\
             (allow network-inbound (local ip))\n(allow network-bind (local ip))\n",
        );
        return;
    }
    match &spec.loopback {
        Loopback::Only(ports) => allow_loopback(s, ports, &[]),
        Loopback::Agent { ports, tcp } => allow_loopback(s, ports, tcp),
        Loopback::AllBut(closed) => {
            s.push_str("(allow network-outbound (remote ip \"localhost:*\"))\n");
            if !closed.is_empty() {
                s.push_str("(deny network-outbound\n");
                for port in closed {
                    s.push_str(&format!("  (remote ip \"localhost:{port}\")\n"));
                }
                s.push_str(")\n");
            }
        }
    }
    if !spec.proxy_ports.is_empty() {
        s.push_str("(deny network-outbound\n");
        for port in &spec.proxy_ports {
            s.push_str(&format!("  (remote ip \"localhost:{port}\")\n"));
        }
        s.push_str(")\n");
    }
}

/// Loopback `ports` over every protocol, `tcp` over TCP only.
fn allow_loopback(s: &mut String, ports: &[u16], tcp: &[u16]) {
    if ports.is_empty() && tcp.is_empty() {
        return;
    }
    s.push_str("(allow network-outbound\n");
    for port in ports {
        s.push_str(&format!("  (remote ip \"localhost:{port}\")\n"));
    }
    for port in tcp {
        s.push_str(&format!("  (remote tcp \"localhost:{port}\")\n"));
    }
    s.push_str(")\n");
}

pub fn available() -> bool {
    cfg!(target_os = "macos") && Path::new("/usr/bin/sandbox-exec").exists()
}

#[cfg(test)]
mod tests;
