use jabaz_contracts::{
    QueueParseEvaluationRequest, SaveCredentialStatus, StartOAuthRequest, SyncResponse,
};
use jabaz_discord::{
    await_loopback_callback, build_http_client, evaluate_session_lifecycle,
    exchange_authorization_code, probe_discord_gateway_rest, refresh_oauth_session,
    revoke_oauth_token, run_authorized_bot_gateway, sanitize_bot_token,
    verify_bot_channel_access, GatewayEvent, OAuthStateStore,
};
use jabaz_event_engine::{
    probe_relay_health, run_relay_ws_stream, sync_envelope_with_relay, CpsBenchmarkEngine,
    DestinationOpener, EncryptedVault, JoinCoordinator, RelayClientEvent, SqliteRepository,
};
use jabaz_models::{
    redact_secrets, validate_settings, ActivityCategory, ActivityLogEntry, ActivitySeverity,
    AppSettings, AuthConnectionState, AuthSessionSummary, CpsBenchmarkConfig, CpsBenchmarkMode,
    CpsBenchmarkStats, DashboardSnapshot, DiagnosticCheck, DiagnosticStatus, JoinAttempt,
    MonitorConnectionState, MonitorSourceMode, QueueEvent, QueueStatus, SyncEnvelope,
};
use jabaz_queue_monitor::{AnnouncementPayload, EvaluationOutcome, QueueDetectionEngine};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{mpsc, watch, Mutex as AsyncMutex};

const STATE_UPDATED_EVENT: &str = "jabaz://state-updated";
const CPS_UPDATED_EVENT: &str = "jabaz://cps-updated";

struct TauriUrlOpener {
    app: AppHandle,
}

impl DestinationOpener for TauriUrlOpener {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.app
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|e| e.to_string())
    }
}

pub struct AppRuntimeState {
    repo: SqliteRepository,
    vault: Arc<EncryptedVault>,
    http: reqwest::Client,
    oauth_store: Arc<Mutex<OAuthStateStore>>,
    detection_engine: Arc<AsyncMutex<QueueDetectionEngine>>,
    join_coordinator: Arc<JoinCoordinator>,
    cps_engine: CpsBenchmarkEngine,
    monitor_state: Arc<Mutex<MonitorConnectionState>>,
    monitor_started_at: Arc<Mutex<Option<Instant>>>,
    monitor_shutdown: Arc<Mutex<Option<watch::Sender<bool>>>>,
    last_queue_event: Arc<Mutex<Option<QueueEvent>>>,
    last_join_attempt: Arc<Mutex<Option<JoinAttempt>>>,
}

impl AppRuntimeState {
    fn init(app: &AppHandle) -> Result<Self, String> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("Cannot resolve app data dir: {e}"))?;
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

        let db_path = data_dir.join("jabaz.db");
        let repo = SqliteRepository::open(&db_path).map_err(|e| e.to_string())?;
        let vault = Arc::new(EncryptedVault::open_platform(&data_dir));
        let settings = repo.load_settings().unwrap_or_default();
        let last_queue_event = repo
            .list_queue_events(1)
            .ok()
            .and_then(|v| v.into_iter().next());
        let last_join_attempt = repo
            .list_join_attempts(1)
            .ok()
            .and_then(|v| v.into_iter().next());

        let http = build_http_client().map_err(|e| e.to_string())?;
        let join_coordinator = Arc::new(JoinCoordinator::new(repo.clone()));

        Ok(Self {
            repo,
            vault,
            http,
            oauth_store: Arc::new(Mutex::new(OAuthStateStore::new())),
            detection_engine: Arc::new(AsyncMutex::new(QueueDetectionEngine::new(
                settings.monitor,
            ))),
            join_coordinator,
            cps_engine: CpsBenchmarkEngine::new(),
            monitor_state: Arc::new(Mutex::new(MonitorConnectionState::Idle)),
            monitor_started_at: Arc::new(Mutex::new(None)),
            monitor_shutdown: Arc::new(Mutex::new(None)),
            last_queue_event: Arc::new(Mutex::new(last_queue_event)),
            last_join_attempt: Arc::new(Mutex::new(last_join_attempt)),
        })
    }

    async fn build_snapshot(&self) -> DashboardSnapshot {
        let settings = self.repo.load_settings().unwrap_or_default();
        let mut auth = self.repo.load_auth_metadata().unwrap_or_default();
        let now = chrono::Utc::now().timestamp_millis();
        auth.state = evaluate_session_lifecycle(&auth, now);

        let monitor_state = *self.monitor_state.lock().expect("lock");
        let uptime_secs = self
            .monitor_started_at
            .lock()
            .expect("lock")
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        let queue_status = self.detection_engine.lock().await.current_status();
        let last_queue_event = self.last_queue_event.lock().expect("lock").clone();
        let last_join_attempt = self.last_join_attempt.lock().expect("lock").clone();
        let recent_activity = self.repo.list_activity_logs(12).unwrap_or_default();
        let (_, sync_revision) = self.repo.get_sync_state().unwrap_or(("local".into(), 0));

        DashboardSnapshot {
            auth,
            monitor_state,
            monitoring_uptime_secs: uptime_secs,
            queue_status,
            last_queue_event,
            last_join_attempt,
            auto_join: settings.auto_join,
            recent_activity,
            sync_revision,
        }
    }
}

fn emit_state_update(app: &AppHandle) {
    let _ = app.emit(STATE_UPDATED_EVENT, ());
}

fn notify_user(app: &AppHandle, settings: &AppSettings, title: &str, body: &str) {
    if !settings.notifications.enabled {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

#[tauri::command]
async fn get_dashboard_snapshot(state: State<'_, AppRuntimeState>) -> Result<DashboardSnapshot, String> {
    Ok(state.build_snapshot().await)
}

#[tauri::command]
async fn get_settings(state: State<'_, AppRuntimeState>) -> Result<AppSettings, String> {
    state.repo.load_settings().map_err(|e| e.to_string())
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.updated_at_epoch_ms = chrono::Utc::now().timestamp_millis();
    validate_settings(&settings).map_err(|e| e.to_string())?;
    state
        .repo
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state
        .detection_engine
        .lock()
        .await
        .update_config(settings.monitor.clone());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let autostart = app.autolaunch();
        if settings.start_with_windows {
            let _ = autostart.enable();
        } else {
            let _ = autostart.disable();
        }
    }

    let _ = state.repo.append_activity(
        ActivityCategory::Settings,
        ActivitySeverity::Info,
        "Configuration updated",
        &format!(
            "Mode: {:?}, Auto-Join: {}, Cooldown: {}s, CPS Target: {}",
            settings.monitor.source_mode,
            settings.auto_join.enabled,
            settings.auto_join.cooldown_seconds,
            settings.cps_target
        ),
    );
    emit_state_update(&app);
    Ok(settings)
}

#[tauri::command]
async fn get_credential_status(
    state: State<'_, AppRuntimeState>,
) -> Result<SaveCredentialStatus, String> {
    let secrets = state.vault.load().map_err(|e| e.to_string())?;
    Ok(SaveCredentialStatus {
        has_bot_token: secrets
            .discord_bot_token
            .as_deref()
            .is_some_and(|s| !s.is_empty()),
        has_operator_api_token: secrets
            .operator_api_token
            .as_deref()
            .is_some_and(|s| !s.is_empty()),
        has_relay_api_key: secrets
            .relay_api_key
            .as_deref()
            .is_some_and(|s| !s.is_empty()),
        vault_backend: state.vault.backend_name().to_string(),
    })
}

#[tauri::command]
async fn save_bot_token(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    token: String,
) -> Result<SaveCredentialStatus, String> {
    let clean = sanitize_bot_token(&token).map_err(|e| e.to_string())?;
    let mut secrets = state.vault.load().map_err(|e| e.to_string())?;
    secrets.discord_bot_token = Some(clean);
    state.vault.save(&secrets).map_err(|e| e.to_string())?;
    let _ = state.repo.append_activity(
        ActivityCategory::Security,
        ActivitySeverity::Success,
        "Authorized bot token encrypted",
        &format!("Stored in {}", state.vault.backend_name()),
    );
    emit_state_update(&app);
    get_credential_status(state).await
}

#[tauri::command]
async fn save_operator_token(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    token: String,
) -> Result<SaveCredentialStatus, String> {
    let mut secrets = state.vault.load().map_err(|e| e.to_string())?;
    let trimmed = token.trim().to_string();
    secrets.operator_api_token = (!trimmed.is_empty()).then_some(trimmed);
    state.vault.save(&secrets).map_err(|e| e.to_string())?;
    emit_state_update(&app);
    get_credential_status(state).await
}

#[tauri::command]
async fn save_relay_api_key(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    api_key: String,
) -> Result<SaveCredentialStatus, String> {
    let mut secrets = state.vault.load().map_err(|e| e.to_string())?;
    let trimmed = api_key.trim().to_string();
    secrets.relay_api_key = (!trimmed.is_empty()).then_some(trimmed);
    state.vault.save(&secrets).map_err(|e| e.to_string())?;
    emit_state_update(&app);
    get_credential_status(state).await
}

#[tauri::command]
async fn clear_stored_secrets(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    state.vault.clear().map_err(|e| e.to_string())?;
    state
        .repo
        .save_auth_metadata(&AuthSessionSummary::default())
        .map_err(|e| e.to_string())?;
    let _ = state.repo.append_activity(
        ActivityCategory::Security,
        ActivitySeverity::Warning,
        "Encrypted vault cleared",
        "All OAuth tokens, bot tokens, and API credentials were removed.",
    );
    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
async fn start_discord_oauth(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    request: StartOAuthRequest,
) -> Result<AuthSessionSummary, String> {
    let now = chrono::Utc::now().timestamp_millis();
    let (_challenge, auth_url) = state
        .oauth_store
        .lock()
        .expect("oauth lock")
        .create_challenge(
            &request.client_id,
            &request.redirect_uri,
            vec!["identify".to_string()],
            now,
        )
        .map_err(|e| e.to_string())?;

    let mut pending_summary = state.repo.load_auth_metadata().unwrap_or_default();
    pending_summary.state = AuthConnectionState::Authenticating;
    pending_summary.client_id = request.client_id.trim().to_string();
    pending_summary.redirect_uri = request.redirect_uri.trim().to_string();
    pending_summary.last_error = None;
    let _ = state.repo.save_auth_metadata(&pending_summary);
    emit_state_update(&app);

    let listener_fut = await_loopback_callback(&request.redirect_uri, 180);
    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open system browser for Discord OAuth2: {e}"))?;

    let callback = match listener_fut.await {
        Ok(cb) => cb,
        Err(e) => {
            pending_summary.state = AuthConnectionState::Error;
            pending_summary.last_error = Some(e.to_string());
            let _ = state.repo.save_auth_metadata(&pending_summary);
            let _ = state.repo.append_activity(
                ActivityCategory::Auth,
                ActivitySeverity::Error,
                "Discord OAuth2 failed",
                &e.to_string(),
            );
            emit_state_update(&app);
            return Err(e.to_string());
        }
    };

    let cb_now = chrono::Utc::now().timestamp_millis();
    let consumed = state
        .oauth_store
        .lock()
        .expect("oauth lock")
        .validate_and_consume(&callback.state, &request.redirect_uri, cb_now)
        .map_err(|e| e.to_string())?;

    let session = exchange_authorization_code(&state.http, &consumed, &callback.code, cb_now)
        .await
        .map_err(|e| {
            pending_summary.state = AuthConnectionState::Error;
            pending_summary.last_error = Some(e.to_string());
            let _ = state.repo.save_auth_metadata(&pending_summary);
            emit_state_update(&app);
            e.to_string()
        })?;

    let mut secrets = state.vault.load().unwrap_or_default();
    secrets.discord_oauth_access_token = Some(session.access_token);
    secrets.discord_oauth_refresh_token = session.refresh_token;
    state.vault.save(&secrets).map_err(|e| e.to_string())?;
    state
        .repo
        .save_auth_metadata(&session.summary)
        .map_err(|e| e.to_string())?;

    let uname = session
        .summary
        .user
        .as_ref()
        .map(|u| u.username.clone())
        .unwrap_or_else(|| "Discord User".into());
    let _ = state.repo.append_activity(
        ActivityCategory::Auth,
        ActivitySeverity::Success,
        "Discord OAuth2 connected",
        &format!("Authenticated as @{uname} (PKCE + encrypted storage)."),
    );
    emit_state_update(&app);
    Ok(session.summary)
}

#[tauri::command]
async fn refresh_discord_session(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<AuthSessionSummary, String> {
    let current = state.repo.load_auth_metadata().map_err(|e| e.to_string())?;
    let mut secrets = state.vault.load().map_err(|e| e.to_string())?;
    let refresh_tok = secrets
        .discord_oauth_refresh_token
        .clone()
        .ok_or_else(|| "No refresh token available; please re-authenticate with Discord.".to_string())?;

    let now = chrono::Utc::now().timestamp_millis();
    let refreshed = refresh_oauth_session(
        &state.http,
        &current.client_id,
        &current.redirect_uri,
        &refresh_tok,
        now,
    )
    .await
    .map_err(|e| e.to_string())?;

    secrets.discord_oauth_access_token = Some(refreshed.access_token);
    if refreshed.refresh_token.is_some() {
        secrets.discord_oauth_refresh_token = refreshed.refresh_token;
    }
    state.vault.save(&secrets).map_err(|e| e.to_string())?;
    state
        .repo
        .save_auth_metadata(&refreshed.summary)
        .map_err(|e| e.to_string())?;
    let _ = state.repo.append_activity(
        ActivityCategory::Auth,
        ActivitySeverity::Success,
        "Discord session refreshed",
        "OAuth2 token rotated safely.",
    );
    emit_state_update(&app);
    Ok(refreshed.summary)
}

#[tauri::command]
async fn logout_discord(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<AuthSessionSummary, String> {
    let current = state.repo.load_auth_metadata().unwrap_or_default();
    let mut secrets = state.vault.load().unwrap_or_default();
    if let Some(tok) = secrets.discord_oauth_access_token.take() {
        let _ = revoke_oauth_token(&state.http, &current.client_id, &tok).await;
    }
    secrets.discord_oauth_refresh_token = None;
    let _ = state.vault.save(&secrets);

    let clean = AuthSessionSummary {
        client_id: current.client_id,
        redirect_uri: current.redirect_uri,
        ..AuthSessionSummary::default()
    };
    state
        .repo
        .save_auth_metadata(&clean)
        .map_err(|e| e.to_string())?;
    let _ = state.repo.append_activity(
        ActivityCategory::Auth,
        ActivitySeverity::Info,
        "Discord session logged out",
        "Access token revoked and encrypted OAuth credentials wiped.",
    );
    emit_state_update(&app);
    Ok(clean)
}

#[tauri::command]
async fn start_monitoring(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    // Stop any previous monitor task cleanly
    if let Some(prev) = state.monitor_shutdown.lock().expect("lock").take() {
        let _ = prev.send(true);
    }

    let settings = state.repo.load_settings().map_err(|e| e.to_string())?;
    let secrets = state.vault.load().map_err(|e| e.to_string())?;

    match settings.monitor.source_mode {
        MonitorSourceMode::BotRelay | MonitorSourceMode::OperatorWebhook => {
            if settings.monitor.relay_base_url.trim().is_empty() {
                return Err("Bot Relay URL is required before starting Relay monitoring.".into());
            }
        }
        MonitorSourceMode::DirectBotGateway => {
            if secrets
                .discord_bot_token
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            {
                return Err(
                    "Authorized Discord Bot Token must be saved in the encrypted vault for Direct Bot Gateway mode."
                        .into(),
                );
            }
        }
    }

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    *state.monitor_shutdown.lock().expect("lock") = Some(shutdown_tx);
    *state.monitor_started_at.lock().expect("lock") = Some(Instant::now());
    *state.monitor_state.lock().expect("lock") = MonitorConnectionState::Connecting;
    let _ = state.repo.append_activity(
        ActivityCategory::Monitor,
        ActivitySeverity::Info,
        "Queue monitor started",
        &format!("Mode: {:?}", settings.monitor.source_mode),
    );
    emit_state_update(&app);

    let repo = state.repo.clone();
    let vault = state.vault.clone();
    let engine = state.detection_engine.clone();
    let coordinator = state.join_coordinator.clone();
    let mon_state_arc = state.monitor_state.clone();
    let last_evt_arc = state.last_queue_event.clone();
    let last_join_arc = state.last_join_attempt.clone();
    let app_handle = app.clone();

    match settings.monitor.source_mode {
        MonitorSourceMode::DirectBotGateway => {
            let bot_token = secrets.discord_bot_token.clone().unwrap_or_default();
            let config = settings.monitor.clone();
            let (gw_tx, mut gw_rx) = mpsc::channel::<GatewayEvent>(128);
            tokio::spawn(async move {
                run_authorized_bot_gateway(bot_token, config, gw_tx, shutdown_rx).await;
            });
            tokio::spawn(async move {
                while let Some(evt) = gw_rx.recv().await {
                    let cur_settings = repo.load_settings().unwrap_or_default();
                    match evt {
                        GatewayEvent::StateChanged(st, detail) => {
                            *mon_state_arc.lock().expect("lock") = st;
                            if st == MonitorConnectionState::Reconnecting
                                && cur_settings.notifications.notify_on_connection_drop
                            {
                                notify_user(&app_handle, &cur_settings, "JABAZ Reconnecting", &detail);
                            }
                            let _ = repo.append_activity(
                                ActivityCategory::Monitor,
                                if st == MonitorConnectionState::Active {
                                    ActivitySeverity::Success
                                } else {
                                    ActivitySeverity::Warning
                                },
                                &format!("Monitor {st:?}"),
                                &detail,
                            );
                            emit_state_update(&app_handle);
                        }
                        GatewayEvent::Announcement(payload) => {
                            let now = chrono::Utc::now().timestamp_millis();
                            let outcome = engine.lock().await.evaluate(&payload, now);
                            if let EvaluationOutcome::Accepted(qevt) = outcome {
                                process_accepted_queue_event(
                                    &app_handle,
                                    &repo,
                                    &vault,
                                    &coordinator,
                                    &last_evt_arc,
                                    &last_join_arc,
                                    &cur_settings,
                                    qevt,
                                    now,
                                )
                                .await;
                            }
                        }
                        GatewayEvent::RateLimitNotice {
                            retry_after_ms,
                            scope,
                        } => {
                            let _ = repo.append_activity(
                                ActivityCategory::Monitor,
                                ActivitySeverity::Warning,
                                "Discord rate limit respected",
                                &format!("Scope {scope}: backing off {retry_after_ms}ms"),
                            );
                            emit_state_update(&app_handle);
                        }
                        GatewayEvent::FatalError(err) => {
                            *mon_state_arc.lock().expect("lock") = MonitorConnectionState::Error;
                            let _ = repo.append_activity(
                                ActivityCategory::Monitor,
                                ActivitySeverity::Error,
                                "Gateway monitor halted",
                                &err,
                            );
                            emit_state_update(&app_handle);
                        }
                    }
                }
            });
        }
        MonitorSourceMode::BotRelay | MonitorSourceMode::OperatorWebhook => {
            let config = settings.monitor.clone();
            let api_key = secrets.relay_api_key.clone();
            let (relay_tx, mut relay_rx) = mpsc::channel::<RelayClientEvent>(128);
            tokio::spawn(async move {
                run_relay_ws_stream(config, api_key, relay_tx, shutdown_rx).await;
            });
            tokio::spawn(async move {
                while let Some(evt) = relay_rx.recv().await {
                    let cur_settings = repo.load_settings().unwrap_or_default();
                    match evt {
                        RelayClientEvent::StateChanged(st, detail) => {
                            *mon_state_arc.lock().expect("lock") = st;
                            if st == MonitorConnectionState::Reconnecting
                                && cur_settings.notifications.notify_on_connection_drop
                            {
                                notify_user(&app_handle, &cur_settings, "JABAZ Relay Reconnecting", &detail);
                            }
                            let _ = repo.append_activity(
                                ActivityCategory::Monitor,
                                if st == MonitorConnectionState::Active {
                                    ActivitySeverity::Success
                                } else {
                                    ActivitySeverity::Warning
                                },
                                &format!("Relay {st:?}"),
                                &detail,
                            );
                            emit_state_update(&app_handle);
                        }
                        RelayClientEvent::QueueEventReceived(qevt) => {
                            let now = chrono::Utc::now().timestamp_millis();
                            process_accepted_queue_event(
                                &app_handle,
                                &repo,
                                &vault,
                                &coordinator,
                                &last_evt_arc,
                                &last_join_arc,
                                &cur_settings,
                                qevt,
                                now,
                            )
                            .await;
                        }
                        RelayClientEvent::StatusSynced(_st) => {
                            emit_state_update(&app_handle);
                        }
                    }
                }
            });
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn process_accepted_queue_event(
    app: &AppHandle,
    repo: &SqliteRepository,
    vault: &EncryptedVault,
    coordinator: &JoinCoordinator,
    last_evt_arc: &Mutex<Option<QueueEvent>>,
    last_join_arc: &Mutex<Option<JoinAttempt>>,
    settings: &AppSettings,
    qevt: QueueEvent,
    now_epoch_ms: i64,
) {
    let inserted = repo.insert_queue_event(&qevt).unwrap_or(false);
    if !inserted {
        return;
    }
    *last_evt_arc.lock().expect("lock") = Some(qevt.clone());
    let _ = repo.append_activity(
        ActivityCategory::Queue,
        if qevt.status == QueueStatus::Open {
            ActivitySeverity::Success
        } else {
            ActivitySeverity::Info
        },
        &format!("Queue {:?}: {}", qevt.status, qevt.title),
        &qevt.raw_excerpt,
    );

    if qevt.status == QueueStatus::Open && settings.notifications.notify_on_queue_open {
        notify_user(
            app,
            settings,
            "JABAZ: Queue Open Detected",
            &qevt
                .destination_url
                .clone()
                .unwrap_or_else(|| qevt.title.clone()),
        );
    } else if qevt.status == QueueStatus::Closed && settings.notifications.notify_on_queue_close {
        notify_user(app, settings, "JABAZ: Queue Closed", &qevt.title);
    }

    if qevt.status == QueueStatus::Open && settings.auto_join.enabled {
        let op_token = vault
            .load()
            .ok()
            .and_then(|s| s.operator_api_token.clone());
        let opener = TauriUrlOpener { app: app.clone() };
        let attempt = coordinator
            .handle_queue_event(
                &qevt,
                settings,
                op_token.as_deref(),
                &opener,
                false,
                now_epoch_ms,
            )
            .await;
        *last_join_arc.lock().expect("lock") = Some(attempt.clone());
        if settings.notifications.notify_on_join_result {
            notify_user(
                app,
                settings,
                &format!("JABAZ Join: {:?}", attempt.status),
                &attempt.message,
            );
        }
    }

    emit_state_update(app);
}

#[tauri::command]
async fn stop_monitoring(app: AppHandle, state: State<'_, AppRuntimeState>) -> Result<(), String> {
    if let Some(tx) = state.monitor_shutdown.lock().expect("lock").take() {
        let _ = tx.send(true);
    }
    *state.monitor_state.lock().expect("lock") = MonitorConnectionState::Idle;
    *state.monitor_started_at.lock().expect("lock") = None;
    let _ = state.repo.append_activity(
        ActivityCategory::Monitor,
        ActivitySeverity::Info,
        "Queue monitor stopped",
        "Monitoring paused by user.",
    );
    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
async fn get_queue_history(state: State<'_, AppRuntimeState>) -> Result<Vec<QueueEvent>, String> {
    state.repo.list_queue_events(100).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_join_history(state: State<'_, AppRuntimeState>) -> Result<Vec<JoinAttempt>, String> {
    state.repo.list_join_attempts(100).map_err(|e| e.to_string())
}

#[tauri::command]
async fn trigger_manual_join(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    event_id: String,
) -> Result<JoinAttempt, String> {
    let events = state.repo.list_queue_events(100).map_err(|e| e.to_string())?;
    let event = events
        .into_iter()
        .find(|e| e.event_id == event_id)
        .ok_or_else(|| "Queue event not found".to_string())?;
    let settings = state.repo.load_settings().map_err(|e| e.to_string())?;
    let op_token = state
        .vault
        .load()
        .ok()
        .and_then(|s| s.operator_api_token.clone());
    let opener = TauriUrlOpener { app: app.clone() };
    let now = chrono::Utc::now().timestamp_millis();
    let attempt = state
        .join_coordinator
        .handle_queue_event(&event, &settings, op_token.as_deref(), &opener, true, now)
        .await;
    *state.last_join_attempt.lock().expect("lock") = Some(attempt.clone());
    emit_state_update(&app);
    Ok(attempt)
}

#[tauri::command]
async fn evaluate_announcement_dry_run(
    state: State<'_, AppRuntimeState>,
    request: QueueParseEvaluationRequest,
) -> Result<String, String> {
    let settings = state.repo.load_settings().map_err(|e| e.to_string())?;
    let mut temp_engine = QueueDetectionEngine::new(settings.monitor);
    let now = chrono::Utc::now().timestamp_millis();
    let payload = AnnouncementPayload {
        guild_id: request.guild_id,
        channel_id: request.channel_id,
        message_id: request.message_id,
        author_id: None,
        author_name: Some("Dry-Run Parser".into()),
        author_is_bot: true,
        content: request.content,
        embed_titles: vec![],
        embed_descriptions: vec![],
        embed_urls: request.embed_urls,
        component_urls: request.component_urls,
        timestamp_epoch_ms: now,
        source_mode: MonitorSourceMode::BotRelay,
    };
    match temp_engine.evaluate(&payload, now) {
        EvaluationOutcome::Accepted(evt) => serde_json::to_string_pretty(&evt).map_err(|e| e.to_string()),
        EvaluationOutcome::Filtered(reason) => Err(format!("Filtered: {reason}")),
        EvaluationOutcome::DuplicateSuppressed { suppressed_count, .. } => {
            Err(format!("Duplicate suppressed ({suppressed_count})"))
        }
    }
}

#[tauri::command]
async fn start_cps_benchmark(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
    config: CpsBenchmarkConfig,
) -> Result<CpsBenchmarkStats, String> {
    let stats = state
        .cps_engine
        .start(config.clone())
        .map_err(|e| e.to_string())?;

    if config.mode == CpsBenchmarkMode::SyntheticTimer {
        let engine = state.cps_engine.clone();
        let app_handle = app.clone();
        tokio::spawn(async move {
            let poll_engine = engine.clone();
            let poll_app = app_handle.clone();
            let ticker = tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                    let s = poll_engine.stats(config.target_cps);
                    let _ = poll_app.emit(CPS_UPDATED_EVENT, &s);
                    if !s.running {
                        break;
                    }
                }
            });
            let _ = engine.run_synthetic_cadence(config).await;
            let _ = ticker.await;
            let final_stats = engine.stats(1);
            let _ = app_handle.emit(CPS_UPDATED_EVENT, &final_stats);
        });
    }

    Ok(stats)
}

#[tauri::command]
async fn record_cps_manual_click(
    state: State<'_, AppRuntimeState>,
) -> Result<CpsBenchmarkStats, String> {
    state
        .cps_engine
        .record_event_at(Instant::now())
        .ok_or_else(|| "No active CPS benchmark session".to_string())
}

#[tauri::command]
async fn stop_cps_benchmark(state: State<'_, AppRuntimeState>) -> Result<CpsBenchmarkStats, String> {
    Ok(state
        .cps_engine
        .stop()
        .unwrap_or_else(|| state.cps_engine.stats(20)))
}

#[tauri::command]
async fn get_cps_benchmark_stats(
    state: State<'_, AppRuntimeState>,
) -> Result<CpsBenchmarkStats, String> {
    let settings = state.repo.load_settings().unwrap_or_default();
    Ok(state.cps_engine.stats(settings.cps_target))
}

#[tauri::command]
async fn get_activity_logs(state: State<'_, AppRuntimeState>) -> Result<Vec<ActivityLogEntry>, String> {
    state.repo.list_activity_logs(200).map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_activity_logs(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    state
        .repo
        .clear_activity_logs()
        .map_err(|e| e.to_string())?;
    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
async fn run_diagnostics(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<DiagnosticCheck>, String> {
    let now = chrono::Utc::now().timestamp_millis();
    let settings = state.repo.load_settings().unwrap_or_default();
    let mut auth = state.repo.load_auth_metadata().unwrap_or_default();
    auth.state = evaluate_session_lifecycle(&auth, now);
    let mut checks = Vec::new();

    // 1. Encrypted Vault
    let vault_res = state.vault.load();
    checks.push(DiagnosticCheck {
        id: "vault".into(),
        name: "Encrypted Credential Vault".into(),
        status: if vault_res.is_ok() {
            DiagnosticStatus::Pass
        } else {
            DiagnosticStatus::Fail
        },
        latency_ms: Some(1),
        summary: match &vault_res {
            Ok(_) => format!("Backend active: {}", state.vault.backend_name()),
            Err(e) => format!("Vault read error: {e}"),
        },
        remediation: vault_res
            .is_err()
            .then(|| "Reset corrupted vault under Settings -> Clear Stored Secrets.".into()),
        checked_at_epoch_ms: now,
    });

    // 2. SQLite Integrity
    let db_ok = state.repo.check_integrity().unwrap_or(false);
    checks.push(DiagnosticCheck {
        id: "sqlite".into(),
        name: "Local SQLite Persistence".into(),
        status: if db_ok {
            DiagnosticStatus::Pass
        } else {
            DiagnosticStatus::Fail
        },
        latency_ms: Some(1),
        summary: if db_ok {
            "WAL mode active; PRAGMA integrity_check passed.".into()
        } else {
            "SQLite integrity check failed.".into()
        },
        remediation: (!db_ok).then(|| "Verify disk permissions in %APPDATA%.".into()),
        checked_at_epoch_ms: now,
    });

    // 3. Discord OAuth2 Configuration
    let oauth_status = if settings.discord_client_id.trim().is_empty() {
        DiagnosticStatus::Unconfigured
    } else if auth.state == AuthConnectionState::Connected {
        DiagnosticStatus::Pass
    } else if auth.state == AuthConnectionState::Expired {
        DiagnosticStatus::Warn
    } else {
        DiagnosticStatus::Warn
    };
    checks.push(DiagnosticCheck {
        id: "oauth".into(),
        name: "Discord OAuth2 PKCE Session".into(),
        status: oauth_status,
        latency_ms: None,
        summary: match oauth_status {
            DiagnosticStatus::Unconfigured => {
                "Discord Application Client ID is not configured.".into()
            }
            DiagnosticStatus::Pass => format!(
                "Authenticated session active ({}).",
                auth.user.map(|u| u.username).unwrap_or_default()
            ),
            _ => format!("OAuth state is {:?}.", auth.state),
        },
        remediation: match oauth_status {
            DiagnosticStatus::Unconfigured => Some(
                "Enter your Discord Developer Portal Application Client ID and register the loopback redirect URI."
                    .into(),
            ),
            DiagnosticStatus::Pass => None,
            _ => Some("Click Login / Reconnect with Discord in the Account tab.".into()),
        },
        checked_at_epoch_ms: now,
    });

    // 4. Discord API Reachability
    let api_probe = probe_discord_gateway_rest(&state.http).await;
    checks.push(match api_probe {
        Ok(lat) => DiagnosticCheck {
            id: "discord_api".into(),
            name: "Discord API & Gateway Reachability".into(),
            status: DiagnosticStatus::Pass,
            latency_ms: Some(lat),
            summary: format!("GET /api/v10/gateway succeeded in {lat}ms."),
            remediation: None,
            checked_at_epoch_ms: now,
        },
        Err(e) => DiagnosticCheck {
            id: "discord_api".into(),
            name: "Discord API & Gateway Reachability".into(),
            status: DiagnosticStatus::Fail,
            latency_ms: None,
            summary: redact_secrets(&e.to_string()),
            remediation: Some("Verify outbound HTTPS access to discord.com.".into()),
            checked_at_epoch_ms: now,
        },
    });

    // 5. Authorized Bot / Relay Verification
    let secrets = vault_res.unwrap_or_default();
    let monitor_check = match settings.monitor.source_mode {
        MonitorSourceMode::DirectBotGateway => {
            if let Some(tok) = secrets.discord_bot_token.as_deref() {
                match verify_bot_channel_access(
                    &state.http,
                    tok,
                    &settings.monitor.guild_id,
                    &settings.monitor.channel_id,
                )
                .await
                {
                    Ok(diag) => DiagnosticCheck {
                        id: "bot_channel".into(),
                        name: "Authorized Bot Guild/Channel Access".into(),
                        status: if diag.reachable {
                            DiagnosticStatus::Pass
                        } else {
                            DiagnosticStatus::Warn
                        },
                        latency_ms: Some(diag.latency_ms),
                        summary: diag.detail,
                        remediation: (!diag.reachable)
                            .then(|| "Verify bot invite & View Channel permissions in Discord.".into()),
                        checked_at_epoch_ms: now,
                    },
                    Err(e) => DiagnosticCheck {
                        id: "bot_channel".into(),
                        name: "Authorized Bot Guild/Channel Access".into(),
                        status: DiagnosticStatus::Fail,
                        latency_ms: None,
                        summary: e.to_string(),
                        remediation: Some("Verify Bot Token and Message Content Intent.".into()),
                        checked_at_epoch_ms: now,
                    },
                }
            } else {
                DiagnosticCheck {
                    id: "bot_channel".into(),
                    name: "Authorized Bot Guild/Channel Access".into(),
                    status: DiagnosticStatus::Unconfigured,
                    latency_ms: None,
                    summary: "Direct Bot Gateway selected, but no Bot Token is stored.".into(),
                    remediation: Some(
                        "Save an authorized Bot Token or switch to JABAZ Bot Relay mode.".into(),
                    ),
                    checked_at_epoch_ms: now,
                }
            }
        }
        MonitorSourceMode::BotRelay | MonitorSourceMode::OperatorWebhook => {
            if settings.monitor.relay_base_url.trim().is_empty() {
                DiagnosticCheck {
                    id: "bot_relay".into(),
                    name: "JABAZ Bot Relay Service".into(),
                    status: DiagnosticStatus::Unconfigured,
                    latency_ms: None,
                    summary: "Relay URL not configured.".into(),
                    remediation: Some(
                        "Start jabaz-bot-relay and configure its HTTPS/local URL under Queue Monitor."
                            .into(),
                    ),
                    checked_at_epoch_ms: now,
                }
            } else {
                match probe_relay_health(&state.http, &settings.monitor.relay_base_url).await {
                    Ok((health, lat)) => DiagnosticCheck {
                        id: "bot_relay".into(),
                        name: "JABAZ Bot Relay Service".into(),
                        status: if health.discord_gateway_connected {
                            DiagnosticStatus::Pass
                        } else {
                            DiagnosticStatus::Warn
                        },
                        latency_ms: Some(lat),
                        summary: format!(
                            "Relay reachable ({lat}ms). Discord Gateway connected: {}.",
                            health.discord_gateway_connected
                        ),
                        remediation: (!health.discord_gateway_connected).then(|| {
                            "Relay is running in standby mode; configure DISCORD_BOT_TOKEN on relay host."
                                .into()
                        }),
                        checked_at_epoch_ms: now,
                    },
                    Err(e) => DiagnosticCheck {
                        id: "bot_relay".into(),
                        name: "JABAZ Bot Relay Service".into(),
                        status: DiagnosticStatus::Fail,
                        latency_ms: None,
                        summary: e,
                        remediation: Some(
                            "Ensure jabaz-bot-relay is running and reachable at the configured URL."
                                .into(),
                        ),
                        checked_at_epoch_ms: now,
                    },
                }
            }
        }
    };
    checks.push(monitor_check);

    let _ = state.repo.append_activity(
        ActivityCategory::Diagnostics,
        ActivitySeverity::Info,
        "Connection diagnostics completed",
        &format!("Executed {} health checks.", checks.len()),
    );
    emit_state_update(&app);
    Ok(checks)
}

#[tauri::command]
async fn sync_with_relay(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<SyncResponse, String> {
    let settings = state.repo.load_settings().map_err(|e| e.to_string())?;
    if settings.monitor.relay_base_url.trim().is_empty() {
        return Err("Relay Base URL is required for synchronization.".into());
    }
    let secrets = state.vault.load().unwrap_or_default();
    let (device_id, revision) = state.repo.get_sync_state().map_err(|e| e.to_string())?;
    let events = state.repo.list_queue_events(50).unwrap_or_default();
    let join_attempts = state.repo.list_join_attempts(50).unwrap_or_default();

    let envelope = SyncEnvelope {
        device_id,
        platform: "windows".into(),
        revision,
        sent_at_epoch_ms: chrono::Utc::now().timestamp_millis(),
        settings: Some(settings.clone()),
        events,
        join_attempts,
    };

    let resp = sync_envelope_with_relay(
        &state.http,
        &settings.monitor.relay_base_url,
        secrets.relay_api_key.as_deref(),
        &envelope,
    )
    .await?;

    for evt in &resp.envelope.events {
        let _ = state.repo.insert_queue_event(evt);
    }
    for att in &resp.envelope.join_attempts {
        let _ = state.repo.upsert_join_attempt(att);
    }
    let _ = state.repo.update_sync_revision(resp.envelope.revision);
    let _ = state.repo.append_activity(
        ActivityCategory::Sync,
        ActivitySeverity::Success,
        "Cross-device sync complete",
        &format!("Synced to revision {}.", resp.envelope.revision),
    );
    emit_state_update(&app);
    Ok(resp)
}

#[tauri::command]
async fn send_test_notification(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), String> {
    let settings = state.repo.load_settings().unwrap_or_default();
    app.notification()
        .builder()
        .title("JABAZ Queue Joiner")
        .body("Desktop notification channel verified and active.")
        .show()
        .map_err(|e| e.to_string())?;
    let _ = state.repo.append_activity(
        ActivityCategory::Settings,
        ActivitySeverity::Success,
        "Test notification dispatched",
        &format!("Notifications enabled: {}", settings.notifications.enabled),
    );
    emit_state_update(&app);
    Ok(())
}

fn setup_system_tray(app: &AppHandle) -> Result<(), tauri::Error> {
    let show_item = MenuItem::with_id(app, "show", "Open JABAZ Console", true, None::<&str>)?;
    let toggle_mon = MenuItem::with_id(
        app,
        "toggle_monitor",
        "Start / Stop Queue Monitor",
        true,
        None::<&str>,
    )?;
    let toggle_auto = MenuItem::with_id(
        app,
        "toggle_autojoin",
        "Toggle Auto-Join",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit JABAZ Queue Joiner", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &toggle_mon, &toggle_auto, &quit_item])?;

    let tray_icon = app.default_window_icon().cloned();
    let mut builder = TrayIconBuilder::with_id("jabaz-tray")
        .menu(&menu)
        .tooltip("JABAZ Queue Joiner")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "toggle_monitor" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let st = handle.state::<AppRuntimeState>();
                    let cur = *st.monitor_state.lock().expect("lock");
                    if cur == MonitorConnectionState::Idle {
                        let _ = start_monitoring(handle.clone(), st).await;
                    } else {
                        let _ = stop_monitoring(handle.clone(), st).await;
                    }
                });
            }
            "toggle_autojoin" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let st = handle.state::<AppRuntimeState>();
                    if let Ok(mut settings) = st.repo.load_settings() {
                        settings.auto_join.enabled = !settings.auto_join.enabled;
                        settings.updated_at_epoch_ms = chrono::Utc::now().timestamp_millis();
                        let _ = st.repo.save_settings(&settings);
                        emit_state_update(&handle);
                    }
                });
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = tray_icon {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }));
    }

    builder
        .setup(|app| {
            let runtime = AppRuntimeState::init(app.handle())?;
            app.manage(runtime);
            setup_system_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let st = app.state::<AppRuntimeState>();
                let minimize_to_tray = st
                    .repo
                    .load_settings()
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(true);
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_dashboard_snapshot,
            get_settings,
            save_settings,
            get_credential_status,
            save_bot_token,
            save_operator_token,
            save_relay_api_key,
            clear_stored_secrets,
            start_discord_oauth,
            refresh_discord_session,
            logout_discord,
            start_monitoring,
            stop_monitoring,
            get_queue_history,
            get_join_history,
            trigger_manual_join,
            evaluate_announcement_dry_run,
            start_cps_benchmark,
            record_cps_manual_click,
            stop_cps_benchmark,
            get_cps_benchmark_stats,
            get_activity_logs,
            clear_activity_logs,
            run_diagnostics,
            sync_with_relay,
            send_test_notification,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JABAZ Queue Joiner desktop application");
}
