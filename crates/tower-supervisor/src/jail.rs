//! Sandboxes for the processes of a goal: the agent's own (its shell and
//! file tools, workspace setup) and verification's, which must not share
//! anything the agent can write.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::paths::real;
use crate::sandbox::Loopback;
use crate::{Inner, Result, sandbox};

/// The sandbox profile and environment for one process of a goal: the
/// directory it works in, the goal's private TMPDIR and package caches, and
/// whether it may use the network.
pub(crate) struct Jail {
    pub profile: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// What a jail may reach: the network, or with it off, the loopback ports
/// the contract declares (or all but what already listens, when the
/// contract opens loopback).
#[derive(Debug, Clone, Default)]
pub(crate) struct Net {
    pub network: bool,
    pub ports: Vec<u16>,
    /// Reached over TCP only: the agent's own (see `Loopback::Agent`).
    pub tcp: Vec<u16>,
    pub open: bool,
}

impl Net {
    /// `network` for this process (setup on your own code has it whatever
    /// the contract says), loopback as the contract says.
    pub(crate) fn new(contract: &tower_core::Contract, network: bool) -> Net {
        Net { network, ports: contract.declared_ports(), tcp: Vec::new(), open: contract.loopback_open }
    }
}

fn home_of(inner: &Inner) -> PathBuf {
    real(&inner.env.get("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/")))
}

/// The jail of the agent's own processes (its shell and file tools, and the
/// workspace setup): the goal's persistent package caches, which the agent
/// can write. Loopback also reaches whatever the agent's own processes
/// listen on now (a dev server it started in an earlier command), and the
/// goal's port block — in both cases only ports nothing else listens on
/// now, on either loopback address (see [`split_by_owner`]), and over TCP
/// only.
pub(crate) fn agent_jail(
    inner: &Inner,
    goal: &tower_store::GoalRecord,
    dir: &Path,
    tmp: &Path,
    purpose: &str,
    network: bool,
) -> Result<Jail> {
    let goal_dir = inner.paths.goal_dir(&goal.id);
    std::fs::create_dir_all(&goal_dir)?;
    // The agent can make preparing its cache fail (a cache it made
    // unreadable; once seeded, a cargo config to filter in a `cargo` it made
    // read-only). The profile and the ports it opens as the agent's are
    // written all the same: [`follow_agent_listeners`] relies on this write
    // to close a port that became someone else's. The error comes back
    // after, so a run does not start on a cache Tower could not prepare.
    let cache_dir = goal_dir.join("cache");
    let prepared = crate::caches::prepare(&cache_dir, &home_of(inner), dir);
    let cache = prepared.as_ref().map_or_else(|_| real(&cache_dir), Clone::clone);
    let mut net = Net::new(&goal.contract, network);
    let now = listening(inner, &goal.id);
    // Reserve a non-overlapping 10-port block for this goal and open those
    // ports in its loopback allowlist so parallel dev servers never collide;
    // not one a service of someone else's took meanwhile.
    let port_alloc = crate::ports_pool::allocate_for_root(&inner.paths.root, &goal.id).ok();
    if let Some(alloc) = &port_alloc {
        net.tcp.extend(alloc.ports().into_iter().filter(|p| !now.others.contains(p)));
    }
    net.tcp.extend(now.own);
    net.tcp.sort_unstable();
    net.tcp.dedup();
    // Your own tests need loopback (found on your unchanged code, or the
    // project's setting): the agent runs the same tests.
    net.open |= loopback_opened_for(inner, goal);
    let dirs = Dirs { work: dir, tmp, cache: &cache };
    let attachments_dir = goal_dir.join("attachments");
    let mut tower_files = TowerFiles::default();
    if attachments_dir.is_dir() {
        tower_files.read.push(attachments_dir);
    }
    let mut built = jail(inner, &goal_dir, &dirs, purpose, &net, &tower_files, false)?;
    if let Some(alloc) = &port_alloc {
        built.env.extend(alloc.env_vars());
    }
    // What this profile opens because it was the agent's (its block, its
    // listeners), for [`follow_agent_listeners`] to know when one of those
    // ports becomes someone else's. With loopback open, a service started
    // later is reachable anyway (see `Loopback::AllBut`).
    let reach: Vec<u16> =
        if net.open { Vec::new() } else { net.tcp.iter().copied().filter(|p| !net.ports.contains(p)).collect() };
    let part = goal_dir.join(format!(".{purpose}.reach.{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&part, serde_json::to_vec(&reach).map_err(std::io::Error::other)?)?;
    std::fs::rename(&part, goal_dir.join(format!("{purpose}.reach")))?;
    prepared?;
    Ok(built)
}

/// The ports the agent's profile now opens as the agent's own (see
/// [`agent_jail`]).
fn reach_of(goal_dir: &Path) -> Vec<u16> {
    std::fs::read(goal_dir.join("agent.reach")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The directories one sandboxed process works in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dirs<'a> {
    /// The workspace or verification checkout.
    pub work: &'a Path,
    /// The private TMPDIR.
    pub tmp: &'a Path,
    /// The private package caches.
    pub cache: &'a Path,
}

/// Tower's own files inside a sandboxed command's world.
#[derive(Debug, Default, Clone)]
pub(crate) struct TowerFiles {
    /// Readable, never writable.
    pub read: Vec<PathBuf>,
    /// Append-only: data may be added, nothing removed or rewritten.
    pub append: Vec<PathBuf>,
    /// Write-only: a directory files may be created in, never read or
    /// listed (the held-out proofs and perturbation records).
    pub drop: Option<PathBuf>,
}

/// Whether loopback is open for a goal beyond its contract: the project's
/// setting, or a criterion that needed it on your own, unchanged code.
pub(crate) fn loopback_opened_for(inner: &Inner, goal: &tower_store::GoalRecord) -> bool {
    inner.store(|s| s.project(&goal.project_id)).is_ok_and(|p| p.loopback_open)
        || inner.store(|s| s.loopback_opened(&goal.id)).is_ok_and(|o| !o.is_empty())
}

/// Who listens on loopback now, as one goal's agent sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listening {
    /// Ports only the goal's agent processes listen on.
    pub own: Vec<u16>,
    /// Ports anything else listens on, on either loopback address.
    pub others: Vec<u16>,
}

pub(crate) fn listening(inner: &Inner, goal: &str) -> Listening {
    let paths = &inner.paths;
    let probes = [paths.workspace(goal), paths.tmp(goal)];
    let id = crate::procs::Identity::new(&probes, &crate::procs::marker(&paths.root));
    let (own, others) = split_by_owner(&sandbox::listeners(), |p| id.holds(p));
    Listening { own, others }
}

/// Which loopback ports are a sandbox's own (`own` says which processes are
/// its): the ports only its processes listen on. A port anything else also
/// listens on — on either loopback address, on every interface, or with an
/// owner the system does not name — is not: a Seatbelt rule can only name
/// `localhost:P`, which reaches 127.0.0.1 and ::1 alike, so the agent's
/// server on [::1]:P must not open your service on 127.0.0.1:P to it
/// (F-008). Returns (own, others), each sorted without repeats.
pub(crate) fn split_by_owner(listeners: &[sandbox::Listener], own: impl Fn(i32) -> bool) -> (Vec<u16>, Vec<u16>) {
    let mut others: Vec<u16> = listeners.iter().filter(|l| !l.pid.is_some_and(&own)).map(|l| l.port).collect();
    others.sort_unstable();
    others.dedup();
    let mut mine: Vec<u16> = listeners.iter().map(|l| l.port).filter(|p| others.binary_search(p).is_err()).collect();
    mine.sort_unstable();
    mine.dedup();
    (mine, others)
}

/// Keeps the agent's profile in step with the servers its own processes
/// start, and with loopback opened for the goal meanwhile: a profile is
/// fixed when a command starts, so the next command can reach a server an
/// earlier one left listening. And the other way: when a port the profile
/// opened as the agent's (its block, its listener on one loopback address)
/// gets a listener of someone else's — your service started after the
/// agent took the port on the other address (F-008) — the profile no
/// longer opens it, and the agent's processes, which still carry the old
/// one, are stopped. Stops with the run.
pub(crate) async fn follow_agent_listeners(inner: Arc<Inner>, goal: String, run_no: u32) {
    // What the profile was written from: the agent's own listeners, the
    // ports of its block something else listens on, and whether loopback is
    // open for the goal (preflight may open it); and every port anything
    // else listens on.
    let state = |inner: Arc<Inner>, goal: String| async move {
        tokio::task::spawn_blocking(move || {
            let open = inner.store(|s| s.goal(&goal)).is_ok_and(|g| loopback_opened_for(&inner, &g));
            let now = listening(&inner, &goal);
            let block = crate::ports_pool::get_for_root(&inner.paths.root, &goal).map(|a| a.ports());
            let taken: Vec<u16> =
                now.others.iter().copied().filter(|p| block.as_ref().is_some_and(|b| b.contains(p))).collect();
            ((now.own, taken, open), now.others)
        })
        .await
        .unwrap_or_default()
    };
    // Unknown at first: the profile was written before this task started,
    // and a server may have come up in between, so the first look always
    // rewrites it.
    let mut known = None;
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    loop {
        tick.tick().await;
        if inner.run_of(&goal).is_none_or(|r| r.run_no != run_no) {
            break;
        }
        let (now, others) = state(inner.clone(), goal.clone()).await;
        // Checked on every look, not only when what the profile was written
        // from changed: that write read the listeners again, later, and may
        // have opened a port that is someone else's by now.
        let lost: Vec<u16> =
            reach_of(&inner.paths.goal_dir(&goal)).into_iter().filter(|p| others.binary_search(p).is_ok()).collect();
        if known.as_ref() == Some(&now) && lost.is_empty() {
            continue;
        }
        known = Some(now);
        let Ok(rec) = inner.store(|s| s.goal(&goal)) else { break };
        let Some(ws) = rec.workspace.clone() else { break };
        // The run may have ended while the ports were read: a profile written
        // now would recreate the goal's folders and take back its port block
        // after the end released them. Every end of a run takes it out of the
        // runs, then waits for the run's profile lock: holding that lock across
        // the check and the write makes them one step, without holding the
        // run's flags (its events, pause and abandon) while netstat and lsof run.
        let Some(run) = inner.run_of(&goal).filter(|r| r.run_no == run_no) else { break };
        let profile = run.profile.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let current = inner.run_of(&goal).is_some_and(|r| r.run_no == run_no);
        if !current || run.flags().stopping.is_some() {
            break;
        }
        let tmp = inner.paths.tmp(&goal);
        // An error preparing the goal's cache comes after the profile and
        // its ports are written (see [`agent_jail`]).
        if let Err(e) = agent_jail(&inner, &rec, Path::new(&ws), &tmp, "agent", rec.contract.network) {
            tracing::warn!(goal = %goal, error = %e, "error refreshing the agent's jail");
        }
        drop(profile);
        if !lost.is_empty() {
            let inner = inner.clone();
            let g = goal.clone();
            let stopped = tokio::task::spawn_blocking(move || crate::procs::stop_agent_leftovers(&inner.paths, &g))
                .await
                .unwrap_or_default();
            tracing::warn!(goal = %goal, ports = ?lost, stopped, "someone else now listens on ports the agent's profile opened: stopped its processes");
        }
    }
}

/// The jail of verification: nothing the agent could write may influence a
/// verdict, so it gets `cache`, a directory the caller created empty and
/// discards afterwards, seeded from the user's own caches (copy-on-write).
/// `profile_dir` holds the generated profile (the goal's directory, or the
/// project check's).
/// `tower_files` names what Tower itself puts in the command's way: the
/// assertion-identity guard, which must be readable before any project
/// code runs, and the transcript it may only add to.
pub(crate) fn verifier_jail(
    inner: &Inner,
    profile_dir: &Path,
    dirs: &Dirs,
    purpose: &str,
    net: &Net,
    tower_files: &TowerFiles,
) -> Result<Jail> {
    let cache = crate::caches::prepare(dirs.cache, &home_of(inner), dirs.work)?;
    jail(inner, profile_dir, &Dirs { cache: &cache, ..*dirs }, purpose, net, tower_files, false)
}

/// [`verifier_jail`] for a command in the verification checkout (setup, the
/// criteria, the held-out runs): its `.git` is read-only too
/// (`sandbox::Spec::git_read_only`), so code under test cannot change what
/// git in a later command there reads (FR-02).
pub(crate) fn checkout_jail(
    inner: &Inner,
    profile_dir: &Path,
    dirs: &Dirs,
    purpose: &str,
    net: &Net,
    tower_files: &TowerFiles,
) -> Result<Jail> {
    let cache = crate::caches::prepare(dirs.cache, &home_of(inner), dirs.work)?;
    jail(inner, profile_dir, &Dirs { cache: &cache, ..*dirs }, purpose, net, tower_files, true)
}

#[allow(clippy::too_many_arguments)]
fn jail(
    inner: &Inner,
    profile_dir: &Path,
    dirs: &Dirs,
    purpose: &str,
    net: &Net,
    tower_files: &TowerFiles,
    git_read_only: bool,
) -> Result<Jail> {
    let (dir, tmp, cache) = (dirs.work, dirs.tmp, dirs.cache.to_path_buf());
    let home = home_of(inner);
    let goal_dir = profile_dir;
    std::fs::create_dir_all(goal_dir)?;
    std::fs::create_dir_all(tmp)?;
    let mut env = crate::caches::env(&cache);
    env.push(("TMPDIR".into(), real(tmp).display().to_string()));
    // pnpm keeps its store locks here (default /tmp, not writable in the sandbox).
    env.push(("XDG_RUNTIME_DIR".into(), real(tmp).display().to_string()));
    // Version managers resolve as in your terminal (see sandbox::toolchains).
    env.extend(sandbox::toolchain_env(&home, &cache));
    let pairs = inner.env.pairs();
    // Apple's /usr/bin developer tools (git, clang, make, python3) are shims
    // that go through xcrun, which insists on a cache in the shared per-user
    // temporary folder the sandbox closes. The real tools of the developer
    // directory your terminal uses come just before /usr/bin on PATH (so
    // Homebrew's, earlier on PATH, still win).
    if let Some(dev) = sandbox::developer_dir(&pairs) {
        let mut path =
            sandbox::path_with_developer_tools(inner.env.get("PATH").unwrap_or("/usr/bin:/bin"), &dev.join("usr/bin"));
        // With a full Xcode, cc and ld are in its toolchain, not beside git.
        if let Some(tc) = sandbox::toolchain_bin(&dev) {
            path = sandbox::path_with_developer_tools(&path, &tc);
        }
        env.push(("PATH".into(), path));
        if let Some(sdk) = sandbox::sdk_root(&dev) {
            env.push(("SDKROOT".into(), sdk));
        }
    }
    let profile = if sandbox::available() {
        let path = goal_dir.join(format!("{purpose}.sb"));
        let proxies = sandbox::proxy_ports(&pairs);
        let loopback = if net.open {
            // Whatever listens now, but never what the contract declares or
            // what is the agent's own (its block, its listeners).
            let mut closed = sandbox::listening_ports();
            closed.retain(|p| !net.ports.contains(p) && !net.tcp.contains(p));
            Loopback::AllBut(closed)
        } else {
            Loopback::Agent { ports: net.ports.clone(), tcp: net.tcp.clone() }
        };
        let spec = sandbox::Spec {
            workspace: real(dir),
            tmp: real(tmp),
            cache,
            read: {
                let mut read = sandbox::toolchain_reads(&pairs, &home);
                read.extend(tower_files.read.iter().map(|p| real(p)));
                read
            },
            append: tower_files.append.iter().map(|p| real(p)).collect(),
            drop: tower_files.drop.as_deref().map(real),
            home,
            network: net.network,
            loopback,
            proxy_ports: proxies,
            git_read_only,
        };
        // Replaced whole: a command starting meanwhile reads the old or the
        // new profile, never half of one.
        let part = goal_dir.join(format!(".{purpose}.sb.{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&part, sandbox::profile(&spec))?;
        std::fs::rename(&part, &path)?;
        Some(path)
    } else {
        None
    };
    Ok(Jail { profile, env })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Listener;

    /// A port is the sandbox's only when nothing else listens on it: not
    /// your service on the other loopback address (or on every interface,
    /// which netstat lists as its own entry), nor one whose owner the
    /// system does not name.
    #[test]
    fn a_port_is_the_sandboxs_only_when_nothing_else_listens_on_it() {
        let l = |port, pid| Listener { port, pid };
        let found = [
            // The agent on [::1]:47555, your service on 127.0.0.1:47555.
            l(47555, Some(700)),
            l(47555, Some(42)),
            // The agent's own server on both addresses.
            l(3000, Some(701)),
            l(3000, Some(701)),
            // Yours on every interface, the agent beside it on ::1.
            l(5432, Some(43)),
            l(5432, Some(700)),
            // An owner the system does not name.
            l(8080, Some(700)),
            l(8080, None),
        ];
        let (own, others) = split_by_owner(&found, |pid| pid == 700 || pid == 701);
        assert_eq!(own, [3000]);
        assert_eq!(others, [5432, 8080, 47555]);
    }

    /// The agent can make preparing its cache fail: it can make the cache
    /// unreadable to Tower, or, once seeded, leave a cargo config Tower must
    /// filter in a `cargo` it made read-only. The agent's profile and the
    /// ports it opens as the agent's are written all the same, since the
    /// listener tick relies on that write to close a port that became
    /// someone else's (F-008): a stale profile kept that port open to every
    /// command the agent starts next. The error still comes back, so a run
    /// does not start on a cache Tower could not prepare.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_cache_the_agent_broke_does_not_keep_an_old_profile() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            let st = std::process::Command::new("git").args(args).current_dir(&repo).status().unwrap();
            assert!(st.success(), "git {args:?} failed");
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "test@tower.local"]);
        git(&["config", "user.name", "Tower Test"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let cfg = crate::Config {
            paths: crate::Paths::new(tmp.path().join("tower")),
            extension_source: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../extensions/tower-goal"),
            env: Some(crate::shell_env::ShellEnv::from_pairs(vec![
                ("PATH".into(), std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into())),
                ("HOME".into(), home.display().to_string()),
            ])),
            demo_engine: None,
        };
        let sup = crate::Supervisor::start(cfg, Arc::new(crate::NullSink)).await.unwrap();
        let project = sup.add_project(repo.to_str().unwrap()).await.unwrap();
        let contract = tower_core::Contract::quick("Do task", Some("true".into()), tower_core::Lang::En);
        let input = crate::NewGoalInput { project_id: project.id, title: "Goal".into(), contract, ratify: false };
        let id = sup.create_goal(input).await.unwrap().id;
        let inner = &sup.inner;
        let rec = inner.store(|s| s.goal(&id)).unwrap();
        let goal_dir = inner.paths.goal_dir(&id);
        let cache = goal_dir.join("cache");
        for broken in ["an unreadable cache", "a read-only cargo holding a config to filter"] {
            std::fs::create_dir_all(cache.join("cargo")).unwrap();
            // What the tick finds: a profile and its ports from before.
            std::fs::write(goal_dir.join("agent.sb"), "(stale profile)").unwrap();
            std::fs::write(goal_dir.join("agent.reach"), "[1]").unwrap();
            let locked = if broken == "an unreadable cache" {
                (cache.clone(), 0o000)
            } else {
                std::fs::write(cache.join(".seeded"), "").unwrap();
                std::fs::write(cache.join("cargo/config.toml"), "[registry]\ntoken = \"old copy\"\n").unwrap();
                (cache.join("cargo"), 0o555)
            };
            std::fs::set_permissions(&locked.0, std::fs::Permissions::from_mode(locked.1)).unwrap();
            let got = agent_jail(inner, &rec, &repo, &inner.paths.tmp(&id), "agent", false).map(|_| ());
            std::fs::set_permissions(&locked.0, std::fs::Permissions::from_mode(0o755)).unwrap();
            let reach = std::fs::read_to_string(goal_dir.join("agent.reach")).unwrap();
            assert_ne!(reach, "[1]", "{broken}: the ports from before are kept");
            if sandbox::available() {
                let profile = std::fs::read_to_string(goal_dir.join("agent.sb")).unwrap();
                assert_ne!(profile, "(stale profile)", "{broken}: the profile from before is kept");
                // The cache it names is the real one (the temporary folder is
                // under /var, a link to /private/var), as the sandbox matches.
                let real_cache = format!("(subpath \"{}\")", real(&cache).display());
                assert!(profile.contains(&real_cache), "{broken}: the profile names {real_cache} nowhere");
            }
            assert!(got.is_err(), "{broken}: the cache could not be prepared, and that is not hidden");
        }
    }
}
