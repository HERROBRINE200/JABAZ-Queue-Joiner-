# JABAZ Queue Joiner — Security Architecture

## 1. Credential Storage & Key Protection

- **Windows Desktop**: Secrets (`discord_oauth_access_token`, `discord_oauth_refresh_token`, `discord_bot_token`, `operator_api_token`, `relay_api_key`) are never saved in SQLite or plaintext files. They are serialized in a zeroizing struct (`ZeroizeOnDrop`), encrypted using **AES-256-GCM** with a fresh random 96-bit nonce per write, and wrapped using **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`, `CRYPTPROTECT_UI_FORBIDDEN`) bound to the logged-in Windows user.
- **Android Mobile**: Secrets are encrypted with **AES/GCM/NoPadding** using a 256-bit key stored in the hardware-backed **AndroidKeyStore** (`SecureCredentialStore`) and saved in `MODE_PRIVATE` storage with `android:allowBackup="false"` and `data_extraction_rules.xml` exclusions.
- **No Hardcoded Secrets**: Zero client secrets, bot tokens, or Android signing passwords exist in source code. Signing reads from `keystore.properties` (gitignored) or environment variables (`JABAZ_KEYSTORE_*`).

## 2. OAuth2 PKCE & Redirect Security

- Uses **Authorization Code Flow with PKCE** (`S256`, 48-byte CSPRNG `code_verifier`).
- Generates a 256-bit CSPRNG `state` token with a 300-second TTL and single-use consumption.
- Verifies returned `state` using constant-time byte comparison (`subtle::ConstantTimeEq` in Rust, `MessageDigest.isEqual` in Kotlin).
- Enforces strict redirect URI allowlisting:
  - Windows: `http://127.0.0.1:<port>/oauth/callback` (binds strictly to loopback `127.0.0.1`).
  - Android: `jabaz://oauth/callback` verified against scheme, host, and path.

## 3. Input Validation & Safe Logging

- **Snowflake Validation**: Client IDs, Guild IDs, and Channel IDs require 17–20 numeric digits (`^[0-9]{17,20}$`).
- **Destination URL Guard**: Blocks `javascript:`, `data:`, `file:`, non-HTTPS remote URLs, and embedded `user:pass@` URL credentials; supports explicit domain allowlisting.
- **Prohibited Credential Rejection**: `sanitize_bot_token` rejects legacy/user `mfa.` token formats. User passwords are never accepted.
- **Log Redaction**: `redact_secrets` strips `Bearer ...`, `Bot ...`, JWT/Discord-shaped tokens, and OAuth query/JSON parameters (`access_token`, `refresh_token`, `code`, `code_verifier`) before persisting any entry to SQLite or Android local logs.
