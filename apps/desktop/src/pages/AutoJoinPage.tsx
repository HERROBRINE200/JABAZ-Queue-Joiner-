import React, { useState } from "react";
import { ShieldCheck, Zap } from "lucide-react";
import type { SaveCredentialStatus } from "@shared-contracts";
import type { AppSettings, JoinAttempt } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  settings: AppSettings;
  credentials: SaveCredentialStatus;
  joinHistory: JoinAttempt[];
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

export const AutoJoinPage: React.FC<Props> = ({
  settings,
  credentials,
  joinHistory,
  onRefresh,
  onNotifyToast,
}) => {
  const [form, setForm] = useState(settings.auto_join);
  const [operatorToken, setOperatorToken] = useState("");

  const handleSave = async () => {
    try {
      await desktopApi.saveSettings({
        ...settings,
        auto_join: form,
      });
      if (operatorToken.trim()) {
        await desktopApi.saveOperatorToken(operatorToken.trim());
        setOperatorToken("");
      }
      await onRefresh();
      onNotifyToast("Auto-join preferences saved.");
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  return (
    <div className="stack-lg">
      <div className="notice notice-cyan">
        <ShieldCheck size={18} style={{ flexShrink: 0, marginTop: 2 }} />
        <div>
          <strong>Compliant Automatic Join Workflow:</strong> When an authorized queue opening is
          detected, JABAZ opens the official HTTPS queue destination or calls an official operator
          API once per opening—strictly honoring duplicate guards, cooldowns, and rate limits.
        </div>
      </div>

      <div className="grid-2">
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <Zap size={17} color="var(--accent-purple-soft)" />
              Automatic Join Controls
            </h3>
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Enable Automatic Join</div>
              <div className="field-hint">
                Automatically trigger permitted join actions on new Queue Open events.
              </div>
            </div>
            <button
              className={`toggle ${form.enabled ? "on" : ""}`}
              onClick={() => setForm({ ...form, enabled: !form.enabled })}
              aria-label="Toggle Auto-Join"
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Auto-Open Official Destination URL</div>
              <div className="field-hint">
                Opens the validated HTTPS official queue entry URL in your system browser.
              </div>
            </div>
            <button
              className={`toggle ${form.auto_open_url ? "on" : ""}`}
              onClick={() => setForm({ ...form, auto_open_url: !form.auto_open_url })}
              aria-label="Toggle Auto-Open URL"
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Duplicate Join Prevention</div>
              <div className="field-hint">
                Never submit or open more than once per idempotency key / queue opening.
              </div>
            </div>
            <button
              className={`toggle ${form.prevent_duplicates ? "on" : ""}`}
              onClick={() =>
                setForm({ ...form, prevent_duplicates: !form.prevent_duplicates })
              }
              aria-label="Toggle Duplicate Prevention"
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Require Domain Allowlist</div>
              <div className="field-hint">
                Block URLs outside domains configured in Queue Monitor → Allowed Official Domains.
              </div>
            </div>
            <button
              className={`toggle ${form.require_domain_allowlist ? "on" : ""}`}
              onClick={() =>
                setForm({
                  ...form,
                  require_domain_allowlist: !form.require_domain_allowlist,
                })
              }
              aria-label="Toggle Domain Allowlist"
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Respect Discord & Operator Rate Limits</div>
              <div className="field-hint">
                Honors HTTP 429 Retry-After headers and pauses automated requests on throttle.
              </div>
            </div>
            <button
              className={`toggle ${form.respect_rate_limits ? "on" : ""}`}
              onClick={() =>
                setForm({ ...form, respect_rate_limits: !form.respect_rate_limits })
              }
              aria-label="Toggle Rate Limits"
            />
          </div>

          <div className="field-group">
            <label className="field-label">Join Cooldown Window (seconds)</label>
            <input
              className="input mono"
              type="number"
              min={1}
              max={3600}
              value={form.cooldown_seconds}
              onChange={(e) =>
                setForm({
                  ...form,
                  cooldown_seconds: Math.max(1, Math.min(3600, Number(e.target.value) || 15)),
                })
              }
            />
          </div>
        </div>

        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">Documented Operator Queue API</h3>
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Enable Operator API Integration</div>
              <div className="field-hint">
                POST normalized join intent JSON to an official documented queue endpoint.
              </div>
            </div>
            <button
              className={`toggle ${form.use_operator_api ? "on" : ""}`}
              onClick={() =>
                setForm({ ...form, use_operator_api: !form.use_operator_api })
              }
              aria-label="Toggle Operator API"
            />
          </div>

          <div className="field-group">
            <label className="field-label">Operator API Endpoint (HTTPS)</label>
            <input
              className="input mono"
              placeholder="https://api.operator.example/v1/queues/join"
              value={form.operator_api_url || ""}
              onChange={(e) =>
                setForm({
                  ...form,
                  operator_api_url: e.target.value.trim() ? e.target.value : null,
                })
              }
            />
          </div>

          <div className="field-group">
            <label className="field-label">
              Operator Bearer Token{" "}
              <span className="field-hint">
                ({credentials.has_operator_api_token ? "Encrypted in Vault" : "Optional"})
              </span>
            </label>
            <input
              className="input mono"
              type="password"
              placeholder="Optional Bearer token encrypted via DPAPI"
              value={operatorToken}
              onChange={(e) => setOperatorToken(e.target.value)}
            />
          </div>

          <button className="btn btn-primary" onClick={handleSave}>
            Save Auto-Join Preferences
          </button>
        </div>
      </div>

      {/* Join History */}
      <div className="glass-panel">
        <div className="panel-header">
          <h3 className="panel-title">Join Execution Ledger</h3>
        </div>
        {joinHistory.length === 0 ? (
          <div className="field-hint">No join attempts recorded yet.</div>
        ) : (
          <div className="stack-md" style={{ gap: 8 }}>
            {joinHistory.slice(0, 15).map((att) => (
              <div className="log-row" key={att.attempt_id}>
                <span className="mono field-hint">
                  {new Date(att.created_at_epoch_ms).toLocaleTimeString()}
                </span>
                <span
                  className={`status-pill ${
                    att.status === "joined" ||
                    att.status === "opened_destination" ||
                    att.status === "api_submitted"
                      ? "pill-green"
                      : att.status === "failed" || att.status === "blocked_by_policy"
                      ? "pill-rose"
                      : "pill-amber"
                  }`}
                >
                  {att.status.replace(/_/g, " ")}
                </span>
                <div>
                  <div style={{ fontWeight: 600 }}>{att.message}</div>
                  <div className="field-hint mono">{att.destination_url || att.action_taken}</div>
                </div>
                <span className="mono field-hint">
                  {att.latency_ms !== null ? `${att.latency_ms}ms` : ""}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
