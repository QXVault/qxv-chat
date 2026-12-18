//! API tests for QXV Chat.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use qxv_chat::app;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn get(path: &str) -> (StatusCode, Value) {
    let response = app()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

async fn post_json(path: &str, payload: Value) -> (StatusCode, Value) {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn health_returns_ok() {
    let (status, json) = get("/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "0.1.0");
}

// ---------- Messages ----------

#[tokio::test]
async fn post_message_valid() {
    let (status, json) = post_json(
        "/messages",
        json!({
            "message_id": "m-1",
            "chat_id": "c-1",
            "sender": "@alex",
            "content_type": "text",
            "content": "hello"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["message_id"], "m-1");
    assert!(json["reason"].is_null());
}

#[tokio::test]
async fn post_message_unsupported_content_type() {
    let (_, json) = post_json(
        "/messages",
        json!({
            "message_id": "m-2",
            "chat_id": "c-1",
            "sender": "@alex",
            "content_type": "hologram",
            "content": "..."
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "unsupported_content_type");
}

#[tokio::test]
async fn post_message_missing_field_422() {
    let (status, _) = post_json(
        "/messages",
        json!({
            "message_id": "m-3"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------- Money ----------

#[tokio::test]
async fn post_money_valid() {
    let (status, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-1",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "500000000000000000",
            "token": "QXV"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "pending");
    assert_eq!(json["tx_id"], "t-1");
    assert!(json["tx_hash"].is_string());
    assert!(json["reason"].is_null());
}

#[tokio::test]
async fn post_money_invalid_amount_zero() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-2",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "0",
            "token": "QXV"
        }),
    )
    .await;
    assert_eq!(json["status"], "declined");
    assert_eq!(json["reason"], "invalid_amount");
}

#[tokio::test]
async fn post_money_invalid_amount_non_numeric() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-3",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "abc",
            "token": "QXV"
        }),
    )
    .await;
    assert_eq!(json["status"], "declined");
    assert_eq!(json["reason"], "invalid_amount");
}

#[tokio::test]
async fn post_money_invalid_destination_no_at() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-4",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "bob",
            "amount": "100",
            "token": "QXV"
        }),
    )
    .await;
    assert_eq!(json["status"], "declined");
    assert_eq!(json["reason"], "invalid_destination");
}

#[tokio::test]
async fn post_money_unsupported_token() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-5",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "100",
            "token": "DOGE"
        }),
    )
    .await;
    assert_eq!(json["status"], "declined");
    assert_eq!(json["reason"], "unsupported_token");
}

#[tokio::test]
async fn post_money_wqxv_token_ok() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-6",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "1000",
            "token": "wQXV"
        }),
    )
    .await;
    assert_eq!(json["status"], "pending");
    assert!(json["tx_hash"].is_string());
}

#[tokio::test]
async fn post_money_qc20_token_ok() {
    let (_, json) = post_json(
        "/money",
        json!({
            "tx_id": "t-7",
            "chat_id": "c-1",
            "from": "@alex",
            "to": "@bob",
            "amount": "1000",
            "token": "QC20"
        }),
    )
    .await;
    assert_eq!(json["status"], "pending");
}

#[tokio::test]
async fn post_money_missing_field_422() {
    let (status, _) = post_json(
        "/money",
        json!({
            "tx_id": "t-8"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ---------- Idempotency (within one app instance) ----------

#[tokio::test]
async fn post_message_idempotency_within_instance() {
    // Note: app() creates a fresh state, so idempotency is per-app-instance.
    // We send twice via one shared router (cloned), which shares the same AppState.
    let router = app();

    let req = || {
        Request::builder()
            .method("POST")
            .uri("/messages")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "message_id": "m-idem-1",
                    "chat_id": "c-1",
                    "sender": "@alex",
                    "content_type": "text",
                    "content": "hello"
                })
                .to_string(),
            ))
            .unwrap()
    };

    // 1st send
    let r1 = router.clone().oneshot(req()).await.unwrap();
    assert_eq!(r1.status(), StatusCode::OK);
    let b1 = r1.into_body().collect().await.unwrap().to_bytes();
    let j1: Value = serde_json::from_slice(&b1).unwrap();
    assert_eq!(j1["status"], "ok");

    // 2nd send (same message_id) -> duplicate
    let r2 = router.oneshot(req()).await.unwrap();
    let b2 = r2.into_body().collect().await.unwrap().to_bytes();
    let j2: Value = serde_json::from_slice(&b2).unwrap();
    assert_eq!(j2["status"], "duplicate");
    assert_eq!(j2["reason"], "already_processed");
}
