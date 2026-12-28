//! `writfold-crawl run --config crawl.toml --store DIR --out DIR [--offline] [--world FILE]`
//!
//! Fetches a declared list of seeds into a snapshot store (the layout
//! `observe --snapshot` writes) and writes `report.json`. Exit 0: every seed
//! kept or reused. Exit 2: something unavailable, denied, gone or not
//! examined. Exit 3: a bad config, a conflict on write, a damaged store.
//! Seeds come from the network (`net`: allowlist, robots.txt, size and time
//! caps, redirects judged against the allowlist), from `--world` (a file of
//! responses, no network is opened), or `--offline` uses only what the store
//! holds.
#![forbid(unsafe_code)]

mod world;

use writfold_fetch::{config, fetch, net, run};

use clap::Parser;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tauten::cap::{HttpEndpoint, RedirectPolicy, WallClock, WriteDir};
use writfold_core::crawl::{self, Exit, Outcome};
use writfold_fetch::url;
use writfold_sources::snapshot::Report;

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
    /// Fetch the seeds of a config into a store.
    Run {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        out: PathBuf,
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

/// Mint origin-pinned HTTP capabilities and output directory authority at
/// startup (`TAU-S050`, Sovel A54/A62).
#[tauten::startup]
fn mint_caps(
    origins: &[String],
    out: &std::path::Path,
) -> Result<(Vec<HttpEndpoint>, WallClock, WriteDir), String> {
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
    let out_dir = WriteDir::open(out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok((endpoints, WallClock::system(), out_dir))
}

fn load(args: &Command) -> Result<(config::Config, Option<world::World>), String> {
    let Command::Run { config, world, .. } = args;
    let text = std::fs::read_to_string(config).map_err(|e| format!("{}: {e}", config.display()))?;
    let cfg = config::parse(&text)?;
    let world = match world {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(world::World::parse(&bytes)?)
        }
        None => None,
    };
    Ok((cfg, world))
}

fn execute(args: &Command) -> Result<Exit, String> {
    let (cfg, world) = load(args)?;
    let Command::Run {
        store,
        out,
        offline,
        ..
    } = args;
    let (endpoints, clock, out_dir) = mint_caps(&cfg.allow, out)?;
    let now = world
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
        store,
        net: source,
        offline: *offline,
        now,
    };
    let done = runner.all();
    let outcomes: Vec<Outcome> = done.iter().map(|(o, _)| *o).collect();
    let not_examined = done
        .iter()
        .filter(|(o, _)| *o == Outcome::NotExamined)
        .map(|(_, r)| r.locator.clone())
        .collect();
    let report = Report::new(done.into_iter().map(|(_, r)| r).collect(), not_examined);
    out_dir
        .write("report.json", report.to_bytes())
        .map_err(|e| format!("{}: {e}", out.join("report.json").display()))?;
    Ok(crawl::exit(&outcomes))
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
        Ok(Exit::Whole) => ExitCode::SUCCESS,
        Ok(Exit::Incomplete) => ExitCode::from(2),
        Ok(Exit::Error) => ExitCode::from(3),
        Err(why) => {
            eprintln!("writfold-crawl: {why}");
            ExitCode::from(3)
        }
    }
}
