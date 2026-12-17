use anyhow::Result;
use book::l2::L2Book;
use clap::{Parser, Subcommand};
use feed::kraken::{self, Precision};
use std::time::Duration;

mod core_thread;
mod loadtest;
mod serve;
mod ws;

#[derive(Parser)]
#[command(about = "Limit order book driven by Kraken's public book feed")]
struct Cli {
    #[arg(long, default_value = "BTC/USD", global = true)]
    symbol: String,
    #[arg(long, default_value_t = 100, global = true)]
    depth: usize,
    /// Price decimals for the pair (BTC/USD: 1).
    #[arg(long, default_value_t = 1, global = true)]
    price_decimals: u32,
    /// Qty decimals for the pair (BTC/USD: 8).
    #[arg(long, default_value_t = 8, global = true)]
    qty_decimals: u32,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Follow the live feed and report checksum mismatches.
    Live {
        /// Stop after this many seconds (0 = run until Ctrl-C).
        #[arg(long, default_value_t = 0)]
        secs: u64,
    },
    /// Record raw feed messages to a .jsonl file.
    Record {
        out: String,
        #[arg(long, default_value_t = 300)]
        secs: u64,
    },
    /// Rebuild the book from a recording and verify every checksum.
    Replay { path: String },
    /// Run the live view: core thread, feed (live or replay) and the web server.
    Serve {
        /// Starting source; the page can switch it.
        #[arg(long, value_enum, default_value_t = core_thread::Mode::Replay)]
        mode: core_thread::Mode,
        /// Recording used in replay mode (looped at 1x speed).
        #[arg(long, default_value = "data/btcusd-5min.jsonl")]
        data: String,
        #[arg(long, env = "ADDR", default_value = "0.0.0.0:8080")]
        addr: String,
        #[arg(long, default_value = "web")]
        web: String,
        /// Synthetic orders per second fed to the matching engine.
        #[arg(long, default_value_t = 5_000)]
        rate: u64,
    },
    /// Drive the matching engine with seeded synthetic flow and report throughput and latency.
    Loadtest {
        #[arg(long, value_enum, default_value_t = loadtest::Engine::Btree)]
        engine: loadtest::Engine,
        #[arg(long, default_value_t = 2_000_000)]
        ops: usize,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
}

#[derive(Default, Debug)]
struct Stats {
    msgs: u64,
    checked: u64,
    mismatches: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let p = Precision {
        price: cli.price_decimals,
        qty: cli.qty_decimals,
    };
    if let Cmd::Loadtest { engine, ops, seed } = cli.cmd {
        loadtest::run(engine, ops, seed);
        return Ok(());
    }
    if let Cmd::Serve {
        mode,
        data,
        addr,
        web,
        rate,
    } = cli.cmd
    {
        let cfg = core_thread::Config {
            precision: p,
            depth: cli.depth,
            rate,
            seed: 42,
        };
        return serve::run(cfg, cli.symbol, mode, data, addr, web).await;
    }
    let p = Precision {
        price: cli.price_decimals,
        qty: cli.qty_decimals,
    };
    let mut book = L2Book::new(cli.depth);
    let mut stats = Stats::default();
    match cli.cmd {
        Cmd::Loadtest { .. } | Cmd::Serve { .. } => unreachable!(),
        Cmd::Replay { path } => {
            for rec in feed::replay::read(&path)? {
                check(&mut book, &mut stats, &rec?.raw, p)?;
            }
        }
        Cmd::Record { out, secs } => {
            let mut rec = feed::recorder::Recorder::create(&out).await?;
            let mut ws = kraken::connect(&cli.symbol, cli.depth).await?;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
            while let Ok(Ok(Some(raw))) =
                tokio::time::timeout_at(deadline, kraken::next_text(&mut ws)).await
            {
                rec.write(&raw).await?;
                check(&mut book, &mut stats, &raw, p)?;
            }
            rec.finish().await?;
        }
        Cmd::Live { secs } => {
            let secs = if secs == 0 { u64::MAX / 4 } else { secs };
            let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
            // Reconnect + resync: a fresh subscription always starts with a snapshot.
            while tokio::time::Instant::now() < deadline {
                let mut ws = match kraken::connect(&cli.symbol, cli.depth).await {
                    Ok(ws) => ws,
                    Err(e) => {
                        eprintln!("connect failed: {e:#}; retrying in 2s");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                };
                loop {
                    let raw =
                        match tokio::time::timeout_at(deadline, kraken::next_text(&mut ws)).await {
                            Err(_) => break,
                            Ok(Ok(Some(raw))) => raw,
                            Ok(r) => {
                                eprintln!("feed dropped ({:?}); resubscribing", r.err());
                                break;
                            }
                        };
                    let before = stats.mismatches;
                    check(&mut book, &mut stats, &raw, p)?;
                    if stats.mismatches > before {
                        eprintln!("checksum mismatch; resubscribing for a fresh snapshot");
                        break;
                    }
                }
            }
        }
    }
    println!(
        "messages={} checksums_checked={} mismatches={}",
        stats.msgs, stats.checked, stats.mismatches
    );
    if stats.mismatches > 0 {
        std::process::exit(1);
    }
    Ok(())
}

fn check(book: &mut L2Book, stats: &mut Stats, raw: &str, p: Precision) -> Result<()> {
    stats.msgs += 1;
    if let Some(m) = kraken::parse(raw, p)? {
        stats.checked += 1;
        if !kraken::apply(book, &m) {
            stats.mismatches += 1;
        }
    }
    Ok(())
}
