use anyhow::Result;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncWriteExt, BufWriter};

/// Writes one line per raw message: `{"recv_ns":<unix ns>,"msg":<raw json>}`.
pub struct Recorder {
    out: BufWriter<tokio::fs::File>,
}

impl Recorder {
    pub async fn create(path: &str) -> Result<Self> {
        Ok(Self {
            out: BufWriter::new(tokio::fs::File::create(path).await?),
        })
    }

    pub async fn write(&mut self, raw: &str) -> Result<()> {
        let ns = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        // raw is a complete JSON document from the exchange, so it embeds as-is.
        self.out
            .write_all(format!("{{\"recv_ns\":{ns},\"msg\":{}}}\n", raw.trim()).as_bytes())
            .await?;
        Ok(())
    }

    pub async fn finish(mut self) -> Result<()> {
        Ok(self.out.flush().await?)
    }
}
