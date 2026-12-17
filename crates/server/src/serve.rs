//! Wires the serve mode: feed task -> channel -> core thread -> broadcast -> websocket clients.
use crate::core_thread::{self, Config, Input, Mode};
use crossbeam_channel::Sender;
use feed::kraken;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Notify, broadcast, watch};

pub async fn run(
    cfg: Config,
    symbol: String,
    mode: Mode,
    data: String,
    addr: String,
    web: String,
) -> anyhow::Result<()> {
    let depth = cfg.depth;
    let (core_tx, core_rx) = crossbeam_channel::bounded(65_536);
    let (snap_tx, _) = broadcast::channel(16);
    let (mode_tx, mut mode_rx) = watch::channel(mode);
    let resync = Arc::new(Notify::new());

    let (out, rs) = (snap_tx.clone(), resync.clone());
    std::thread::Builder::new()
        .name("core".into())
        .spawn(move || core_thread::run(cfg, core_rx, out, rs))?;

    tokio::spawn(async move {
        loop {
            let mode = *mode_rx.borrow_and_update();
            if core_tx.send(Input::Reset(mode)).is_err() {
                return;
            }
            let source = async {
                match mode {
                    Mode::Live => live(&symbol, depth, &core_tx, &resync).await,
                    Mode::Replay => replay(&data, &core_tx).await,
                }
            };
            tokio::select! {
                r = source => if let Err(e) = r { eprintln!("{mode:?} source stopped: {e:#}"); tokio::time::sleep(Duration::from_secs(2)).await },
                _ = mode_rx.changed() => {}
            }
        }
    });

    crate::ws::serve(&addr, &web, snap_tx, mode_tx).await
}

/// Streams the live feed; reconnects (which brings a fresh snapshot) on drop or checksum mismatch.
async fn live(
    symbol: &str,
    depth: usize,
    tx: &Sender<Input>,
    resync: &Notify,
) -> anyhow::Result<()> {
    loop {
        let mut ws = kraken::connect(symbol, depth).await?;
        loop {
            tokio::select! {
                msg = kraken::next_text(&mut ws) => match msg? {
                    Some(raw) => tx.send(Input::Raw(raw))?,
                    None => break,
                },
                _ = resync.notified() => {
                    eprintln!("checksum mismatch; resubscribing");
                    break;
                }
            }
        }
    }
}

/// Plays a recording at 1x speed, looping forever. Each loop starts with the file's snapshot.
async fn replay(path: &str, tx: &Sender<Input>) -> anyhow::Result<()> {
    loop {
        let start = tokio::time::Instant::now();
        let mut first = None;
        for rec in feed::replay::read(path)? {
            let rec = rec?;
            let t0 = *first.get_or_insert(rec.recv_ns);
            let due = start + Duration::from_nanos(rec.recv_ns.saturating_sub(t0));
            if due > tokio::time::Instant::now() + Duration::from_millis(1) {
                tokio::time::sleep_until(due).await;
            }
            tx.send(Input::Raw(rec.raw))?;
        }
    }
}
