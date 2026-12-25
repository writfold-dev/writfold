//! The table of sockets, and a real sandbox against a real socket.
use super::super::sandbox::command;
use super::super::{Folders, Spec, Tools, available};
use super::*;
use std::os::unix::net::UnixListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_table_gives_paths_and_leaves_abstract_and_unnamed_sockets() {
    let table = "Num       RefCount Protocol Flags    Type St Inode Path\n\
        0000000000000000: 00000002 00000000 00010000 0001 01 12345 /run/a.sock\n\
        0000000000000000: 00000002 00000000 00010000 0001 01    45 /srv/with space.sock\n\
        0000000000000000: 00000003 00000000 00000000 0001 03 12346\n\
        0000000000000000: 00000002 00000000 00010000 0001 01 12347 @/tmp/abstract\n";
    let found: Vec<_> = paths(table).collect();
    assert_eq!(found, ["/run/a.sock", "/srv/with space.sock"]);
}

/// A folder of this test's own, removed when it is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> std::io::Result<Self> {
        let dir = format!("wf-sockets-{name}-{}", std::process::id());
        let path = std::fs::canonicalize(std::env::temp_dir())?.join(dir);
        std::fs::create_dir_all(&path)?;
        Ok(Tree(path))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Run `line` in a sandbox of `tree`: its standard output.
fn inside(tree: &Path, network: bool, line: &str) -> Result<String, std::io::Error> {
    let argv = ["sh", "-c", line].map(str::to_owned);
    let spec = Spec {
        tree,
        kb: tree,
        write: true,
        network,
        more: &Folders::default(),
        outputs: &[],
        tools: &Tools::default(),
        cwd: tree,
        env: &[],
        argv: &argv,
    };
    let out = command(&spec).output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn no_socket_of_the_machine_is_left_in_the_sandbox() -> TestResult {
    if !available() {
        return Ok(());
    }
    let own = Tree::new("none-left")?;
    let tree = &own.0;
    // One in the work tree, which is bound back over a hidden /tmp.
    let _server = UnixListener::bind(tree.join("service.sock"))?;
    std::fs::write(tree.join("file"), "kept")?;
    let table = std::fs::read_to_string("/proc/net/unix")?;
    let mut line = String::from("cat file; echo; test -S service.sock && echo left service.sock;");
    for path in paths(&table).filter(|path| !path.contains('\'')) {
        line.push_str(&format!("test -S '{path}' && echo 'left {path}';"));
    }
    for network in [false, true] {
        let text = inside(tree, network, &line)?;
        assert_eq!(text, "kept\n", "network {network}");
    }
    Ok(())
}

#[test]
fn the_resolver_file_is_there_with_the_network() -> TestResult {
    let has = std::fs::read("/etc/resolv.conf").is_ok_and(|text| !text.is_empty());
    if !available() || !has {
        return Ok(());
    }
    let own = Tree::new("resolver")?;
    let line = "test -s /etc/resolv.conf && echo there";
    assert_eq!(inside(&own.0, true, line)?, "there\n");
    Ok(())
}
