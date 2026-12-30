pub mod gateway;
pub mod oauth;
pub mod relay_server;

pub use gateway::{
    parse_discord_message_value, probe_discord_gateway_rest, run_authorized_bot_gateway,
    sanitize_bot_token, verify_bot_channel_access, BotChannelDiagnostic, GatewayError,
    GatewayEvent, AUTHORIZED_BOT_INTENTS, DISCORD_GATEWAY_URL,
};
pub use oauth::{
    await_loopback_callback, compute_pkce_s256, evaluate_session_lifecycle,
    exchange_authorization_code, fetch_user_profile, refresh_oauth_session, revoke_oauth_token,
    AuthenticatedDiscordSession, OAuthCallbackPayload, OAuthError, OAuthStateStore,
    PendingOAuthChallenge,
};
pub use relay_server::{build_http_client, build_relay_router, RelayState};
