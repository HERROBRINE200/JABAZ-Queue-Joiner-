//! Isolated local CPS benchmark module.
//! Strictly decoupled from Discord, queue monitoring, and auto-join logic.
//! Measures only local input click cadence or local synthetic high-resolution timer cadence (1..=1000 CPS).

use jabaz_models::{
    validate_cps_target, CpsBenchmarkConfig, CpsBenchmarkMode, CpsBenchmarkStats, ValidationError,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct BenchmarkSession {
    config: CpsBenchmarkConfig,
    started_at: Instant,
    running: bool,
    event_timestamps: Vec<Instant>,
    recent_window: VecDeque<Instant>,
    samples_cps: Vec<f64>,
    peak_cps: f64,
    last_sample_sec: u64,
    events_in_current_sec: u64,
}

#[derive(Clone)]
pub struct CpsBenchmarkEngine {
    state: Arc<Mutex<Option<BenchmarkSession>>>,
}

impl Default for CpsBenchmarkEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CpsBenchmarkEngine {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
        }
    }

    pub fn start(&self, config: CpsBenchmarkConfig) -> Result<CpsBenchmarkStats, ValidationError> {
        validate_cps_target(config.target_cps)?;
        let duration_secs = config.duration_secs.clamp(1, 120);
        let normalized = CpsBenchmarkConfig {
            target_cps: config.target_cps,
            duration_secs,
            mode: config.mode,
        };

        let mut guard = self.state.lock().expect("cps lock");
        *guard = Some(BenchmarkSession {
            config: normalized.clone(),
            started_at: Instant::now(),
            running: true,
            event_timestamps: Vec::with_capacity(4096),
            recent_window: VecDeque::with_capacity(2048),
            samples_cps: Vec::new(),
            peak_cps: 0.0,
            last_sample_sec: 0,
            events_in_current_sec: 0,
        });
        Ok(Self::compute_stats(guard.as_ref().unwrap(), Instant::now()))
    }

    pub fn record_event_at(&self, now: Instant) -> Option<CpsBenchmarkStats> {
        let mut guard = self.state.lock().expect("cps lock");
        let sess = guard.as_mut()?;
        if !sess.running {
            return Some(Self::compute_stats(sess, now));
        }
        let max_duration = Duration::from_secs(sess.config.duration_secs as u64);
        if now.duration_since(sess.started_at) >= max_duration {
            sess.running = false;
            return Some(Self::compute_stats(sess, now));
        }

        sess.event_timestamps.push(now);
        sess.recent_window.push_back(now);
        while let Some(&front) = sess.recent_window.front() {
            if now.duration_since(front) > Duration::from_secs(1) {
                sess.recent_window.pop_front();
            } else {
                break;
            }
        }
        let current_cps = sess.recent_window.len() as f64;
        if current_cps > sess.peak_cps {
            sess.peak_cps = current_cps;
        }

        let sec_bucket = now.duration_since(sess.started_at).as_secs();
        if sec_bucket > sess.last_sample_sec {
            sess.samples_cps.push(sess.events_in_current_sec as f64);
            sess.last_sample_sec = sec_bucket;
            sess.events_in_current_sec = 1;
        } else {
            sess.events_in_current_sec += 1;
        }

        Some(Self::compute_stats(sess, now))
    }

    pub fn stop(&self) -> Option<CpsBenchmarkStats> {
        let mut guard = self.state.lock().expect("cps lock");
        let sess = guard.as_mut()?;
        sess.running = false;
        if sess.events_in_current_sec > 0 {
            sess.samples_cps.push(sess.events_in_current_sec as f64);
            sess.events_in_current_sec = 0;
        }
        Some(Self::compute_stats(sess, Instant::now()))
    }

    pub fn stats(&self, target_fallback: u32) -> CpsBenchmarkStats {
        let mut guard = self.state.lock().expect("cps lock");
        let now = Instant::now();
        if let Some(sess) = guard.as_mut() {
            if sess.running
                && now.duration_since(sess.started_at)
                    >= Duration::from_secs(sess.config.duration_secs as u64)
            {
                sess.running = false;
            }
            Self::compute_stats(sess, now)
        } else {
            CpsBenchmarkStats {
                mode: CpsBenchmarkMode::ManualInput,
                target_cps: target_fallback.clamp(1, 1000),
                elapsed_ms: 0,
                total_events: 0,
                current_cps: 0.0,
                average_cps: 0.0,
                peak_cps: 0.0,
                mean_interval_ms: 0.0,
                p95_jitter_ms: 0.0,
                stability_percent: 100.0,
                running: false,
                samples_cps: vec![],
            }
        }
    }

    /// Runs an isolated high-resolution local timer benchmark up to 1000 CPS in memory only.
    pub async fn run_synthetic_cadence(
        &self,
        config: CpsBenchmarkConfig,
    ) -> Result<CpsBenchmarkStats, ValidationError> {
        let initial = self.start(config.clone())?;
        let target_cps = initial.target_cps;
        let interval_ns = 1_000_000_000u64 / (target_cps as u64);
        let interval = Duration::from_nanos(interval_ns);
        let start = Instant::now();
        let end = start + Duration::from_secs(config.duration_secs.clamp(1, 120) as u64);
        let mut next_tick = start;

        loop {
            let now = Instant::now();
            if now >= end {
                break;
            }
            {
                let guard = self.state.lock().expect("cps lock");
                if !guard.as_ref().map(|s| s.running).unwrap_or(false) {
                    break;
                }
            }
            self.record_event_at(now);
            next_tick += interval;
            let after = Instant::now();
            if next_tick > after {
                let remaining = next_tick - after;
                if remaining > Duration::from_millis(2) {
                    tokio::time::sleep(remaining - Duration::from_millis(1)).await;
                } else {
                    tokio::task::yield_now().await;
                }
            }
        }

        Ok(self.stop().unwrap_or(initial))
    }

    fn compute_stats(sess: &BenchmarkSession, now: Instant) -> CpsBenchmarkStats {
        let elapsed = now.duration_since(sess.started_at);
        let elapsed_ms = elapsed.as_millis() as u64;
        let elapsed_secs = (elapsed.as_secs_f64()).max(0.001);
        let total_events = sess.event_timestamps.len() as u64;
        let average_cps = (total_events as f64) / elapsed_secs;

        let recent_count = sess
            .recent_window
            .iter()
            .filter(|&&ts| now.duration_since(ts) <= Duration::from_secs(1))
            .count();
        let current_cps = if sess.running {
            recent_count as f64
        } else {
            0.0
        };

        let mut intervals_ms = Vec::new();
        for w in sess.event_timestamps.windows(2) {
            intervals_ms.push(w[1].duration_since(w[0]).as_secs_f64() * 1000.0);
        }

        let mean_interval_ms = if intervals_ms.is_empty() {
            0.0
        } else {
            intervals_ms.iter().sum::<f64>() / (intervals_ms.len() as f64)
        };

        let p95_jitter_ms = if intervals_ms.is_empty() {
            0.0
        } else {
            let mut jitters: Vec<f64> = intervals_ms
                .iter()
                .map(|iv| (iv - mean_interval_ms).abs())
                .collect();
            jitters.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let idx = ((jitters.len() as f64) * 0.95).floor() as usize;
            jitters[idx.min(jitters.len() - 1)]
        };

        let stability_percent = if mean_interval_ms <= f64::EPSILON {
            100.0
        } else {
            (100.0 * (1.0 - (p95_jitter_ms / mean_interval_ms))).clamp(0.0, 100.0)
        };

        CpsBenchmarkStats {
            mode: sess.config.mode,
            target_cps: sess.config.target_cps,
            elapsed_ms,
            total_events,
            current_cps,
            average_cps,
            peak_cps: sess.peak_cps,
            mean_interval_ms,
            p95_jitter_ms,
            stability_percent,
            running: sess.running,
            samples_cps: sess.samples_cps.clone(),
        }
    }
}
