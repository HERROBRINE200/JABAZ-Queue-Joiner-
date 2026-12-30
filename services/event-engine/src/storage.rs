use jabaz_models::{
    redact_secrets, ActivityCategory, ActivityLogEntry, ActivitySeverity, AppSettings,
    AuthSessionSummary, JoinAttempt, JoinStatus, QueueEvent,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Lock error")]
    Lock,
}

#[derive(Clone)]
pub struct SqliteRepository {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteRepository {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        Self::init_conn(conn)
    }

    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        Self::init_conn(conn)
    }

    fn init_conn(conn: Connection) -> Result<Self, StorageError> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS app_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                json_payload TEXT NOT NULL,
                updated_at_epoch_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS auth_metadata (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                json_payload TEXT NOT NULL,
                updated_at_epoch_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS queue_events (
                event_id TEXT PRIMARY KEY,
                idempotency_key TEXT NOT NULL UNIQUE,
                detected_at_epoch_ms INTEGER NOT NULL,
                status TEXT NOT NULL,
                json_payload TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_queue_events_time ON queue_events (detected_at_epoch_ms DESC);

            CREATE TABLE IF NOT EXISTS join_attempts (
                attempt_id TEXT PRIMARY KEY,
                event_id TEXT NOT NULL,
                idempotency_key TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at_epoch_ms INTEGER NOT NULL,
                updated_at_epoch_ms INTEGER NOT NULL,
                json_payload TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_join_attempts_key ON join_attempts (idempotency_key, created_at_epoch_ms DESC);

            CREATE TABLE IF NOT EXISTS activity_logs (
                id TEXT PRIMARY KEY,
                timestamp_epoch_ms INTEGER NOT NULL,
                category TEXT NOT NULL,
                severity TEXT NOT NULL,
                title TEXT NOT NULL,
                detail TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_activity_logs_time ON activity_logs (timestamp_epoch_ms DESC);

            CREATE TABLE IF NOT EXISTS sync_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                device_id TEXT NOT NULL,
                revision INTEGER NOT NULL
            );
            ",
        )?;

        let repo = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        repo.ensure_sync_state()?;
        Ok(repo)
    }

    fn ensure_sync_state(&self) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let existing: Option<(String, i64)> = conn
            .query_row(
                "SELECT device_id, revision FROM sync_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if existing.is_none() {
            conn.execute(
                "INSERT INTO sync_state (id, device_id, revision) VALUES (1, ?1, 0)",
                params![Uuid::new_v4().to_string()],
            )?;
        }
        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let payload: Option<String> = conn
            .query_row(
                "SELECT json_payload FROM app_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match payload {
            Some(raw) => Ok(serde_json::from_str(&raw)?),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let raw = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO app_settings (id, json_payload, updated_at_epoch_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET json_payload = excluded.json_payload, updated_at_epoch_ms = excluded.updated_at_epoch_ms",
            params![raw, settings.updated_at_epoch_ms],
        )?;
        Ok(())
    }

    pub fn load_auth_metadata(&self) -> Result<AuthSessionSummary, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let payload: Option<String> = conn
            .query_row(
                "SELECT json_payload FROM auth_metadata WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match payload {
            Some(raw) => Ok(serde_json::from_str(&raw)?),
            None => Ok(AuthSessionSummary::default()),
        }
    }

    pub fn save_auth_metadata(&self, summary: &AuthSessionSummary) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let raw = serde_json::to_string(summary)?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO auth_metadata (id, json_payload, updated_at_epoch_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET json_payload = excluded.json_payload, updated_at_epoch_ms = excluded.updated_at_epoch_ms",
            params![raw, now],
        )?;
        Ok(())
    }

    pub fn insert_queue_event(&self, event: &QueueEvent) -> Result<bool, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let raw = serde_json::to_string(event)?;
        let status = serde_json::to_string(&event.status)?;
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO queue_events (event_id, idempotency_key, detected_at_epoch_ms, status, json_payload)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                event.event_id,
                event.idempotency_key,
                event.detected_at_epoch_ms,
                status,
                raw
            ],
        )?;
        Ok(inserted > 0)
    }

    pub fn list_queue_events(&self, limit: usize) -> Result<Vec<QueueEvent>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let mut stmt = conn.prepare(
            "SELECT json_payload FROM queue_events ORDER BY detected_at_epoch_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn upsert_join_attempt(&self, attempt: &JoinAttempt) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let raw = serde_json::to_string(attempt)?;
        let status = serde_json::to_string(&attempt.status)?;
        conn.execute(
            "INSERT INTO join_attempts (attempt_id, event_id, idempotency_key, status, created_at_epoch_ms, updated_at_epoch_ms, json_payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(attempt_id) DO UPDATE SET status = excluded.status, updated_at_epoch_ms = excluded.updated_at_epoch_ms, json_payload = excluded.json_payload",
            params![
                attempt.attempt_id,
                attempt.event_id,
                attempt.idempotency_key,
                status,
                attempt.created_at_epoch_ms,
                attempt.updated_at_epoch_ms,
                raw
            ],
        )?;
        Ok(())
    }

    pub fn list_join_attempts(&self, limit: usize) -> Result<Vec<JoinAttempt>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let mut stmt = conn.prepare(
            "SELECT json_payload FROM join_attempts ORDER BY created_at_epoch_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn has_completed_or_pending_join_for_key(
        &self,
        idempotency_key: &str,
    ) -> Result<bool, StorageError> {
        let attempts = self.list_join_attempts(100)?;
        Ok(attempts.into_iter().any(|a| {
            a.idempotency_key == idempotency_key
                && matches!(
                    a.status,
                    JoinStatus::Pending
                        | JoinStatus::OpenedDestination
                        | JoinStatus::ApiSubmitted
                        | JoinStatus::Joined
                )
        }))
    }

    pub fn append_activity(
        &self,
        category: ActivityCategory,
        severity: ActivitySeverity,
        title: &str,
        detail: &str,
    ) -> Result<ActivityLogEntry, StorageError> {
        let entry = ActivityLogEntry {
            id: Uuid::new_v4().to_string(),
            category,
            severity,
            title: redact_secrets(title),
            detail: redact_secrets(detail),
            timestamp_epoch_ms: chrono::Utc::now().timestamp_millis(),
        };
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let cat = serde_json::to_string(&entry.category)?;
        let sev = serde_json::to_string(&entry.severity)?;
        conn.execute(
            "INSERT INTO activity_logs (id, timestamp_epoch_ms, category, severity, title, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                entry.id,
                entry.timestamp_epoch_ms,
                cat,
                sev,
                entry.title,
                entry.detail
            ],
        )?;
        Ok(entry)
    }

    pub fn list_activity_logs(&self, limit: usize) -> Result<Vec<ActivityLogEntry>, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let mut stmt = conn.prepare(
            "SELECT id, timestamp_epoch_ms, category, severity, title, detail
             FROM activity_logs ORDER BY timestamp_epoch_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let id: String = row.get(0)?;
            let timestamp_epoch_ms: i64 = row.get(1)?;
            let cat_raw: String = row.get(2)?;
            let sev_raw: String = row.get(3)?;
            let title: String = row.get(4)?;
            let detail: String = row.get(5)?;
            Ok((id, timestamp_epoch_ms, cat_raw, sev_raw, title, detail))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, timestamp_epoch_ms, cat_raw, sev_raw, title, detail) = r?;
            out.push(ActivityLogEntry {
                id,
                category: serde_json::from_str(&cat_raw)?,
                severity: serde_json::from_str(&sev_raw)?,
                title,
                detail,
                timestamp_epoch_ms,
            });
        }
        Ok(out)
    }

    pub fn clear_activity_logs(&self) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        conn.execute("DELETE FROM activity_logs", [])?;
        Ok(())
    }

    pub fn get_sync_state(&self) -> Result<(String, u64), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let (device_id, rev): (String, i64) =
            conn.query_row("SELECT device_id, revision FROM sync_state WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        Ok((device_id, rev.max(0) as u64))
    }

    pub fn update_sync_revision(&self, revision: u64) -> Result<(), StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        conn.execute(
            "UPDATE sync_state SET revision = ?1 WHERE id = 1",
            params![revision as i64],
        )?;
        Ok(())
    }

    pub fn check_integrity(&self) -> Result<bool, StorageError> {
        let conn = self.conn.lock().map_err(|_| StorageError::Lock)?;
        let res: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(res.eq_ignore_ascii_case("ok"))
    }
}
