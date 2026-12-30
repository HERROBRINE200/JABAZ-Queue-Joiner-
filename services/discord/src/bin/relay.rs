use jabaz_discord::{
    build_relay_router, run_authorized_bot_gateway, GatewayEvent, RelayState,
};
use jabaz_models::{MonitorConfig, MonitorConnectionState};
use std::net::SocketAddr;
use tokio::sync::{mpsc, watch};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .init();

    let bind_addr: SocketAddr = std::env::var("JABAZ_RELAY_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".to_string())
        .parse()
        .expect("Valid JABAZ_RELAY_BIND socket address");

    let bot_token = std::env::var("DISCORD_BOT_TOKEN").unwrap_or_default();
    let guild_id = std::env::var("JABAZ_GUILD_ID").unwrap_or_default();
    let channel_id = std::env::var("JABAZ_CHANNEL_ID").unwrap_or_default();
    let api_key = std::env::var("JABAZ_RELAY_API_KEY").ok();

    let config = MonitorConfig {
        guild_id,
        channel_id,
        ..MonitorConfig::default()
    };

    let relay_state = RelayState::new(config.clone(), api_key);
    let (_shutdown_tx, shutdown_rx) = watch::channel(false);

    if !bot_token.trim().is_empty() {
        let (gw_tx, mut gw_rx) = mpsc::channel::<GatewayEvent>(128);
        let gw_state = relay_state.clone();
        tokio::spawn(async move {
            run_authorized_bot_gateway(bot_token, config, gw_tx, shutdown_rx).await;
        });
        tokio::spawn(async move {
            while let Some(evt) = gw_rx.recv().await {
                match evt {
                    GatewayEvent::StateChanged(st, msg) => {
                        tracing::info!("Gateway state -> {st:?}: {msg}");
                        gw_state.set_gateway_state(st).await;
                    }
                    GatewayEvent::Announcement(payload) => {
                        if let Some(accepted) = gw_state.process_announcement(payload).await {
                            tracing::info!(
                                "Queue event detected: {:?} ({})",
                                accepted.status,
                                accepted.event_id
                            );
                        }
                    }
                    GatewayEvent::RateLimitNotice {
                        retry_after_ms,
                        scope,
                    } => {
                        tracing::warn!("Discord rate limit ({scope}): retry in {retry_after_ms}ms");
                    }
                    GatewayEvent::FatalError(err) => {
                        tracing::error!("Gateway fatal error: {err}");
                        gw_state.set_gateway_state(MonitorConnectionState::Error).await;
                    }
                }
            }
        });
    } else {
        tracing::warn!(
            "DISCORD_BOT_TOKEN is not set. Relay started in standby mode for sync/health probes only."
        );
    }

    let router = build_relay_router(relay_state);
    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .expect("Bind relay TCP listener");
    tracing::info!("JABAZ Bot Relay listening on http://{bind_addr}");
    axum::serve(listener, router).await.expect("Relay serve");
}
