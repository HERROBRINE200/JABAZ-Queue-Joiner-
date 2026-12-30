use crate::storage::SqliteRepository;
use jabaz_models::{
    redact_secrets, validate_destination_url, ActivityCategory, ActivitySeverity, AppSettings,
    JoinAttempt, JoinStatus, QueueEvent, QueueStatus,
};
use serde_json::json;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use uuid::Uuid;

pub trait DestinationOpener: Send + Sync {
    fn open_url(&self, url: &str) -> Result<(), String>;
}

pub struct NoopOpener;
impl DestinationOpener for NoopOpener {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

pub struct JoinCoordinator {
    repo: SqliteRepository,
    http: reqwest::Client,
    in_flight_keys: Arc<Mutex<HashSet<String>>>,
    last_attempt_epoch_ms: Arc<Mutex<Option<i64>>>,
    rate_limited_until_epoch_ms: Arc<Mutex<Option<i64>>>,
}

impl JoinCoordinator {
    pub fn new(repo: SqliteRepository) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("JABAZ-Queue-Joiner/1.0")
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .expect("valid reqwest client");
        Self {
            repo,
            http,
            in_flight_keys: Arc::new(Mutex::new(HashSet::new())),
            last_attempt_epoch_ms: Arc::new(Mutex::new(None)),
            rate_limited_until_epoch_ms: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn handle_queue_event(
        &self,
        event: &QueueEvent,
        settings: &AppSettings,
        operator_api_token: Option<&str>,
        opener: &dyn DestinationOpener,
        is_manual_override: bool,
        now_epoch_ms: i64,
    ) -> JoinAttempt {
        let started = Instant::now();
        let attempt_id = Uuid::new_v4().to_string();

        if event.status != QueueStatus::Open && !is_manual_override {
            let att = JoinAttempt {
                attempt_id,
                event_id: event.event_id.clone(),
                idempotency_key: event.idempotency_key.clone(),
                status: JoinStatus::BlockedByPolicy,
                destination_url: event.destination_url.clone(),
                action_taken: "none".into(),
                message: format!("Queue status is {:?}; join skipped.", event.status),
                latency_ms: Some(0),
                http_status: None,
                created_at_epoch_ms: now_epoch_ms,
                updated_at_epoch_ms: now_epoch_ms,
            };
            let _ = self.repo.upsert_join_attempt(&att);
            return att;
        }

        if !settings.auto_join.enabled && !is_manual_override {
            let att = JoinAttempt {
                attempt_id,
                event_id: event.event_id.clone(),
                idempotency_key: event.idempotency_key.clone(),
                status: JoinStatus::BlockedByPolicy,
                destination_url: event.destination_url.clone(),
                action_taken: "paused".into(),
                message: "Auto-join is disabled; event logged for manual review.".into(),
                latency_ms: Some(0),
                http_status: None,
                created_at_epoch_ms: now_epoch_ms,
                updated_at_epoch_ms: now_epoch_ms,
            };
            let _ = self.repo.upsert_join_attempt(&att);
            return att;
        }

        // Duplicate prevention guard
        if settings.auto_join.prevent_duplicates {
            let already_in_flight = {
                let mut set = self.in_flight_keys.lock().expect("lock");
                !set.insert(event.idempotency_key.clone())
            };
            let already_persisted = self
                .repo
                .has_completed_or_pending_join_for_key(&event.idempotency_key)
                .unwrap_or(false);

            if already_in_flight || already_persisted {
                let att = JoinAttempt {
                    attempt_id,
                    event_id: event.event_id.clone(),
                    idempotency_key: event.idempotency_key.clone(),
                    status: JoinStatus::DuplicatePrevented,
                    destination_url: event.destination_url.clone(),
                    action_taken: "dedup_guard".into(),
                    message: "Duplicate join request prevented for this queue opening.".into(),
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                    http_status: None,
                    created_at_epoch_ms: now_epoch_ms,
                    updated_at_epoch_ms: now_epoch_ms,
                };
                let _ = self.repo.upsert_join_attempt(&att);
                let _ = self.repo.append_activity(
                    ActivityCategory::Join,
                    ActivitySeverity::Info,
                    "Duplicate join prevented",
                    &att.message,
                );
                return att;
            }
        }

        // Rate limit Retry-After backoff check
        if settings.auto_join.respect_rate_limits {
            let rl_until = *self.rate_limited_until_epoch_ms.lock().expect("lock");
            if let Some(until) = rl_until {
                if now_epoch_ms < until {
                    self.release_in_flight(&event.idempotency_key);
                    let wait_secs = ((until - now_epoch_ms) / 1000).max(1);
                    let att = JoinAttempt {
                        attempt_id,
                        event_id: event.event_id.clone(),
                        idempotency_key: event.idempotency_key.clone(),
                        status: JoinStatus::CooldownSkipped,
                        destination_url: event.destination_url.clone(),
                        action_taken: "rate_limit_backoff".into(),
                        message: format!(
                            "Deferred by queue operator rate limit (retry in {wait_secs}s)."
                        ),
                        latency_ms: Some(started.elapsed().as_millis() as u64),
                        http_status: Some(429),
                        created_at_epoch_ms: now_epoch_ms,
                        updated_at_epoch_ms: now_epoch_ms,
                    };
                    let _ = self.repo.upsert_join_attempt(&att);
                    return att;
                }
            }
        }

        // Cooldown guard
        if !is_manual_override {
            let cooldown_ms = (settings.auto_join.cooldown_seconds as i64) * 1000;
            let last_ts = *self.last_attempt_epoch_ms.lock().expect("lock");
            if let Some(prev) = last_ts {
                let elapsed = now_epoch_ms.saturating_sub(prev);
                if elapsed < cooldown_ms {
                    self.release_in_flight(&event.idempotency_key);
                    let rem_secs = ((cooldown_ms - elapsed) / 1000).max(1);
                    let att = JoinAttempt {
                        attempt_id,
                        event_id: event.event_id.clone(),
                        idempotency_key: event.idempotency_key.clone(),
                        status: JoinStatus::CooldownSkipped,
                        destination_url: event.destination_url.clone(),
                        action_taken: "cooldown_guard".into(),
                        message: format!(
                            "Skipped due to operator cooldown window ({rem_secs}s remaining)."
                        ),
                        latency_ms: Some(started.elapsed().as_millis() as u64),
                        http_status: None,
                        created_at_epoch_ms: now_epoch_ms,
                        updated_at_epoch_ms: now_epoch_ms,
                    };
                    let _ = self.repo.upsert_join_attempt(&att);
                    return att;
                }
            }
        }

        // Validate official destination URL if present
        let validated_url = match event.destination_url.as_deref() {
            Some(raw) => match validate_destination_url(
                raw,
                &settings.monitor.allowed_domains,
                settings.auto_join.require_domain_allowlist,
            ) {
                Ok(u) => Some(u.to_string()),
                Err(err) => {
                    self.release_in_flight(&event.idempotency_key);
                    let att = JoinAttempt {
                        attempt_id,
                        event_id: event.event_id.clone(),
                        idempotency_key: event.idempotency_key.clone(),
                        status: JoinStatus::BlockedByPolicy,
                        destination_url: event.destination_url.clone(),
                        action_taken: "policy_block".into(),
                        message: err.to_string(),
                        latency_ms: Some(started.elapsed().as_millis() as u64),
                        http_status: None,
                        created_at_epoch_ms: now_epoch_ms,
                        updated_at_epoch_ms: now_epoch_ms,
                    };
                    let _ = self.repo.upsert_join_attempt(&att);
                    return att;
                }
            },
            None => None,
        };

        // Persist explicit Pending state before executing external join destination/API
        let pending = JoinAttempt {
            attempt_id: attempt_id.clone(),
            event_id: event.event_id.clone(),
            idempotency_key: event.idempotency_key.clone(),
            status: JoinStatus::Pending,
            destination_url: validated_url.clone(),
            action_taken: "dispatching".into(),
            message: "Executing legitimate queue join workflow...".into(),
            latency_ms: None,
            http_status: None,
            created_at_epoch_ms: now_epoch_ms,
            updated_at_epoch_ms: now_epoch_ms,
        };
        let _ = self.repo.upsert_join_attempt(&pending);

        *self.last_attempt_epoch_ms.lock().expect("lock") = Some(now_epoch_ms);

        let mut final_status = JoinStatus::Failed;
        let mut action_taken = String::from("none");
        let mut message = String::from("No permitted join action was enabled.");
        let mut http_status: Option<u16> = None;

        // 1. Optional documented Operator Queue API integration
        if settings.auto_join.use_operator_api {
            if let Some(api_url) = settings
                .auto_join
                .operator_api_url
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
            {
                match validate_destination_url(api_url, &[], false) {
                    Ok(valid_api) => {
                        action_taken = "operator_api_post".into();
                        let mut req = self.http.post(valid_api.as_str()).json(&json!({
                            "event_id": event.event_id,
                            "idempotency_key": event.idempotency_key,
                            "guild_id": event.guild_id,
                            "channel_id": event.channel_id,
                            "destination_url": validated_url,
                        }));
                        if let Some(tok) = operator_api_token.filter(|t| !t.trim().is_empty()) {
                            req = req.bearer_auth(tok.trim());
                        }
                        match req.send().await {
                            Ok(resp) => {
                                let code = resp.status().as_u16();
                                http_status = Some(code);
                                if code == 429 {
                                    let retry_secs = resp
                                        .headers()
                                        .get("retry-after")
                                        .and_then(|h| h.to_str().ok())
                                        .and_then(|s| s.parse::<i64>().ok())
                                        .unwrap_or(30)
                                        .clamp(1, 300);
                                    *self.rate_limited_until_epoch_ms.lock().expect("lock") =
                                        Some(now_epoch_ms + retry_secs * 1000);
                                    final_status = JoinStatus::Failed;
                                    message = format!(
                                        "Operator API rate-limited (HTTP 429). Respecting Retry-After ({retry_secs}s)."
                                    );
                                } else if resp.status().is_success() {
                                    final_status = JoinStatus::ApiSubmitted;
                                    message = format!(
                                        "Official operator API accepted queue join (HTTP {code})."
                                    );
                                } else {
                                    final_status = JoinStatus::Failed;
                                    message = format!(
                                        "Operator API rejected queue join (HTTP {code})."
                                    );
                                }
                            }
                            Err(e) => {
                                final_status = JoinStatus::Failed;
                                message = format!(
                                    "Operator API request error: {}",
                                    redact_secrets(&e.to_string())
                                );
                            }
                        }
                    }
                    Err(e) => {
                        final_status = JoinStatus::BlockedByPolicy;
                        message = format!("Invalid operator API URL: {e}");
                    }
                }
            }
        }

        // 2. Open official queue entry destination URL when permitted
        if (settings.auto_join.auto_open_url || is_manual_override) && validated_url.is_some() {
            if let Some(url) = validated_url.as_deref() {
                match opener.open_url(url) {
                    Ok(()) => {
                        if final_status == JoinStatus::ApiSubmitted {
                            final_status = JoinStatus::Joined;
                            action_taken = "operator_api+open_url".into();
                            message = format!(
                                "Submitted operator API & opened official destination: {url}"
                            );
                        } else {
                            final_status = JoinStatus::OpenedDestination;
                            action_taken = "open_official_url".into();
                            message = format!("Opened official queue destination: {url}");
                        }
                    }
                    Err(e) => {
                        if final_status != JoinStatus::ApiSubmitted {
                            final_status = JoinStatus::Failed;
                            action_taken = "open_official_url_failed".into();
                            message = format!("Failed to open official URL: {e}");
                        }
                    }
                }
            }
        }

        if matches!(final_status, JoinStatus::Failed | JoinStatus::BlockedByPolicy) {
            self.release_in_flight(&event.idempotency_key);
        }

        let finished_epoch = chrono::Utc::now().timestamp_millis().max(now_epoch_ms);
        let result = JoinAttempt {
            attempt_id,
            event_id: event.event_id.clone(),
            idempotency_key: event.idempotency_key.clone(),
            status: final_status,
            destination_url: validated_url,
            action_taken,
            message: redact_secrets(&message),
            latency_ms: Some(started.elapsed().as_millis() as u64),
            http_status,
            created_at_epoch_ms: now_epoch_ms,
            updated_at_epoch_ms: finished_epoch,
        };
        let _ = self.repo.upsert_join_attempt(&result);

        let sev = match final_status {
            JoinStatus::Joined | JoinStatus::OpenedDestination | JoinStatus::ApiSubmitted => {
                ActivitySeverity::Success
            }
            JoinStatus::Failed | JoinStatus::BlockedByPolicy => ActivitySeverity::Error,
            _ => ActivitySeverity::Warning,
        };
        let _ = self.repo.append_activity(
            ActivityCategory::Join,
            sev,
            &format!("Join {:?}", final_status),
            &result.message,
        );

        result
    }

    fn release_in_flight(&self, key: &str) {
        if let Ok(mut guard) = self.in_flight_keys.lock() {
            guard.remove(key);
        }
    }
}
