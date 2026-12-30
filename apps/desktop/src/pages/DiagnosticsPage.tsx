import React, { useState } from "react";
import { Activity, RefreshCw } from "lucide-react";
import type { DiagnosticCheck } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  onNotifyToast: (msg: string) => void;
}

export const DiagnosticsPage: React.FC<Props> = ({ onNotifyToast }) => {
  const [checks, setChecks] = useState<DiagnosticCheck[]>([]);
  const [running, setRunning] = useState(false);

  const handleRun = async () => {
    setRunning(true);
    try {
      const res = await desktopApi.runDiagnostics();
      setChecks(res);
      onNotifyToast("Live connection & security diagnostics completed.");
    } catch (e) {
      onNotifyToast(String(e));
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="stack-lg">
      <div className="glass-panel row-between">
        <div>
          <h3 className="panel-title">
            <Activity size={17} color="var(--accent-cyan)" />
            Connection & Security Diagnostics
          </h3>
          <div className="field-hint" style={{ marginTop: 4 }}>
            Executes live probes against DPAPI Vault, SQLite WAL, Discord OAuth2, Discord API v10
            Gateway, and your configured Authorized Bot / Relay.
          </div>
        </div>
        <button className="btn btn-primary" disabled={running} onClick={handleRun}>
          <RefreshCw size={14} />
          {running ? "Running Probes..." : "Run Diagnostics"}
        </button>
      </div>

      {checks.length > 0 && (
        <div className="stack-md">
          {checks.map((chk) => (
            <div className="glass-panel" key={chk.id}>
              <div className="panel-header">
                <div className="panel-title">{chk.name}</div>
                <div className="row-wrap">
                  {chk.latency_ms !== null && (
                    <span className="mono field-hint">{chk.latency_ms}ms</span>
                  )}
                  <span
                    className={`status-pill ${
                      chk.status === "pass"
                        ? "pill-green"
                        : chk.status === "warn"
                        ? "pill-amber"
                        : chk.status === "fail"
                        ? "pill-rose"
                        : "pill-muted"
                    }`}
                  >
                    {chk.status}
                  </span>
                </div>
              </div>
              <div style={{ fontSize: 13.5 }}>{chk.summary}</div>
              {chk.remediation && (
                <div className="field-hint" style={{ marginTop: 6, color: "var(--accent-cyan)" }}>
                  Action: {chk.remediation}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
