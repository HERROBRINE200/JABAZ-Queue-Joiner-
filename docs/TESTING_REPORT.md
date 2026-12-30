# JABAZ Queue Joiner — Testing & Verification Report

**Date:** 2026-12-30  
**Environment:** Linux x86_64 cross-compilation & Android build host (`rustc 1.100.0`, `cargo-xwin 0.25.0`, `makensis 3.09`, `Node v22.23.5`, `OpenJDK 21`, `Gradle 8.8`, `Android SDK 35`).

---

## 1. Automated Test Summary

| Suite | Command | Result | Scope Covered |
| --- | --- | --- | --- |
| Rust Integration & Unit Suite | `cargo test --workspace` | **14 / 14 Passed** (0 failed) | OAuth2 PKCE & state, queue detection, deduplication, invalid event filter, join coordinator, HTTP 429 rate-limit, CPS benchmark, AES-256-GCM vault, SQLite WAL, live Relay WS/Sync E2E |
| Android Unit & Robolectric Suite | `./gradlew testDebugUnitTest --no-daemon` | **8 / 8 Passed** (0 failed) | Android PKCE OAuth state validation, AES-256-GCM `SecureCredentialStore` + tamper detection, input validation, QueueDetectionEngine, AutoJoinManager foreground/background, CPS precision, Android Notification Channels & `PendingIntent` action |
| Cross-Language & Security Contract Verifier | `python3 tests/contract/verify_contracts.py` | **Passed** | Shared JSON Schema <-> Rust/TS/Kotlin parity, physical CPS module isolation, static secret/password scan |
| Desktop Frontend TypeCheck & Bundle | `npm run build` (`tsc && vite build`) | **Passed** | Strict TypeScript type-checking & Vite production build (1,594 modules transformed) |

---

## 2. Detailed Test Coverage Matrix

### 2.1 OAuth2 State Validation & Security
- `oauth_tests::oauth_state_validation_and_replay_protection` (**PASS**) — verifies `S256` PKCE derivation, minimal `identify` scope filtering (drops unauthorized scopes like `messages.read`), CSRF state rejection, redirect URI mismatch rejection, and single-use replay blocking.
- `oauth_tests::oauth_state_expiration_enforced` (**PASS**) — enforces 300s TTL expiration on pending OAuth2 state.
- `oauth_tests::input_validation_and_session_lifecycle` (**PASS**) — validates Discord snowflakes, loopback & `jabaz://oauth/callback` redirect URIs, and `Connected` -> `ExpiringSoon` -> `Expired` transitions.
- `oauth_tests::secret_redaction_strips_tokens` (**PASS**) — strips `Bearer ...`, `Bot ...`, `code=`, and `access_token=` from error strings.
- `DiscordOAuthAndSecurityTest.oauthStateValidationBlocksCsrfReplayAndExpiry` (**PASS**, Android JVM) — verifies Android `OAuthStateValidator` CSRF, redirect, replay, and TTL enforcement.

### 2.2 Queue Event Detection & Invalid Event Filtering
- `queue_monitor_tests::detects_queue_open_and_prioritizes_component_url` (**PASS**) — detects flexible announcements (`"The queue is now open!"`) and prioritizes Discord button component URLs over embed and text URLs.
- `queue_monitor_tests::filters_invalid_unsafe_and_negated_events` (**PASS**) — resolves `"queue is NOT open"` to `Closed` (negation guard), rejects guild mismatches, `javascript:` URLs, disallowed domains, and stale (`> 24h`) timestamps.
- `queue_monitor_tests::parses_discord_gateway_dispatch_and_rejects_user_tokens` (**PASS**) — parses Discord Gateway `MESSAGE_CREATE` JSON embeds/components and rejects prohibited `mfa.` user-token formats.
- `QueueDetectionAndJoinTest.detectsOpenFiltersInvalidAndDeduplicates` (**PASS**, Android JVM).

### 2.3 Duplicate Event Prevention & Connection Recovery
- `queue_monitor_tests::prevents_duplicate_events_and_allows_reopen_after_close` (**PASS**) — suppresses replay/repost duplicates within `dedup_window_secs` and clears transition locks after `Closed`.
- `relay_e2e_tests::relay_websocket_streams_queue_events_and_recovers_after_drop` (**PASS**) — boots live Axum `jabaz-bot-relay`, validates Bearer auth enforcement (rejects unauthenticated WS), streams `QueueEvent` over WebSocket, and executes `/api/v1/sync` envelope merge.
- `QueueDetectionAndJoinTest.reconnectBackoffRespectsBounds` (**PASS**, Android JVM).

### 2.4 Join State Management
- `join_engine_tests::join_state_lifecycle_prevents_duplicates_and_enforces_cooldown` (**PASS**) — validates `OpenedDestination`, `DuplicatePrevented`, `CooldownSkipped`, and cooldown expiry.
- `join_engine_tests::operator_api_handles_success_and_429_rate_limit` (**PASS**) — tests live HTTP POST `200 OK` -> `ApiSubmitted` and HTTP `429` -> rate-limit backoff deferral.
- `QueueDetectionAndJoinTest.autoJoinManagerHandlesForegroundBackgroundDuplicatesAndCooldown` (**PASS**, Android JVM) — verifies foreground `OPENED_DESTINATION` vs background `PENDING` notification-action deferral.

### 2.5 CPS Benchmark Accuracy (1–1000 CPS)
- `cps_and_security_tests::cps_benchmark_clamps_range_and_measures_manual_and_synthetic_cadence` (**PASS**) — enforces `[1, 1000]` clamping, verifies exact `50.0ms` mean interval and `< 0.01ms` jitter on deterministic input.
- `cps_and_security_tests::cps_synthetic_cadence_runs_within_target_and_stops` (**PASS**) — verifies live 100 Hz local cadence timer completes and stops cleanly.
- `CpsAndNotificationTest.cpsBenchmarkEnforcesRangeAndComputesPrecisionMetrics` (**PASS**, Android JVM).

### 2.6 Encrypted Storage & Android Notification Behavior
- `cps_and_security_tests::encrypted_vault_roundtrip_tamper_detection_and_sqlite_redaction` (**PASS**) — verifies AES-256-GCM ciphertext hides plaintext tokens, bit-flip tampering triggers `VaultError::Crypto`, SQLite `PRAGMA integrity_check` passes, and activity log insertion redacts secrets.
- `DiscordOAuthAndSecurityTest.encryptedStoreEncryptsSecretsAndDetectsTampering` (**PASS**, Android JVM) — verifies AES-256-GCM round-trip and `AEADBadTagException` on ciphertext modification.
- `CpsAndNotificationTest.androidNotificationsCreateChannelsRespectTogglesAndPostActionIntent` (**PASS**, Robolectric SDK 33) — verifies all 3 Notification Channels (`IMPORTANCE_HIGH`, `IMPORTANCE_DEFAULT`, `IMPORTANCE_LOW`), respect for `notifyOnQueueOpen = false`, action `PendingIntent` attachment, and `POST_NOTIFICATIONS` permission denial handling.

---

## 3. Verified Build Artifacts (`dist/`)

| Artifact | File Type | Size | SHA-256 |
| --- | --- | --- | --- |
| `dist/jabaz-queue-joiner-windows-x64.exe` | PE32+ GUI x86-64 Windows Executable | 20 MiB | `f0a8b5f97511616211c1201b8d5ed58882f9deb508b16844b1fe63f828114f7b` |
| `dist/JABAZ-Queue-Joiner-1.0.0-x64-setup.exe` | PE32 Windows NSIS Installer | 6.0 MiB | `fc61fcb2bfe4add994003eb8f947155b6730cabe007e63e141e1f0ac4968dc6d` |
| `dist/jabaz-bot-relay-windows-x64.exe` | PE32+ Console x86-64 Windows Executable | 6.0 MiB | `c1844f3708dd4d2b1c460ac41c6ee6df92ecd9ca40ee67595b269657770a500d` |
| `dist/jabaz-queue-joiner-android-debug.apk` | Signed Debug Android APK (`minSdk 26`, `targetSdk 35`) | 18 MiB | `4cdcc0c49d5257807b588b780eebbc5a0ba68384330f2aa2462618284c95dd72` |
| `dist/jabaz-queue-joiner-android-release-unsigned.apk` | R8-Minified Release Android APK (Signing Ready) | 1.9 MiB | `43e6ba696d2a14c466d0cf268289129a0793778547debea21d16fd5b5161d409` |

### Release APK Signing Verification
- Verified `signingConfigs.release` with an ephemeral local keystore passed via `JABAZ_KEYSTORE_PATH` / `JABAZ_KEYSTORE_PASSWORD` / `JABAZ_KEY_ALIAS` / `JABAZ_KEY_PASSWORD` (`./gradlew assembleRelease` + `apksigner verify --print-certs`), then deleted the temporary keystore so no keys or passwords exist in the repository.

---

## 4. External Environment & Hardware Caveats

1. **External Discord Credentials**: Live end-to-end Discord OAuth2 sign-in and Discord Gateway message streaming require user-configured Discord Developer Portal credentials (`Client ID`, authorized `DISCORD_BOT_TOKEN`, `Guild ID`, `Channel ID`, and `Message Content Intent`) per [DISCORD_SETUP.md](DISCORD_SETUP.md). None are hardcoded or mocked.
2. **Physical OS Runtime**: Windows `.exe`/installer execution on Windows 10/11 (DPAPI, WebView2, Win32 tray) and Android APK execution on physical Android hardware (`AndroidKeyStore`, foreground service OEM battery optimizations) were verified via cross-compilation, PE/APK binary inspection, `aapt2`/`apksigner`, unit tests, and Robolectric rather than physical Windows/Android hardware hosts.
