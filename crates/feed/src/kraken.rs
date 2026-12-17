use anyhow::{Context, Result, bail};
use book::checksum::checksum;
use book::l2::L2Book;
use book::{Price, Qty, Side};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub const URL: &str = "wss://ws.kraken.com/v2";
const HOST: &str = "ws.kraken.com";

/// Decimal places Kraken uses for a pair. BTC/USD is price 1, qty 8.
#[derive(Clone, Copy, Debug)]
pub struct Precision {
    pub price: u32,
    pub qty: u32,
}

/// One parsed `book` message.
#[derive(Debug, PartialEq)]
pub struct BookMsg {
    pub snapshot: bool,
    pub bids: Vec<(Price, Qty)>,
    pub asks: Vec<(Price, Qty)>,
    pub checksum: u32,
}

/// Exact decimal text -> integer units at `decimals` places. Rejects anything that would lose digits.
pub fn to_units(text: &str, decimals: u32) -> Result<u64> {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let frac = frac.trim_end_matches('0');
    if frac.len() > decimals as usize
        || int.is_empty()
        || !(int.bytes().chain(frac.bytes())).all(|b| b.is_ascii_digit())
    {
        bail!("cannot convert {text:?} to {decimals} decimals");
    }
    let digits = format!("{int}{frac:0<width$}", width = decimals as usize);
    digits
        .parse()
        .with_context(|| format!("overflow converting {text:?}"))
}

fn levels(v: &Value, p: Precision) -> Result<Vec<(Price, Qty)>> {
    let Some(arr) = v.as_array() else {
        return Ok(vec![]);
    };
    arr.iter()
        .map(|l| {
            // arbitrary_precision keeps the number's original text.
            let price = to_units(&l["price"].to_string(), p.price)? as Price;
            let qty = to_units(&l["qty"].to_string(), p.qty)?;
            Ok((price, qty))
        })
        .collect()
}

/// Parses a raw message. Returns None for anything that is not book data (acks, heartbeats, status).
pub fn parse(raw: &str, p: Precision) -> Result<Option<BookMsg>> {
    let v: Value = serde_json::from_str(raw)?;
    if v["channel"] != "book" {
        return Ok(None);
    }
    let snapshot = match v["type"].as_str() {
        Some("snapshot") => true,
        Some("update") => false,
        _ => return Ok(None),
    };
    let d = &v["data"][0];
    let checksum = d["checksum"].to_string().parse().context("checksum")?;
    Ok(Some(BookMsg {
        snapshot,
        bids: levels(&d["bids"], p)?,
        asks: levels(&d["asks"], p)?,
        checksum,
    }))
}

/// Applies a message and returns whether our checksum matches Kraken's.
pub fn apply(book: &mut L2Book, m: &BookMsg) -> bool {
    if m.snapshot {
        book.clear();
    }
    for &(px, q) in &m.bids {
        book.set(Side::Buy, px, q);
    }
    for &(px, q) in &m.asks {
        book.set(Side::Sell, px, q);
    }
    book.truncate();
    checksum(book) == m.checksum
}

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connects (through HTTPS_PROXY if set) and subscribes to the book channel.
pub async fn connect(symbol: &str, depth: usize) -> Result<Ws> {
    let tcp = match std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("https_proxy")) {
        Ok(proxy) => tunnel(&proxy).await?,
        Err(_) => TcpStream::connect((HOST, 443)).await?,
    };
    let (mut ws, _) = tokio_tungstenite::client_async_tls(URL, tcp).await?;
    let sub = json!({"method": "subscribe", "params": {"channel": "book", "symbol": [symbol], "depth": depth}});
    ws.send(Message::text(sub.to_string())).await?;
    Ok(ws)
}

/// HTTP CONNECT tunnel to Kraken through an http:// proxy.
async fn tunnel(proxy: &str) -> Result<TcpStream> {
    let addr = proxy.trim_start_matches("http://").trim_end_matches('/');
    let mut s = TcpStream::connect(addr)
        .await
        .with_context(|| format!("proxy {addr}"))?;
    s.write_all(format!("CONNECT {HOST}:443 HTTP/1.1\r\nHost: {HOST}:443\r\n\r\n").as_bytes())
        .await?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    r.read_line(&mut line).await?;
    if !line.split_whitespace().nth(1).is_some_and(|c| c == "200") {
        bail!("proxy refused CONNECT: {}", line.trim());
    }
    while line != "\r\n" {
        line.clear();
        if r.read_line(&mut line).await? == 0 {
            bail!("proxy closed during CONNECT");
        }
    }
    Ok(r.into_inner())
}

/// Next text frame, skipping pings and other frames.
pub async fn next_text(ws: &mut Ws) -> Result<Option<String>> {
    while let Some(m) = ws.next().await {
        if let Message::Text(t) = m? {
            return Ok(Some(t.to_string()));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Precision = Precision { price: 1, qty: 8 };

    #[test]
    fn units() {
        assert_eq!(to_units("45285.2", 1).unwrap(), 452_852);
        assert_eq!(to_units("0.001", 8).unwrap(), 100_000);
        assert_eq!(to_units("3", 8).unwrap(), 300_000_000);
        assert_eq!(to_units("1.50", 1).unwrap(), 15);
        assert!(to_units("1.05", 1).is_err());
        assert!(to_units("1e-5", 8).is_err());
    }

    #[test]
    fn parses_update_keeping_exact_digits() {
        let raw = r#"{"channel":"book","type":"update","data":[{"symbol":"BTC/USD","bids":[{"price":45283.5,"qty":0.10000000}],"asks":[],"checksum":3310070434,"timestamp":"2023-10-06T17:35:55.440295Z"}]}"#;
        let m = parse(raw, P).unwrap().unwrap();
        assert_eq!(
            m,
            BookMsg {
                snapshot: false,
                bids: vec![(452_835, 10_000_000)],
                asks: vec![],
                checksum: 3_310_070_434
            }
        );
        assert!(parse(r#"{"channel":"heartbeat"}"#, P).unwrap().is_none());
    }
}
