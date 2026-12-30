//! `writfold-crawl run --config crawl.toml --store DIR [--seeds FILE] [--offline] [--world FILE]`
//!
//! Fetches a flat list of public pages into a snapshot store and writes a
//! `writfold-crawl-report/2` file into `<store>/reports/<started>-<8hex>.json`.
//! Exit 0: every seed kept, reused or confirmed. Exit 1: a source said gone.
//! Exit 2: something unavailable, denied or left over (or empty seed list).
//! Exit 3: a bad config or owed list, a conflict on write, a damaged store.
#![forbid(unsafe_code)]

mod world;

use writfold_fetch::{config, fetch, net, run, store, url};

use clap::Parser;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tauten::cap::{HttpEndpoint, RedirectPolicy, WallClock};
use writfold_core::crawl::{self, Gate, Item, ReportFacts, Stop, Verdict};
use writfold_sources::instant;
use writfold_sources::snapshot::{OwedList, Report, ReportMeta, sha256_hex};

const BY: &str = concat!("writfold-crawl ", env!("CARGO_PKG_VERSION"));

#[derive(Parser)]
#[command(
    name = "writfold-crawl",
    version,
    about = "Writfold crawler",
    after_help = "`writfold-crawl --licenses` prints the licenses of the software it contains."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Fetch the seeds of a config (or an owed list via --seeds) into a store.
    Run {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        store: PathBuf,
        /// Owed list (`<source> <locator>` per line) supplying the seeds.
        #[arg(long)]
        seeds: Option<PathBuf>,
        /// Never fetch: reuse what the store holds.
        #[arg(long)]
        offline: bool,
        /// Responses and a clock, from a file, instead of the network.
        #[arg(long)]
        world: Option<PathBuf>,
    },
}

/// The license notices of what the three released binaries link (#1275).
const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES");

fn now(clock: &WallClock) -> i64 {
    clock
        .now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Mint origin-pinned HTTP capabilities and wall clock at startup
/// (`TAU-S050`, Sovel A54/A62).
#[tauten::startup]
fn mint_caps(origins: &[String]) -> Result<(Vec<HttpEndpoint>, WallClock), String> {
    let mut endpoints = Vec::with_capacity(origins.len());
    for origin in origins {
        let (scheme, host, port) =
            url::parse_origin(origin).ok_or_else(|| format!("invalid origin `{origin}`"))?;
        let ep = HttpEndpoint::new(
            scheme,
            host,
            port,
            RedirectPolicy::SameOriginMaxHops(net::HOPS_CAP),
        )
        .map_err(|e| e.to_string())?;
        endpoints.push(ep);
    }
    Ok((endpoints, WallClock::system()))
}

fn apply_seeds(cfg: &mut config::Config, path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let owed = OwedList::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut ttl_by_url: HashMap<String, Option<String>> =
        cfg.seeds.drain(..).map(|s| (s.url, s.ttl)).collect();
    let mut next = Vec::with_capacity(owed.keys.len());
    for k in owed.keys {
        if k.source != cfg.source {
            return Err(format!(
                "{}: seed source `{}` does not match config source `{}`",
                path.display(),
                k.source,
                cfg.source
            ));
        }
        let canon = url::key(&k.locator)?;
        if !cfg.allow.iter().any(|o| o == url::origin(&canon)) {
            return Err(format!("{canon} is outside the allowlist"));
        }
        let ttl = ttl_by_url.remove(&canon).flatten();
        next.push(config::Seed { url: canon, ttl });
    }
    cfg.seeds = next;
    Ok(())
}

fn load(args: &Command) -> Result<(config::Config, String, Option<world::World>), String> {
    let Command::Run {
        config,
        seeds,
        world,
        ..
    } = args;
    let raw = std::fs::read(config).map_err(|e| format!("{}: {e}", config.display()))?;
    let config_digest = format!("sha256:{}", sha256_hex(&raw));
    let text = std::str::from_utf8(&raw).map_err(|_| format!("{}: not UTF-8", config.display()))?;
    let mut cfg = config::parse_with_seeds(text, seeds.is_none())?;
    if let Some(seeds_path) = seeds {
        apply_seeds(&mut cfg, seeds_path)?;
    }
    let world = match world {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(world::World::parse(&bytes)?)
        }
        None => None,
    };
    Ok((cfg, config_digest, world))
}

fn exit_for(derived: Verdict, gate_verdict: Gate) -> u8 {
    match (gate_verdict, derived) {
        (Gate::Pass, _) => 0,
        (Gate::Unknown, _) => 2,
        (Gate::Fail, Verdict::Violated | Verdict::Gone) => 1,
        (Gate::Fail, _) => 3,
    }
}

fn judge_run(cfg: &config::Config, done: &run::RunResult) -> (Verdict, Gate) {
    let mut key_ids: HashMap<&str, u64> = HashMap::new();
    let mut owed_ids: Vec<u64> = Vec::with_capacity(cfg.seeds.len());
    for s in &cfg.seeds {
        let next = key_ids.len() as u64;
        let id = *key_ids.entry(s.url.as_str()).or_insert(next);
        owed_ids.push(id);
    }
    let items: Vec<Item> = done
        .outcomes
        .iter()
        .map(|(outcome, row)| {
            let next = key_ids.len() as u64;
            let id = *key_ids.entry(row.locator.as_str()).or_insert(next);
            Item {
                key: id,
                outcome: *outcome,
                named: true,
                bytes: true,
                dated: true,
                fresh: true,
                bare: true,
            }
        })
        .collect();
    let base_facts = ReportFacts {
        may: false,
        left: done.left.len() as u64,
        stop: Stop::Done,
        blocking: 0,
        claimed: Verdict::Whole,
        titled: true,
    };
    let derived = crawl::derive(&owed_ids, &items, &base_facts);
    let gate_verdict = crawl::gate(
        &owed_ids,
        &items,
        &ReportFacts {
            claimed: derived,
            ..base_facts
        },
    );
    (derived, gate_verdict)
}

fn execute(args: &Command) -> Result<u8, String> {
    let (cfg, config_digest, world) = load(args)?;
    let Command::Run {
        store: store_dir,
        offline,
        ..
    } = args;
    let (endpoints, clock) = mint_caps(&cfg.allow)?;
    let started_at = world
        .as_ref()
        .and_then(|w| w.now)
        .unwrap_or_else(|| now(&clock));
    let net = net::Net::new(&endpoints, cfg.max_bytes, cfg.timeout);
    let source: Option<&dyn fetch::Fetch> = match (&world, offline) {
        (Some(w), _) => Some(w),
        (None, false) => Some(&net),
        (None, true) => None,
    };
    let runner = run::Run {
        cfg: &cfg,
        store: store_dir,
        net: source,
        offline: *offline,
        now: started_at,
    };
    let done = runner.all();
    let ended_at = match world.as_ref().and_then(|w| w.now) {
        Some(t) => t,
        None => now(&clock).max(started_at),
    };
    let (derived, gate_verdict) = judge_run(&cfg, &done);
    let started = instant::stamp(started_at);
    let ended = instant::stamp(ended_at);
    let report = Report::new(
        ReportMeta {
            by: BY.to_owned(),
            config: Some(config_digest.clone()),
            started: started.clone(),
            ended,
            stop: Stop::Done,
            claimed: derived,
        },
        done.outcomes.into_iter().map(|(_, r)| r).collect(),
        done.left,
        Vec::new(),
    );
    store::write_report(store_dir, &started, &config_digest, &report.to_bytes())?;
    Ok(exit_for(derived, gate_verdict))
}

#[tauten::startup]
fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--licenses"]) {
        return match std::io::stdout().lock().write_all(NOTICES.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let cli = Cli::parse();
    match execute(&cli.command) {
        Ok(code) => ExitCode::from(code),
        Err(why) => {
            eprintln!("writfold-crawl: {why}");
            ExitCode::from(3)
        }
    }
}
