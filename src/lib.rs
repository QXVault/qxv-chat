//! QXV Chat — E2E messenger with money-in-chat.
//!
//! Stage 0: HTTP endpoints with validation + WebSocket broadcast.
//! Stage 2: ML-KEM + ML-DSA E2E encryption, Chainalysis screening, PostgreSQL,
//!          L3 confirmation, on-chain money sending via SDK.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Sha3_256};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    pub tx: broadcast::Sender<String>,
    pub processed: Arc<Mutex<HashSet<String>>>,
}

impl Default for AppState {
    fn default() -> Self {
        let (tx, _) = broadcast::channel(128);
        Self {
            tx,
            processed: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

/// Build the Axum router with shared state.
pub fn app() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/messages", post(post_message))
        .route("/money", post(post_money))
        .route("/ws", get(ws_handler))
        .with_state(AppState::default())
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ---------- Messages ----------

#[allow(dead_code)]
#[derive(Deserialize)]
struct MessageRequest {
    message_id: String,
    chat_id: String,
    sender: String,
    content_type: String,
    content: String,
}

#[derive(Serialize)]
struct MessageResponse {
    status: &'static str,
    message_id: Option<String>,
    reason: Option<String>,
}

async fn post_message(
    State(state): State<AppState>,
    Json(req): Json<MessageRequest>,
) -> Json<MessageResponse> {
    // Idempotency
    let key = format!("msg:{}", req.message_id);
    {
        let mut processed = state.processed.lock().unwrap();
        if processed.contains(&key) {
            return Json(MessageResponse {
                status: "duplicate",
                message_id: Some(req.message_id),
                reason: Some("already_processed".to_string()),
            });
        }
        processed.insert(key);
    }

    // Validate content_type
    const CONTENT_TYPES: [&str; 4] = ["text", "photo", "circle", "voice"];
    if !CONTENT_TYPES.contains(&req.content_type.as_str()) {
        return Json(MessageResponse {
            status: "rejected",
            message_id: Some(req.message_id),
            reason: Some("unsupported_content_type".to_string()),
        });
    }

    // Broadcast
    let outbound = serde_json::json!({
        "type": "message",
        "message_id": req.message_id,
        "chat_id": req.chat_id,
        "sender": req.sender,
        "content_type": req.content_type,
        "content": req.content,
    });
    let _ = state.tx.send(outbound.to_string());

    Json(MessageResponse {
        status: "ok",
        message_id: Some(req.message_id),
        reason: None,
    })
}

// ---------- Money in chat ----------

#[allow(dead_code)]
#[derive(Deserialize)]
struct MoneyRequest {
    tx_id: String,
    chat_id: String,
    from: String,
    to: String,
    amount: String,
    token: String,
}

#[derive(Serialize)]
struct MoneyResponse {
    status: &'static str,
    tx_id: Option<String>,
    tx_hash: Option<String>,
    reason: Option<String>,
}

async fn post_money(
    State(state): State<AppState>,
    Json(req): Json<MoneyRequest>,
) -> Json<MoneyResponse> {
    // Idempotency
    let key = format!("money:{}", req.tx_id);
    {
        let mut processed = state.processed.lock().unwrap();
        if processed.contains(&key) {
            return Json(MoneyResponse {
                status: "duplicate",
                tx_id: Some(req.tx_id),
                tx_hash: None,
                reason: Some("already_processed".to_string()),
            });
        }
        processed.insert(key);
    }

    // Validate amount
    let amount_ok = req.amount.parse::<u128>().is_ok_and(|v| v > 0);
    if !amount_ok {
        return Json(MoneyResponse {
            status: "declined",
            tx_id: Some(req.tx_id),
            tx_hash: None,
            reason: Some("invalid_amount".to_string()),
        });
    }

    // Validate destination (must be @name)
    if !req.to.starts_with('@') {
        return Json(MoneyResponse {
            status: "declined",
            tx_id: Some(req.tx_id),
            tx_hash: None,
            reason: Some("invalid_destination".to_string()),
        });
    }

    // Validate token
    const TOKENS: [&str; 3] = ["QXV", "wQXV", "QC20"];
    if !TOKENS.contains(&req.token.as_str()) {
        return Json(MoneyResponse {
            status: "declined",
            tx_id: Some(req.tx_id),
            tx_hash: None,
            reason: Some("unsupported_token".to_string()),
        });
    }

    // Generate deterministic tx_hash (Stage 0; real spend goes via SDK -> chain)
    let tx_hash = sha3_256_hex(&format!(
        "money:{}:{}:{}:{}",
        req.tx_id, req.from, req.to, req.amount
    ));

    // Broadcast "money_sent" to subscribers
    let outbound = serde_json::json!({
        "type": "money_sent",
        "tx_id": req.tx_id,
        "chat_id": req.chat_id,
        "from": req.from,
        "to": req.to,
        "amount": req.amount,
        "token": req.token,
        "tx_hash": tx_hash,
    });
    let _ = state.tx.send(outbound.to_string());

    Json(MoneyResponse {
        status: "pending",
        tx_id: Some(req.tx_id),
        tx_hash: Some(tx_hash),
        reason: None,
    })
}

// ---------- WebSocket ----------

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let mut rx = state.tx.subscribe();
    let (mut sender, mut receiver) = socket.split();

    let mut send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if sender.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if matches!(msg, Message::Close(_)) {
                break;
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }
}

fn sha3_256_hex(input: &str) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(input.as_bytes());
    format!("0x{}", hex::encode(hasher.finalize()))
}
