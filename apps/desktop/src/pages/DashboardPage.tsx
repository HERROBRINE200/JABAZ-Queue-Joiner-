import React, { useEffect, useState } from "react";
import {
  Activity,
  Clock,
  ExternalLink,
  Play,
  Radio,
  ShieldCheck,
  Square,
  Zap,
} from "lucide-react";
import type { DashboardSnapshot, QueueStatus } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  snapshot: DashboardSnapshot;
  onNavigate: (tab: string) => void;
  onNotifyToast: (msg: string) => void;
  onRefresh: () => Promise<void>;
}

function formatDuration(totalSecs: number): string {
  const h = Math.floor(totalSecs / 3600);
  const m = Math.floor((totalSecs % 3600) / 60);
  const s = totalSecs % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function formatTime(epochMs: number): string {
  return new Date(epochMs).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function queueStatusPillClass(status: QueueStatus): string {
  switch (status) {
    case "open":
      return "pill-green";
    case "closing":
    case "paused":
      return "pill-amber";
    case "closed":
    case "full":
      return "pill-rose";
    default:
      return "pill-muted";
  }
}

export const DashboardPage: React.FC<Props> = ({
  snapshot,
  onNavigate,
  onNotifyToast,
  onRefresh,
}) => {
  const [liveUptime, setLiveUptime] = useState(snapshot.monitoring_uptime_secs);
  const isMonitoring =
    snapshot.monitor_state === "active" ||
    snapshot.monitor_state === "connecting" ||
    snapshot.monitor_state === "reconnecting";

  useEffect(() => {
    setLiveUptime(snapshot.monitoring_uptime_secs);
    if (!isMonitoring) return;
    const id = window.setInterval(() => setLiveUptime((u) => u + 1), 1000);
    return () => window.clearInterval(id);
  }, [snapshot.monitoring_uptime_secs, isMonitoring]);

  const toggleMonitor = async () => {
    try {
      if (isMonitoring) {
        await desktopApi.stopMonitoring();
        onNotifyToast("Queue monitoring stopped.");
      } else {
        await desktopApi.startMonitoring();
        onNotifyToast("Queue monitoring started.");
      }
      await onRefresh();
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  return (
    <div className="stack-lg">
      {/* Primary Telemetry Row */}
      <div className="grid-4">
        {/* Discord Connection Status */}
        <div className="glass-panel">
          <div className="panel-header">
            <span className="metric-label">Discord OAuth2</span>
            <ShieldCheck size={16} color="var(--accent-cyan)" />
          </div>
          <div className="row-between">
            <div>
              <div className="metric-value" style={{ fontSize: 18 }}>
                {snapshot.auth.user
                  ? snapshot.auth.user.global_name || `@${snapshot.auth.user.username}`
                  : "Not Connected"}
              </div>
              <div className="field-hint" style={{ marginTop: 4 }}>
                <span
                  className={`status-pill ${
                    snapshot.auth.state === "connected"
                      ? "pill-green"
                      : snapshot.auth.state === "expiring_soon"
                      ? "pill-amber"
                      : snapshot.auth.state === "error" || snapshot.auth.state === "expired"
                      ? "pill-rose"
                      : "pill-muted"
                  }`}
                >
                  <span className="pulse-dot" />
                  {snapshot.auth.state.replace("_", " ")}
                </span>
              </div>
            </div>
            {snapshot.auth.user?.avatar_url && (
              <img
                className="avatar"
                src={snapshot.auth.user.avatar_url}
                alt={snapshot.auth.user.username}
              />
            )}
          </div>
        </div>

        {/* Monitoring Status & Uptime */}
        <div className="glass-panel">
          <div className="panel-header">
            <span className="metric-label">Monitor Engine</span>
            <Radio size={16} color="var(--accent-purple-soft)" />
          </div>
          <div className="row-between">
            <div>
              <div className="metric-value mono" style={{ fontSize: 21 }}>
                {formatDuration(liveUptime)}
              </div>
              <div style={{ marginTop: 4 }}>
                <span
                  className={`status-pill ${
                    snapshot.monitor_state === "active"
                      ? "pill-cyan"
                      : snapshot.monitor_state === "reconnecting" ||
                        snapshot.monitor_state === "connecting"
                      ? "pill-amber"
                      : snapshot.monitor_state === "error"
                      ? "pill-rose"
                      : "pill-muted"
                  }`}
                >
                  <span className="pulse-dot" />
                  {snapshot.monitor_state}
                </span>
              </div>
            </div>
            <button
              className={`btn ${isMonitoring ? "btn-danger" : "btn-primary"}`}
              onClick={toggleMonitor}
            >
              {isMonitoring ? <Square size={14} /> : <Play size={14} />}
              {isMonitoring ? "Stop" : "Start"}
            </button>
          </div>
        </div>

        {/* Current Queue Status */}
        <div className="glass-panel">
          <div className="panel-header">
            <span className="metric-label">Current Queue State</span>
            <Activity size={16} color="var(--accent-cyan)" />
          </div>
          <div className="metric-value" style={{ fontSize: 22, textTransform: "uppercase" }}>
            {snapshot.queue_status}
          </div>
          <div style={{ marginTop: 6 }}>
            <span className={`status-pill ${queueStatusPillClass(snapshot.queue_status)}`}>
              <span className="pulse-dot" />
              {snapshot.queue_status === "open" ? "Entry Window Active" : `State: ${snapshot.queue_status}`}
            </span>
          </div>
        </div>

        {/* Auto-Join Configuration */}
        <div className="glass-panel">
          <div className="panel-header">
            <span className="metric-label">Auto-Join Policy</span>
            <Zap size={16} color="var(--accent-purple-soft)" />
          </div>
          <div className="row-between">
            <div>
              <div className="metric-value" style={{ fontSize: 20 }}>
                {snapshot.auto_join.enabled ? "ARMED" : "STANDBY"}
              </div>
              <div className="field-hint" style={{ marginTop: 4 }}>
                Cooldown {snapshot.auto_join.cooldown_seconds}s · Dedup{" "}
                {snapshot.auto_join.prevent_duplicates ? "ON" : "OFF"}
              </div>
            </div>
            <button className="btn" onClick={() => onNavigate("autojoin")}>
              Configure
            </button>
          </div>
        </div>
      </div>

      {/* Last Queue Event & Last Join Result */}
      <div className="grid-2">
        <div className="glass-panel">
          <div className="panel-header">
            <h3 className="panel-title">
              <Radio size={17} color="var(--accent-cyan)" />
              Last Queue Event
            </h3>
            {snapshot.last_queue_event && (
              <span className={`status-pill ${queueStatusPillClass(snapshot.last_queue_event.status)}`}>
                {snapshot.last_queue_event.status}
              </span>
            )}
          </div>
          {snapshot.last_queue_event ? (
            <div className="stack-md">
              <div>
                <div style={{ fontWeight: 600, fontSize: 15 }}>
                  {snapshot.last_queue_event.title}
                </div>
                <div className="field-hint" style={{ marginTop: 4 }}>
                  {snapshot.last_queue_event.raw_excerpt}
                </div>
              </div>
              <div className="row-between" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                <span className="mono">
                  <Clock size={12} style={{ verticalAlign: "middle", marginRight: 5 }} />
                  {formatTime(snapshot.last_queue_event.detected_at_epoch_ms)}
                </span>
                <span>
                  Confidence {Math.round(snapshot.last_queue_event.confidence_score * 100)}%
                </span>
              </div>
              {snapshot.last_queue_event.destination_url && (
                <div className="row-between">
                  <span className="mono field-hint" style={{ wordBreak: "break-all" }}>
                    {snapshot.last_queue_event.destination_url}
                  </span>
                  <button
                    className="btn btn-cyan"
                    onClick={async () => {
                      try {
                        await desktopApi.triggerManualJoin(snapshot.last_queue_event!.event_id);
                        onNotifyToast("Official queue destination opened.");
                        await onRefresh();
                      } catch (e) {
                        onNotifyToast(String(e));
                      }
                    }}
                  >
                    <ExternalLink size={14} /> Open Official
                  </button>
                </div>
              )}
            </div>
          ) : (
            <div className="field-hint">
              No queue announcements detected yet. Configure an authorized Bot Relay or Direct Bot
              Gateway in Queue Monitor to stream live events.
            </div>
          )}
        </div>

        <div className="glass-panel">
          <div className="panel-header">
            <h3 className="panel-title">
              <Zap size={17} color="var(--accent-purple-soft)" />
              Last Join Result
            </h3>
            {snapshot.last_join_attempt && (
              <span
                className={`status-pill ${
                  snapshot.last_join_attempt.status === "joined" ||
                  snapshot.last_join_attempt.status === "opened_destination" ||
                  snapshot.last_join_attempt.status === "api_submitted"
                    ? "pill-green"
                    : snapshot.last_join_attempt.status === "pending"
                    ? "pill-amber"
                    : snapshot.last_join_attempt.status === "failed" ||
                      snapshot.last_join_attempt.status === "blocked_by_policy"
                    ? "pill-rose"
                    : "pill-cyan"
                }`}
              >
                {snapshot.last_join_attempt.status.replace(/_/g, " ")}
              </span>
            )}
          </div>
          {snapshot.last_join_attempt ? (
            <div className="stack-md">
              <div style={{ fontSize: 14 }}>{snapshot.last_join_attempt.message}</div>
              <div className="row-between" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                <span>Action: {snapshot.last_join_attempt.action_taken}</span>
                <span className="mono">
                  {snapshot.last_join_attempt.latency_ms !== null
                    ? `${snapshot.last_join_attempt.latency_ms}ms`
                    : "—"}
                </span>
              </div>
              <div className="field-hint mono">
                Updated {formatTime(snapshot.last_join_attempt.updated_at_epoch_ms)}
              </div>
            </div>
          ) : (
            <div className="field-hint">
              No join attempts executed yet. JABAZ enforces duplicate protection and operator rate
              limits on every opening event.
            </div>
          )}
        </div>
      </div>

      {/* Recent Activity */}
      <div className="glass-panel">
        <div className="panel-header">
          <h3 className="panel-title">Recent Activity</h3>
          <button className="btn" onClick={() => onNavigate("activity")}>
            Full Activity Feed
          </button>
        </div>
        {snapshot.recent_activity.length === 0 ? (
          <div className="field-hint">No sanitized activity logged yet.</div>
        ) : (
          <div className="stack-md" style={{ gap: 8 }}>
            {snapshot.recent_activity.slice(0, 8).map((entry) => (
              <div className="log-row" key={entry.id}>
                <span className="mono field-hint">{formatTime(entry.timestamp_epoch_ms)}</span>
                <span
                  className={`status-pill ${
                    entry.severity === "success"
                      ? "pill-green"
                      : entry.severity === "warning"
                      ? "pill-amber"
                      : entry.severity === "error"
                      ? "pill-rose"
                      : "pill-purple"
                  }`}
                >
                  {entry.category}
                </span>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13 }}>{entry.title}</div>
                  <div className="field-hint">{entry.detail}</div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
