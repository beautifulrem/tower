//! Prints the Seatbelt profile for a workspace (debugging aid).
//! `cargo run -p tower-supervisor --example dump_profile -- <ws> <tmp> <cache> <home> [network] [verification]`
//! (`verification`: the workspace is a verification checkout, its `.git` read-only).
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| a.iter().skip(4).any(|n| n == f);
    let spec = tower_supervisor::sandbox::Spec {
        workspace: a[0].clone().into(),
        tmp: a[1].clone().into(),
        cache: a[2].clone().into(),
        home: a[3].clone().into(),
        read: vec![],
        append: vec![],
        network: flag("network"),
        loopback: tower_supervisor::sandbox::Loopback::Only(vec![]),
        proxy_ports: tower_supervisor::sandbox::COMMON_PROXY_PORTS.to_vec(),
        git_read_only: flag("verification"),
        drop: None,
    };
    print!("{}", tower_supervisor::sandbox::profile(&spec));
}
