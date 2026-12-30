//! A local HTTP server and a run directory for the network tests: no real
//! network is ever opened.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use writfold_sources::snapshot::Report;

pub type Test = Result<(), Box<dyn std::error::Error>>;
type Handler = dyn Fn(&str, &str) -> Vec<u8> + Send + Sync;

/// A server that answers `handler(path, if_none_match)` and logs each request.
pub struct Server {
    pub origin: String,
    log: Arc<Mutex<Vec<String>>>,
}

pub fn answer(mut stream: TcpStream, handler: &Handler, log: &Mutex<Vec<String>>) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let path = text.split(' ').nth(1).unwrap_or("/").to_owned();
    let header = |name: &str| {
        text.lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix(&format!("{name}: "))
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    };
    let tag = header("if-none-match");
    if let Ok(mut log) = log.lock() {
        log.push(format!("{path} ua={} inm={tag}", header("user-agent")));
    }
    let _ = stream.write_all(&handler(&path, &tag));
    let _ = stream.flush();
}

pub fn serve(
    handler: impl Fn(&str, &str) -> Vec<u8> + Send + Sync + 'static,
) -> Result<Server, std::io::Error> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let log = Arc::new(Mutex::new(Vec::new()));
    let (handler, seen) = (Arc::new(handler), Arc::clone(&log));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (handler, seen) = (Arc::clone(&handler), Arc::clone(&seen));
            std::thread::spawn(move || answer(stream, &*handler, &seen));
        }
    });
    Ok(Server { origin, log })
}

impl Server {
    pub fn requests(&self) -> Vec<String> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }
    pub fn paths(&self) -> Vec<String> {
        let first = |r: &String| r.split(' ').next().unwrap_or_default().to_owned();
        self.requests().iter().map(first).collect()
    }
}

pub fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    format!("{out}\r\n{body}").into_bytes()
}

/// No Content-Length: the body ends when the connection does.
pub fn stream(body: &str) -> Vec<u8> {
    format!("HTTP/1.1 200 X\r\nConnection: close\r\n\r\n{body}").into_bytes()
}

pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str, config: &str) -> Result<Self, std::io::Error> {
        let p = std::env::temp_dir().join(format!("wfhttp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p)?;
        std::fs::write(p.join("crawl.toml"), config)?;
        Ok(Self(p))
    }
    pub fn run(&self) -> Result<(i32, String), Box<dyn std::error::Error>> {
        let out = crate::own_home::command(env!("CARGO_BIN_EXE_writfold-crawl"))
            .args(["run", "--config"])
            .arg(self.0.join("crawl.toml"))
            .arg("--store")
            .arg(self.0.join("store"))
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        Ok((out.status.code().unwrap_or(-1), text))
    }
    pub fn report(&self) -> Result<Report, Box<dyn std::error::Error>> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.0.join("store/reports"))?
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        let last = files.pop().ok_or("no report in store/reports")?;
        Ok(Report::parse(&std::fs::read(last)?)?)
    }
    pub fn count(&self, word: &str) -> Result<usize, Box<dyn std::error::Error>> {
        Ok(self
            .report()?
            .outcomes
            .iter()
            .filter(|o| o.outcome == word)
            .count())
    }
    pub fn everything(&self) -> String {
        let mut all = String::new();
        let mut stack = vec![self.0.join("store")];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                match e.path().is_dir() {
                    true => stack.push(e.path()),
                    false => all.push_str(&String::from_utf8_lossy(
                        &std::fs::read(e.path()).unwrap_or_default(),
                    )),
                }
            }
        }
        all
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn config(origins: &[&str], seeds: &[&str], extra: &str) -> String {
    let allow: Vec<String> = origins.iter().map(|o| format!("\"{o}\"")).collect();
    let mut text = format!(
        "schema = \"writfold-crawl/1\"\nallow = [{}]\ndefault_ttl = \"1d\"\n{extra}\n",
        allow.join(", ")
    );
    for (i, s) in seeds.iter().enumerate() {
        text.push_str(&format!("[seed.s{i}]\nurl = \"{s}\"\n"));
    }
    text
}
