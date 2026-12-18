# qxv-chat

Messenger backend for **QXV — Quantum X Vault**: E2E chat with money-in-chat.

> Stage 0: axum HTTP + WebSocket broadcast with validation + idempotency. Stage 2: ML-KEM + ML-DSA E2E encryption, Chainalysis screening, PostgreSQL, L3 confirmation, real money sending via SDK -> chain.

## Status

🟡 **Stage 0 (Foundation).** Validated HTTP endpoints + WebSocket broadcast + in-memory idempotency. E2E encryption, sanctions screening, PostgreSQL, L3 confirmation — Stage 2+.

## Endpoints

| Method | Path | Purpose | Status |
|--------|------|---------|--------|
| GET | `/health` | Service health | ✅ |
| POST | `/messages` | Send message (text/photo/circle/voice) | ✅ validated + broadcast |
| POST | `/money` | Send coins in chat (QXV / wQXV / QC20) | ✅ validated + broadcast |
| GET | `/ws` | WebSocket for real-time messages | ✅ broadcast |

## Messages

**Request:**

~~~json
{
  "message_id": "m-1",
  "chat_id": "c-1",
  "sender": "@alex",
  "content_type": "text",
  "content": "hello"
}
~~~

**Supported `content_type`:** `text`, `photo`, `circle`, `voice`.

**Response:**

~~~json
{ "status": "ok", "message_id": "m-1", "reason": null }
~~~

**Idempotency:** duplicate `message_id` returns `{ status: "duplicate", reason: "already_processed" }`.

**Broadcast:** every accepted message is sent to all `/ws` subscribers as JSON:

~~~json
{
  "type": "message",
  "message_id": "m-1",
  "chat_id": "c-1",
  "sender": "@alex",
  "content_type": "text",
  "content": "hello"
}
~~~

## Money-in-chat

**Request:**

~~~json
{
  "tx_id": "t-1",
  "chat_id": "c-1",
  "from": "@alex",
  "to": "@bob",
  "amount": "500000000000000000",
  "token": "QXV"
}
~~~

**Validation:**

- `amount` must be positive integer (u128 decimal string, attoQXV).
- `to` must start with `@` (the `@мама`-as-label rule: **the system never searches global registry for literal `@мама`** — it's a label bound to a specific `@name` or address in the user's address book).
- `token` must be one of `QXV`, `wQXV`, `QC20`.

**Response:**

~~~json
{
  "status": "pending",
  "tx_id": "t-1",
  "tx_hash": "0x...",
  "reason": null
}
~~~

**Broadcast:** `{ "type": "money_sent", "tx_id", "chat_id", "from", "to", "amount", "token", "tx_hash" }`.

**L3 confirmation (Stage 2):** every money send requires a confirmation screen (large text + button), even if voice-initiated. **Voice is input, not authorization.** See `qxv-docs/docs/18-security.md`.

## WebSocket

Connect to `/ws`. Server broadcasts all accepted messages and money events. Client may send anything — server ignores incoming frames (Stage 0: receive-only broadcast; Stage 2 adds subscriptions, E2E key exchange, presence).

## Quick start

~~~bash
cargo build
BIND_ADDR=0.0.0.0:8082 cargo run
cargo test
~~~

## Tests

**13 tests passed:**

- `health_returns_ok` — `/health` returns ok + version
- `post_message_valid` — valid text message -> status `ok`
- `post_message_unsupported_content_type` — unknown type -> rejected
- `post_message_missing_field_422` — missing fields -> 422 (serde)
- `post_money_valid` — valid QXV send -> pending + tx_hash
- `post_money_invalid_amount_zero` — 0 -> declined (`invalid_amount`)
- `post_money_invalid_amount_non_numeric` — "abc" -> declined
- `post_money_invalid_destination_no_at` — "bob" without @ -> declined (`invalid_destination`)
- `post_money_unsupported_token` — "DOGE" -> declined (`unsupported_token`)
- `post_money_wqxv_token_ok` — wQXV accepted -> pending
- `post_money_qc20_token_ok` — QC20 accepted -> pending
- `post_money_missing_field_422` — missing fields -> 422
- `post_message_idempotency_within_instance` — duplicate `message_id` -> `duplicate` + `already_processed`

## Architecture

See [qxv-docs/docs/20-chat.md](https://github.com/QXVault/qxv-docs/blob/main/docs/20-chat.md).

**Stage 2+ roadmap:**

- **E2E encryption:** ML-KEM (key exchange) + ML-DSA (signatures) — see [qxv-docs/docs/20-chat.md](https://github.com/QXVault/qxv-docs/blob/main/docs/20-chat.md)
- **Moderation:** Chainalysis / TRM Labs screening before money send, ML spam filter, QRNG arbitration
- **Persistence:** PostgreSQL (`messages_meta` stores only `content_hash`, never content)
- **L3 confirmation:** confirmation screen for every money send
- **Subscriptions:** per-chat subscriptions over WebSocket
- **Presence:** online/offline status
- **Money sending:** real QXV spend via `qxv-sdk` -> chain (not just broadcast)

## Related

- [`qxv-docs/docs/20-chat.md`](https://github.com/QXVault/qxv-docs/blob/main/docs/20-chat.md) — full chat spec
- [`qxv-docs/docs/18-security.md`](https://github.com/QXVault/qxv-docs/blob/main/docs/18-security.md) — L1-L2-L3 confirmation, `@мама` as label
- [`qxv-sdk`](https://github.com/QXVault/qxv-sdk) — client SDK (fiat, biometric, tx)
- [`qxv-fiat-gateway`](https://github.com/QXVault/qxv-fiat-gateway) — fiat gateway (NFC, on/off-ramp)

## License

MIT (to be added at testnet stage).
