use anyhow::{Context, Result};
use serde_json::Value;
use std::io::BufRead;

/// One recorded line: receive time and the raw exchange message.
pub struct Recorded {
    pub recv_ns: u64,
    pub raw: String,
}

/// Reads a recorder .jsonl file in order. Pacing (1x / 10x) is the caller's job.
pub fn read(path: &str) -> Result<impl Iterator<Item = Result<Recorded>>> {
    let f = std::fs::File::open(path).with_context(|| format!("open {path}"))?;
    Ok(std::io::BufReader::new(f).lines().map(|line| {
        let v: Value = serde_json::from_str(&line?)?;
        let recv_ns = v["recv_ns"].to_string().parse().context("recv_ns")?;
        Ok(Recorded {
            recv_ns,
            raw: v["msg"].to_string(),
        })
    }))
}
