//! axum: /ws streams core snapshots and accepts {"mode":"live"|"replay"}; /health; static page.
use crate::core_thread::Mode;
use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::get;
use serde::Deserialize;
use tokio::sync::{broadcast, watch};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct App {
    snapshots: broadcast::Sender<String>,
    mode: watch::Sender<Mode>,
}

#[derive(Deserialize)]
struct Command {
    mode: Mode,
}

pub async fn serve(
    addr: &str,
    web_dir: &str,
    snapshots: broadcast::Sender<String>,
    mode: watch::Sender<Mode>,
) -> anyhow::Result<()> {
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws", get(upgrade))
        .fallback_service(ServeDir::new(web_dir))
        .with_state(App { snapshots, mode });
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!("serving on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn upgrade(ws: WebSocketUpgrade, State(app): State<App>) -> Response {
    ws.on_upgrade(move |socket| client(socket, app))
}

async fn client(mut socket: WebSocket, app: App) {
    let mut rx = app.snapshots.subscribe();
    loop {
        tokio::select! {
            snap = rx.recv() => match snap {
                Ok(s) => if socket.send(Message::text(s)).await.is_err() { return },
                // A slow client skips frames instead of stalling everyone.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(c) = serde_json::from_str::<Command>(&t) {
                        app.mode.send_replace(c.mode);
                    }
                }
                Some(Ok(_)) => {}
                _ => return,
            },
        }
    }
}
