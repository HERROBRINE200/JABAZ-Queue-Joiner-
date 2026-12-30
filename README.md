# JABAZ Queue Joiner

**JABAZ Queue Joiner** is a production-engineered, cross-platform Discord queue monitoring, compliant automatic join, and isolated CPS benchmarking ecosystem for **Windows Desktop** (`.exe` + NSIS installer) and **Android Mobile** (`.apk`).

## Key Capabilities

- **Discord OAuth2 PKCE Authentication**: Secure Authorization Code Flow (`S256` PKCE + 256-bit CSPRNG state + constant-time verification + single-use replay blocking + minimal `identify` scope). Never requests or stores Discord user passwords or personal user account tokens.
- **Authorized Discord Bot Queue Monitor**: Separates user login from server message access. Integrates with an authorized Discord Bot via the included `jabaz-bot-relay` service (recommended for Windows + Android multi-device sync) or Direct Bot Gateway on Windows, with guild/channel filters, negation-aware announcement classification, SHA-256 `idempotency_key` deduplication, and bounded exponential backoff reconnection.
- **Compliant Automatic Queue Join**: Immediately detects official queue entry URLs or documented operator API endpoints, validates HTTPS & domain allowlists, prevents duplicate joins per opening, enforces cooldowns and `Retry-After` rate limits, and handles Android background launch restrictions cleanly via actionable heads-up notifications.
- **Isolated CPS Benchmark Module (1–1000 CPS)**: Architecturally decoupled local benchmark supporting manual click/tap testing and local high-resolution timer cadence measurement (1–1000 CPS), reporting live/average/peak CPS, mean interval, p95 jitter, and stability %. Never interacts with Discord or external applications.
- **Windows Desktop Console (Tauri 2 + React + TypeScript + Rust + SQLite)**: Obsidian/cosmic-violet glassmorphism console, Windows DPAPI + AES-256-GCM encrypted credential vault, SQLite WAL persistence, System Tray, Minimize-to-Tray, Start with Windows autostart, and live Connection Diagnostics.
- **Android Mobile App (Kotlin + Jetpack Compose + Material 3)**: Dedicated 9-screen mobile UI (`Splash`, `Discord Login`, `Dashboard`, `Queue Monitoring`, `Auto-Join Settings`, `CPS Benchmark`, `Notification Settings`, `Activity History`, `Account Settings`), `AndroidKeyStore` AES-256-GCM storage, Android 8–15 Notification Channels, optional user-enabled Foreground Service (`dataSync`), battery-efficient `WorkManager` polling, and `ConnectivityManager` automatic reconnection.

## Repository Structure

```text
JABAZ-Queue-Joiner/
├── apps/
│   ├── desktop/          # Tauri 2 + React + TypeScript + Rust + SQLite
│   └── android/          # Kotlin + Jetpack Compose + Material 3
├── shared/
│   ├── contracts/        # OpenAPI/WS/IPC contracts (YAML, Rust, TS, Kotlin)
│   └── models/           # Canonical domain models & JSON Schema (Rust, TS, Kotlin)
├── services/
│   ├── discord/          # OAuth2 PKCE, Discord Gateway v10 Bot & jabaz-bot-relay
│   ├── queue-monitor/    # Queue state machine, URL extraction, deduplication
│   └── event-engine/     # DPAPI AES-GCM vault, SQLite repo, auto-join, CPS benchmark
├── docs/                 # Architecture, Security, Discord Setup, Build & Testing Report
├── tests/                # Rust integration suite & cross-language contract verifier
├── assets/               # Vector branding & multi-res icons
└── scripts/              # Asset generation & full build automation
```

## Documentation

- [Architecture Overview](docs/ARCHITECTURE.md)
- [Security Design](docs/SECURITY.md)
- [Discord OAuth2 & Bot Setup](docs/DISCORD_SETUP.md)
- [Build & Packaging Instructions](docs/BUILD_INSTRUCTIONS.md)
- [Testing & Verification Report](docs/TESTING_REPORT.md)

## Quick Start

1. Follow [docs/DISCORD_SETUP.md](docs/DISCORD_SETUP.md) to register your Discord Application Client ID and authorized Bot.
2. Build & test everything using [docs/BUILD_INSTRUCTIONS.md](docs/BUILD_INSTRUCTIONS.md) or run `./scripts/build-all.sh`.
