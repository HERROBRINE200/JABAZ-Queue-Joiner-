import React, { useState } from "react";
import { FlaskConical, Lock, Play, Radio, ShieldAlert, Square } from "lucide-react";
import type { SaveCredentialStatus } from "@shared-contracts";
import type {
  AppSettings,
  MonitorConnectionState,
  MonitorSourceMode,
  QueueEvent,
} from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  settings: AppSettings;
  monitorState: MonitorConnectionState;
  credentials: SaveCredentialStatus;
  queueHistory: QueueEvent[];
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

export const MonitorPage: React.FC<Props> = ({
  settings,
  monitorState,
  credentials,
  queueHistory,
  onRefresh,
  onNotifyToast,
}) => {
  const [sourceMode, setSourceMode] = useState<MonitorSourceMode>(settings.monitor.source_mode);
  const [relayUrl, setRelayUrl] = useState(settings.monitor.relay_base_url);
  const [guildId, setGuildId] = useState(settings.monitor.guild_id);
  const [channelId, setChannelId] = useState(settings.monitor.channel_id);
  const [openKeywords, setOpenKeywords] = useState(settings.monitor.open_keywords.join(", "));
  const [closeKeywords, setCloseKeywords] = useState(settings.monitor.close_keywords.join(", "));
  const [allowedDomains, setAllowedDomains] = useState(settings.monitor.allowed_domains.join(", "));
  const [dedupSecs, setDedupSecs] = useState(String(settings.monitor.dedup_window_secs));

  const [botTokenInput, setBotTokenInput] = useState("");
  const [relayKeyInput, setRelayKeyInput] = useState("");

  // Honest Dry-Run Rule Evaluation tester
  const [dryContent, setDryContent] = useState("Queue is now open! Official entry: https://queue.example.com/join");
  const [dryResult, setDryResult] = useState<string | null>(null);

  const isRunning =
    monitorState === "active" ||
    monitorState === "connecting" ||
    monitorState === "reconnecting";

  const handleSaveMonitor = async () => {
    try {
      const updated: AppSettings = {
        ...settings,
        monitor: {
          ...settings.monitor,
          source_mode: sourceMode,
          relay_base_url: relayUrl.trim(),
          guild_id: guildId.trim(),
          channel_id: channelId.trim(),
          open_keywords: openKeywords
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean),
          close_keywords: closeKeywords
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean),
          allowed_domains: allowedDomains
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean),
          dedup_window_secs: Math.max(1, Number(dedupSecs) || 300),
        },
      };
      await desktopApi.saveSettings(updated);
      await onRefresh();
      onNotifyToast("Queue monitor configuration saved.");
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  const handleSaveSecrets = async () => {
    try {
      if (botTokenInput.trim()) {
        await desktopApi.saveBotToken(botTokenInput.trim());
        setBotTokenInput("");
      }
      if (relayKeyInput.trim()) {
        await desktopApi.saveRelayApiKey(relayKeyInput.trim());
        setRelayKeyInput("");
      }
      await onRefresh();
      onNotifyToast("Credentials encrypted in vault.");
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  const handleDryRun = async () => {
    try {
      const res = await desktopApi.evaluateAnnouncementDryRun({
        guild_id: guildId.trim() || "111111111111111111",
        channel_id: channelId.trim() || "222222222222222222",
        message_id: String(Date.now()),
        content: dryContent,
        embed_urls: [],
        component_urls: [],
      });
      setDryResult(res);
    } catch (e) {
      setDryResult(String(e));
    }
  };

  return (
    <div className="stack-lg">
      <div className="notice notice-purple">
        <ShieldAlert size={18} style={{ flexShrink: 0, marginTop: 2 }} />
        <div>
          <strong>Authorized Bot Requirement:</strong> Normal OAuth2 login does not grant access to
          read Discord server messages. Monitoring requires an authorized Discord Bot invited to the
          target guild with <em>View Channel</em>, <em>Read Message History</em>, and{" "}
          <em>Message Content Intent</em> (via JABAZ Bot Relay or Direct Bot Gateway).
        </div>
      </div>

      <div className="grid-2">
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <Radio size={17} color="var(--accent-cyan)" />
              Monitor Source & Channel
            </h3>
            <span className={`status-pill ${isRunning ? "pill-cyan" : "pill-muted"}`}>
              {monitorState}
            </span>
          </div>

          <div className="field-group">
            <label className="field-label">Source Mode</label>
            <select
              className="select"
              value={sourceMode}
              onChange={(e) => setSourceMode(e.target.value as MonitorSourceMode)}
            >
              <option value="bot_relay">JABAZ Bot Relay (Recommended — Multi-Device Sync)</option>
              <option value="direct_bot_gateway">Direct Authorized Bot Gateway (Local PC)</option>
              <option value="operator_webhook">Official Operator Event Feed</option>
            </select>
          </div>

          {sourceMode !== "direct_bot_gateway" && (
            <div className="field-group">
              <label className="field-label">Bot Relay / Feed Base URL</label>
              <input
                className="input mono"
                placeholder="https://relay.example.com or http://127.0.0.1:8787"
                value={relayUrl}
                onChange={(e) => setRelayUrl(e.target.value)}
              />
            </div>
          )}

          <div className="grid-2">
            <div className="field-group">
              <label className="field-label">Discord Guild (Server) ID</label>
              <input
                className="input mono"
                placeholder="17-20 digit snowflake"
                value={guildId}
                onChange={(e) => setGuildId(e.target.value)}
              />
            </div>
            <div className="field-group">
              <label className="field-label">Target Channel ID</label>
              <input
                className="input mono"
                placeholder="17-20 digit snowflake"
                value={channelId}
                onChange={(e) => setChannelId(e.target.value)}
              />
            </div>
          </div>

          <div className="field-group">
            <label className="field-label">Queue Open Keywords (comma-separated)</label>
            <input
              className="input"
              value={openKeywords}
              onChange={(e) => setOpenKeywords(e.target.value)}
            />
          </div>

          <div className="field-group">
            <label className="field-label">Queue Close Keywords (comma-separated)</label>
            <input
              className="input"
              value={closeKeywords}
              onChange={(e) => setCloseKeywords(e.target.value)}
            />
          </div>

          <div className="grid-2">
            <div className="field-group">
              <label className="field-label">Allowed Official Domains</label>
              <input
                className="input mono"
                placeholder="queue.example.com, discord.com"
                value={allowedDomains}
                onChange={(e) => setAllowedDomains(e.target.value)}
              />
            </div>
            <div className="field-group">
              <label className="field-label">Dedup Window (seconds)</label>
              <input
                className="input mono"
                type="number"
                min={1}
                value={dedupSecs}
                onChange={(e) => setDedupSecs(e.target.value)}
              />
            </div>
          </div>

          <div className="row-wrap">
            <button className="btn" onClick={handleSaveMonitor}>
              Save Monitor Rules
            </button>
            <button
              className={`btn ${isRunning ? "btn-danger" : "btn-primary"}`}
              onClick={async () => {
                try {
                  if (isRunning) {
                    await desktopApi.stopMonitoring();
                  } else {
                    await handleSaveMonitor();
                    await desktopApi.startMonitoring();
                  }
                  await onRefresh();
                } catch (e) {
                  onNotifyToast(String(e));
                }
              }}
            >
              {isRunning ? <Square size={14} /> : <Play size={14} />}
              {isRunning ? "Stop Monitoring" : "Start Monitoring"}
            </button>
          </div>
        </div>

        {/* Encrypted Bot/Relay Credentials + Dry Run Parser */}
        <div className="stack-md">
          <div className="glass-panel stack-md">
            <div className="panel-header">
              <h3 className="panel-title">
                <Lock size={17} color="var(--accent-purple-soft)" />
                Encrypted Bot / Relay Credentials
              </h3>
              <span className="status-pill pill-purple">{credentials.vault_backend}</span>
            </div>

            <div className="field-group">
              <label className="field-label">
                Authorized Discord Bot Token{" "}
                <span className="field-hint">
                  ({credentials.has_bot_token ? "Stored Encrypted" : "Not Set"})
                </span>
              </label>
              <input
                className="input mono"
                type="password"
                placeholder="Paste authorized Bot token (never user token)"
                value={botTokenInput}
                onChange={(e) => setBotTokenInput(e.target.value)}
              />
            </div>

            <div className="field-group">
              <label className="field-label">
                Relay API Key{" "}
                <span className="field-hint">
                  ({credentials.has_relay_api_key ? "Stored Encrypted" : "Optional"})
                </span>
              </label>
              <input
                className="input mono"
                type="password"
                placeholder="Bearer key for self-hosted jabaz-bot-relay"
                value={relayKeyInput}
                onChange={(e) => setRelayKeyInput(e.target.value)}
              />
            </div>

            <button
              className="btn btn-cyan"
              disabled={!botTokenInput.trim() && !relayKeyInput.trim()}
              onClick={handleSaveSecrets}
            >
              Encrypt & Save Credentials
            </button>
          </div>

          {/* Dry-Run Parser Verification */}
          <div className="glass-panel stack-md">
            <div className="panel-header">
              <h3 className="panel-title">
                <FlaskConical size={17} color="var(--accent-cyan)" />
                Dry-Run Announcement Parser
              </h3>
            </div>
            <textarea
              className="textarea mono"
              rows={3}
              value={dryContent}
              onChange={(e) => setDryContent(e.target.value)}
            />
            <button className="btn" onClick={handleDryRun}>
              Test Parsing & URL Validation Rules
            </button>
            {dryResult && (
              <pre
                className="mono"
                style={{
                  margin: 0,
                  padding: 10,
                  borderRadius: 8,
                  background: "rgba(5,4,10,0.8)",
                  fontSize: 11.5,
                  maxHeight: 160,
                  overflow: "auto",
                }}
              >
                {dryResult}
              </pre>
            )}
          </div>
        </div>
      </div>

      {/* Queue Event History */}
      <div className="glass-panel">
        <div className="panel-header">
          <h3 className="panel-title">Queue Event History</h3>
          <span className="field-hint">{queueHistory.length} events persisted in SQLite</span>
        </div>
        {queueHistory.length === 0 ? (
          <div className="field-hint">No queue events recorded yet.</div>
        ) : (
          <div className="stack-md" style={{ gap: 8 }}>
            {queueHistory.slice(0, 20).map((evt) => (
              <div className="log-row" key={evt.event_id}>
                <span className="mono field-hint">
                  {new Date(evt.detected_at_epoch_ms).toLocaleTimeString()}
                </span>
                <span
                  className={`status-pill ${
                    evt.status === "open"
                      ? "pill-green"
                      : evt.status === "closed" || evt.status === "full"
                      ? "pill-rose"
                      : "pill-amber"
                  }`}
                >
                  {evt.status}
                </span>
                <div>
                  <div style={{ fontWeight: 600 }}>{evt.title}</div>
                  <div className="field-hint">{evt.destination_url || evt.raw_excerpt}</div>
                </div>
                {evt.destination_url && (
                  <button
                    className="btn"
                    onClick={async () => {
                      try {
                        await desktopApi.triggerManualJoin(evt.event_id);
                        onNotifyToast("Opened official queue URL.");
                        await onRefresh();
                      } catch (e) {
                        onNotifyToast(String(e));
                      }
                    }}
                  >
                    Open URL
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
