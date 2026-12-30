# JABAZ Queue Joiner — System Architecture

## 1. High-Level Ecosystem

JABAZ Queue Joiner is a multi-platform, modular architecture connecting Windows Desktop (Tauri 2 + React + Rust + SQLite), Android Mobile (Kotlin + Jetpack Compose + Material 3), and an optional self-hosted Authorized Discord Bot Relay (`jabaz-bot-relay`) over unified contracts and schemas.

```mermaid
flowchart LR
    DiscordGW["Discord Gateway v10 (Bot Token)"] --> Relay["services/discord (jabaz-bot-relay)"]
    Relay -->|"REST + WebSocket (/api/v1/ws, /sync)"| Desktop["Windows Desktop (Tauri 2 + Rust + SQLite)"]
    Relay -->|"REST + WebSocket + WorkManager"| Android["Android Mobile (Compose + Keystore AES-GCM)"]
    DiscordGW -.->|"Optional Direct Bot Mode"| Desktop
    OAuth["Discord OAuth2 PKCE (identify only)"] --> Desktop
    OAuth --> Android
    Desktop -->|"HTTPS Official Queue URL / Operator API"| QueueDest["Official Queue Destination"]
    Android -->|"Chrome Custom Tabs / Action Notification"| QueueDest
    CPS["Isolated Local CPS Benchmark (1-1000 CPS)"]
```

## 2. Repository Layout

- `shared/models/` — Canonical domain models (`jabaz-models.schema.json`), Rust crate (`jabaz-models`), TypeScript types, and Kotlin `@Serializable` models shared directly across Desktop, Relay, and Android.
- `shared/contracts/` — OpenAPI 3.1 & WebSocket specifications (`api-contracts.yaml`), REST/WS/Tauri IPC contracts across Rust, TypeScript, and Kotlin.
- `services/queue-monitor/` — Stateless & stateful announcement evaluation engine: keyword/negation classification, component/embed URL extraction priority, HTTPS & domain allowlist filtering, SHA-256 `idempotency_key` deduplication, and bounded exponential backoff math.
- `services/discord/` — Discord OAuth2 PKCE challenge/state store (`S256` + CSPRNG + constant-time verification), loopback HTTP listener, Discord Gateway v10 Bot client (`GUILDS | GUILD_MESSAGES | MESSAGE_CONTENT`), REST permission probes, and `jabaz-bot-relay` Axum HTTP/WS server.
- `services/event-engine/` — AES-256-GCM + Windows DPAPI `EncryptedVault`, SQLite WAL repository (`SqliteRepository`), legitimate rate-limited `JoinCoordinator`, Bot Relay streaming/sync client, and physically isolated `CpsBenchmarkEngine`.
- `apps/desktop/` — Tauri 2 + React 19 + TypeScript application with Windows System Tray, Minimize-to-Tray, Start with Windows (`tauri-plugin-autostart`), Native Notifications, SQLite persistence, and live Diagnostics.
- `apps/android/` — Native Kotlin + Jetpack Compose Material 3 mobile application with 9 dedicated mobile screens, `AndroidKeyStore` AES-256-GCM credential encryption, Chrome Custom Tabs PKCE OAuth2, Notification Channels, optional user-enabled Foreground Service (`dataSync`), and battery-efficient `WorkManager` polling.
- `tests/` — Rust integration test suite and cross-language contract parity + CPS isolation verifier.

## 3. Compliance & Boundary Separation

1. **OAuth2 vs Bot Separation**: User OAuth2 login requests strictly minimal `identify` scope via PKCE (`S256`). Normal OAuth2 login never reads Discord guild channel messages; queue announcement monitoring requires an explicitly authorized Discord Bot invited to the guild with `View Channel`, `Read Message History`, and `Message Content Intent`.
2. **Legitimate Auto-Join Only**: Automatic joining opens the official queue entry URL (`https://...`) or invokes a documented operator REST API once per unique queue opening, enforcing persistent `idempotency_key` deduplication, configurable cooldowns, and `Retry-After` rate-limit compliance.
3. **Isolated CPS Benchmark**: The 1–1000 CPS benchmark module lives in separate modules (`services/event-engine/src/cps_benchmark.rs` and `com.jabaz.queuejoiner.cps`) with zero access to Discord, Queue Monitor, or Join pipelines, verified by automated static checks.
