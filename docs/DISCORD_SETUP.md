# Discord OAuth2 & Authorized Bot Setup Guide

JABAZ Queue Joiner enforces strict separation between user identity (OAuth2) and server channel reading (Authorized Discord Bot). Follow these steps in the [Discord Developer Portal](https://discord.com/developers/applications) to connect real Discord credentials.

## 1. Create a Discord Application (OAuth2 Login)

1. Open the **Discord Developer Portal** → **Applications** → **New Application** → name it e.g. `JABAZ Queue Joiner`.
2. Copy the **Application ID (Client ID)** from **General Information**.
3. Go to **OAuth2** → **General**:
   - Enable **Public Client** (recommended for PKCE without embedding a client secret).
   - Under **Redirects**, add BOTH redirect URIs:
     - Windows Desktop: `http://127.0.0.1:49215/oauth/callback`
     - Android Mobile: `jabaz://oauth/callback`
4. Enter that Client ID in the JABAZ app (`Discord Account` on Windows / `Discord Login` on Android) and click **Login with Discord**. Only minimal `identify` scope is requested.

## 2. Configure an Authorized Discord Bot (Queue Monitoring)

Because normal user OAuth2 login does **not** grant permission to read Discord guild messages, queue announcement monitoring requires an authorized Bot:

1. In the same Discord Application, navigate to **Bot**.
2. Enable **MESSAGE CONTENT INTENT** under *Privileged Gateway Intents* (required by Discord Gateway v10 to read announcement text and embed contents).
3. Reset/copy the **Bot Token** and keep it secret (never commit it to git).
4. Under **OAuth2 → URL Generator**, select `bot` scope and minimum required permissions:
   - `View Channels` (`1024`)
   - `Read Message History` (`65536`)
5. Invite the bot to the target Discord server using that generated URL, and verify the bot has read access to the target queue announcement channel.

## 3. Running Monitoring Modes

### Mode A: JABAZ Bot Relay (Recommended for Windows + Android Sync)
Run the included relay server on a trusted host/PC with environment variables (see `.env.example`):

```bash
export DISCORD_BOT_TOKEN="your-bot-token"
export JABAZ_GUILD_ID="your-guild-snowflake"
export JABAZ_CHANNEL_ID="your-channel-snowflake"
export JABAZ_RELAY_API_KEY="strong-random-bearer-key"
export JABAZ_RELAY_BIND="0.0.0.0:8787"
cargo run --release -p jabaz-discord --bin jabaz-bot-relay
```

Point both Windows Desktop and Android Mobile to your relay URL (use HTTPS via reverse proxy in production).

### Mode B: Direct Bot Gateway (Windows Desktop Only)
In `Queue Monitor`, switch **Source Mode** to **Direct Authorized Bot Gateway**, enter your `Guild ID` and `Channel ID`, paste your authorized Bot Token into the **Encrypted Bot Credentials** card (stored via DPAPI + AES-256-GCM), and start monitoring.

## 4. Known External Dependency Notes
- If `DISCORD_BOT_TOKEN` or a live Bot Relay is not configured, JABAZ will clearly report `Unconfigured` in **Connection Diagnostics** rather than simulating fake Discord logins or messages.
- If `MESSAGE CONTENT INTENT` is disabled on your bot in the Discord Developer Portal, Discord Gateway closes with code `4014` and JABAZ surfaces the exact remediation action.
