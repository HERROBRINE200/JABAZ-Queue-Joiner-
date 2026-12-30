use jabaz_models::{
    validate_destination_url, MonitorConfig, MonitorSourceMode, QueueDestinationKind, QueueEvent,
    QueueStatus,
};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AnnouncementPayload {
    pub guild_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub author_is_bot: bool,
    pub content: String,
    pub embed_titles: Vec<String>,
    pub embed_descriptions: Vec<String>,
    pub embed_urls: Vec<String>,
    pub component_urls: Vec<String>,
    pub timestamp_epoch_ms: i64,
    pub source_mode: MonitorSourceMode,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FilterReason {
    #[error("Message belongs to guild '{actual}' instead of configured guild '{expected}'")]
    GuildMismatch { expected: String, actual: String },
    #[error("Message belongs to channel '{actual}' instead of configured channel '{expected}'")]
    ChannelMismatch { expected: String, actual: String },
    #[error("Missing or invalid message ID")]
    InvalidMessageId,
    #[error("Announcement contains no readable text or embeds")]
    EmptyAnnouncement,
    #[error("Announcement timestamp is outside acceptable staleness threshold")]
    StaleEvent,
    #[error("No recognizable queue state signal detected in message")]
    NoQueueSignal,
    #[error("Queue open signal detected, but no valid HTTPS official destination URL was found or allowed: {0}")]
    InvalidOrMissingDestination(String),
}

#[derive(Debug, Clone)]
pub enum EvaluationOutcome {
    Accepted(QueueEvent),
    DuplicateSuppressed {
        idempotency_key: String,
        suppressed_count: u32,
        existing_event_id: String,
    },
    Filtered(FilterReason),
}

#[derive(Debug, Clone)]
struct DedupRecord {
    event_id: String,
    detected_at_epoch_ms: i64,
    suppressed_count: u32,
}

pub struct QueueDetectionEngine {
    config: MonitorConfig,
    dedup_by_key: HashMap<String, DedupRecord>,
    seen_message_states: HashMap<String, QueueStatus>,
    recent_history: VecDeque<QueueEvent>,
    current_status: QueueStatus,
    max_history: usize,
    max_staleness_ms: i64,
}

impl QueueDetectionEngine {
    pub fn new(config: MonitorConfig) -> Self {
        Self {
            config,
            dedup_by_key: HashMap::new(),
            seen_message_states: HashMap::new(),
            recent_history: VecDeque::new(),
            current_status: QueueStatus::Unknown,
            max_history: 200,
            max_staleness_ms: 24 * 60 * 60 * 1000,
        }
    }

    pub fn update_config(&mut self, config: MonitorConfig) {
        self.config = config;
    }

    pub fn current_status(&self) -> QueueStatus {
        self.current_status
    }

    pub fn recent_events(&self) -> Vec<QueueEvent> {
        self.recent_history.iter().cloned().collect()
    }

    pub fn evaluate(&mut self, payload: &AnnouncementPayload, now_epoch_ms: i64) -> EvaluationOutcome {
        if payload.message_id.trim().is_empty() {
            return EvaluationOutcome::Filtered(FilterReason::InvalidMessageId);
        }

        if !self.config.guild_id.trim().is_empty()
            && payload.guild_id.trim() != self.config.guild_id.trim()
        {
            return EvaluationOutcome::Filtered(FilterReason::GuildMismatch {
                expected: self.config.guild_id.clone(),
                actual: payload.guild_id.clone(),
            });
        }

        if !self.config.channel_id.trim().is_empty()
            && payload.channel_id.trim() != self.config.channel_id.trim()
        {
            return EvaluationOutcome::Filtered(FilterReason::ChannelMismatch {
                expected: self.config.channel_id.clone(),
                actual: payload.channel_id.clone(),
            });
        }

        if payload.source_timestamp_invalid(now_epoch_ms, self.max_staleness_ms) {
            return EvaluationOutcome::Filtered(FilterReason::StaleEvent);
        }

        let combined_text = Self::combine_text(payload);
        if combined_text.trim().is_empty()
            && payload.embed_urls.is_empty()
            && payload.component_urls.is_empty()
        {
            return EvaluationOutcome::Filtered(FilterReason::EmptyAnnouncement);
        }

        let (status, confidence) = self.classify_status(&combined_text);
        if status == QueueStatus::Unknown {
            return EvaluationOutcome::Filtered(FilterReason::NoQueueSignal);
        }

        let (dest_kind, dest_url, url_error) = self.extract_and_validate_url(payload, &combined_text);
        if status == QueueStatus::Open && self.config.require_official_url && dest_url.is_none() {
            let reason = url_error.unwrap_or_else(|| "No official HTTPS URL attached".to_string());
            return EvaluationOutcome::Filtered(FilterReason::InvalidOrMissingDestination(reason));
        }

        let idempotency_key = compute_idempotency_key(
            &payload.guild_id,
            &payload.channel_id,
            &payload.message_id,
            status,
            dest_url.as_deref(),
        );

        self.evict_expired_dedups(now_epoch_ms);

        if let Some(rec) = self.dedup_by_key.get_mut(&idempotency_key) {
            rec.suppressed_count = rec.suppressed_count.saturating_add(1);
            let suppressed_count = rec.suppressed_count;
            let existing_event_id = rec.event_id.clone();
            if let Some(evt) = self
                .recent_history
                .iter_mut()
                .find(|e| e.idempotency_key == idempotency_key)
            {
                evt.duplicate_suppressed_count = suppressed_count;
            }
            return EvaluationOutcome::DuplicateSuppressed {
                idempotency_key,
                suppressed_count,
                existing_event_id,
            };
        }

        // Prevent duplicate open triggers for identical destination URL + state within dedup window across quick reposts
        let transition_key = compute_transition_dedup_key(
            &payload.guild_id,
            &payload.channel_id,
            status,
            dest_url.as_deref(),
        );
        if status == QueueStatus::Open {
            if let Some(rec) = self.dedup_by_key.get_mut(&transition_key) {
                rec.suppressed_count = rec.suppressed_count.saturating_add(1);
                return EvaluationOutcome::DuplicateSuppressed {
                    idempotency_key: transition_key,
                    suppressed_count: rec.suppressed_count,
                    existing_event_id: rec.event_id.clone(),
                };
            }
        }

        // If message_id was already seen with exact same status, suppress
        if self.seen_message_states.get(&payload.message_id) == Some(&status) {
            return EvaluationOutcome::DuplicateSuppressed {
                idempotency_key,
                suppressed_count: 1,
                existing_event_id: payload.message_id.clone(),
            };
        }

        let title = payload
            .embed_titles
            .first()
            .cloned()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| match status {
                QueueStatus::Open => "Queue Opened".into(),
                QueueStatus::Closing => "Queue Closing".into(),
                QueueStatus::Closed => "Queue Closed".into(),
                QueueStatus::Paused => "Queue Paused".into(),
                QueueStatus::Full => "Queue Full".into(),
                QueueStatus::Unknown => "Queue Update".into(),
            });

        let excerpt = combined_text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(220)
            .collect::<String>();

        let event = QueueEvent {
            event_id: Uuid::new_v4().to_string(),
            idempotency_key: idempotency_key.clone(),
            guild_id: payload.guild_id.clone(),
            channel_id: payload.channel_id.clone(),
            message_id: payload.message_id.clone(),
            author_id: payload.author_id.clone(),
            author_name: payload.author_name.clone(),
            status,
            title,
            raw_excerpt: excerpt,
            destination_kind: dest_kind,
            destination_url: dest_url,
            confidence_score: confidence,
            source_mode: payload.source_mode,
            detected_at_epoch_ms: now_epoch_ms,
            source_timestamp_epoch_ms: payload.timestamp_epoch_ms,
            duplicate_suppressed_count: 0,
        };

        self.dedup_by_key.insert(
            idempotency_key,
            DedupRecord {
                event_id: event.event_id.clone(),
                detected_at_epoch_ms: now_epoch_ms,
                suppressed_count: 0,
            },
        );
        if status == QueueStatus::Open {
            self.dedup_by_key.insert(
                transition_key,
                DedupRecord {
                    event_id: event.event_id.clone(),
                    detected_at_epoch_ms: now_epoch_ms,
                    suppressed_count: 0,
                },
            );
        } else {
            // When queue closes/pauses/fills, allow a subsequent Open announcement for the same URL later
            self.dedup_by_key
                .retain(|k, _| !k.starts_with("transition:"));
        }

        self.seen_message_states
            .insert(payload.message_id.clone(), status);
        self.current_status = status;

        self.recent_history.push_front(event.clone());
        while self.recent_history.len() > self.max_history {
            self.recent_history.pop_back();
        }

        EvaluationOutcome::Accepted(event)
    }

    fn combine_text(payload: &AnnouncementPayload) -> String {
        let mut parts = Vec::new();
        if !payload.content.trim().is_empty() {
            parts.push(payload.content.trim().to_string());
        }
        for t in &payload.embed_titles {
            if !t.trim().is_empty() {
                parts.push(t.trim().to_string());
            }
        }
        for d in &payload.embed_descriptions {
            if !d.trim().is_empty() {
                parts.push(d.trim().to_string());
            }
        }
        parts.join("\n")
    }

    fn classify_status(&self, combined_text: &str) -> (QueueStatus, f64) {
        let lower = combined_text.to_ascii_lowercase();

        // Guard against negated open announcements like "queue is not open"
        if lower.contains("not open") || lower.contains("isn't open") || lower.contains("no longer open")
        {
            return (QueueStatus::Closed, 0.92);
        }

        if matches_any(&lower, &self.config.close_keywords) {
            return (QueueStatus::Closed, 0.94);
        }
        if matches_any(&lower, &self.config.full_keywords) {
            return (QueueStatus::Full, 0.90);
        }
        if matches_any(&lower, &self.config.paused_keywords) {
            return (QueueStatus::Paused, 0.88);
        }
        if lower.contains("closing soon") || lower.contains("last chance") {
            return (QueueStatus::Closing, 0.84);
        }
        if matches_any(&lower, &self.config.open_keywords) {
            return (QueueStatus::Open, 0.95);
        }
        static FLEX_OPEN_RE: OnceLock<Regex> = OnceLock::new();
        let flex_open = FLEX_OPEN_RE.get_or_init(|| {
            Regex::new(r"\bqueue\b.{0,24}\bopen(?:ed|ing)?\b").expect("valid flex open regex")
        });
        if flex_open.is_match(&lower) {
            return (QueueStatus::Open, 0.90);
        }

        (QueueStatus::Unknown, 0.0)
    }

    fn extract_and_validate_url(
        &self,
        payload: &AnnouncementPayload,
        combined_text: &str,
    ) -> (QueueDestinationKind, Option<String>, Option<String>) {
        static URL_RE: OnceLock<Regex> = OnceLock::new();
        let re = URL_RE.get_or_init(|| {
            Regex::new(r#"(?i)\b((?:https?|javascript|data|file)://[^\s<>"')\]]+|javascript:[^\s<>"')\]]+)"#)
                .expect("valid url regex")
        });

        let mut candidates: Vec<(QueueDestinationKind, String)> = Vec::new();
        for u in &payload.component_urls {
            candidates.push((QueueDestinationKind::DiscordInteraction, u.clone()));
        }
        for u in &payload.embed_urls {
            candidates.push((QueueDestinationKind::OfficialUrl, u.clone()));
        }
        for m in re.find_iter(combined_text) {
            candidates.push((QueueDestinationKind::OfficialUrl, m.as_str().to_string()));
        }

        let mut last_err = None;
        for (kind, raw) in candidates {
            let trimmed = raw.trim_end_matches(['.', ',', ';', ')', ']']);
            match validate_destination_url(
                trimmed,
                &self.config.allowed_domains,
                !self.config.allowed_domains.is_empty(),
            ) {
                Ok(parsed) => {
                    return (kind, Some(parsed.to_string()), None);
                }
                Err(e) => {
                    last_err = Some(e.to_string());
                }
            }
        }

        (QueueDestinationKind::None, None, last_err)
    }

    fn evict_expired_dedups(&mut self, now_epoch_ms: i64) {
        let window_ms = (self.config.dedup_window_secs as i64) * 1000;
        self.dedup_by_key
            .retain(|_, rec| now_epoch_ms.saturating_sub(rec.detected_at_epoch_ms) <= window_ms);
    }
}

impl AnnouncementPayload {
    fn source_timestamp_invalid(&self, now_epoch_ms: i64, max_staleness_ms: i64) -> bool {
        if self.timestamp_epoch_ms <= 0 {
            return true;
        }
        now_epoch_ms.saturating_sub(self.timestamp_epoch_ms) > max_staleness_ms
    }
}

fn matches_any(haystack: &str, keywords: &[String]) -> bool {
    keywords
        .iter()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .any(|k| haystack.contains(&k))
}

pub fn compute_idempotency_key(
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    status: QueueStatus,
    destination_url: Option<&str>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(guild_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(channel_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(message_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(format!("{status:?}").as_bytes());
    hasher.update(b"|");
    hasher.update(destination_url.unwrap_or_default().trim().as_bytes());
    hex::encode(hasher.finalize())
}

pub fn compute_transition_dedup_key(
    guild_id: &str,
    channel_id: &str,
    status: QueueStatus,
    destination_url: Option<&str>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(guild_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(channel_id.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(format!("{status:?}").as_bytes());
    hasher.update(b"|");
    hasher.update(destination_url.unwrap_or_default().trim().as_bytes());
    format!("transition:{}", hex::encode(hasher.finalize()))
}

pub fn compute_reconnect_backoff_ms(attempt: u32, base_ms: u64, max_ms: u64, jitter_seed: u64) -> u64 {
    let exp = attempt.min(10);
    let raw = base_ms.saturating_mul(1u64 << exp).min(max_ms.max(base_ms));
    let jitter_span = (raw / 5).max(50);
    let jitter = jitter_seed % jitter_span;
    raw.saturating_add(jitter).min(max_ms.max(base_ms))
}
