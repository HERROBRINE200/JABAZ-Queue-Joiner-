import React, { useMemo, useState } from "react";
import { Download, ScrollText, Trash2 } from "lucide-react";
import type { ActivityCategory, ActivityLogEntry } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  logs: ActivityLogEntry[];
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

const CATEGORIES: Array<ActivityCategory | "all"> = [
  "all",
  "auth",
  "monitor",
  "queue",
  "join",
  "diagnostics",
  "settings",
  "security",
  "sync",
];

export const ActivityPage: React.FC<Props> = ({ logs, onRefresh, onNotifyToast }) => {
  const [filterCat, setFilterCat] = useState<ActivityCategory | "all">("all");
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return logs.filter((entry) => {
      if (filterCat !== "all" && entry.category !== filterCat) return false;
      if (!q) return true;
      return (
        entry.title.toLowerCase().includes(q) ||
        entry.detail.toLowerCase().includes(q)
      );
    });
  }, [logs, filterCat, query]);

  const handleExport = () => {
    const blob = new Blob([JSON.stringify(filtered, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `jabaz-activity-${Date.now()}.json`;
    a.click();
    URL.revokeObjectURL(url);
    onNotifyToast("Exported sanitized activity log JSON.");
  };

  return (
    <div className="stack-lg">
      <div className="glass-panel">
        <div className="row-between" style={{ flexWrap: "wrap", gap: 12 }}>
          <div className="row-wrap">
            {CATEGORIES.map((c) => (
              <button
                key={c}
                className={`btn ${filterCat === c ? "btn-cyan" : ""}`}
                onClick={() => setFilterCat(c)}
                style={{ padding: "6px 11px", fontSize: 12, textTransform: "capitalize" }}
              >
                {c}
              </button>
            ))}
          </div>
          <div className="row-wrap">
            <input
              className="input"
              style={{ width: 220 }}
              placeholder="Search logs..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <button className="btn" onClick={handleExport}>
              <Download size={14} /> Export
            </button>
            <button
              className="btn btn-danger"
              onClick={async () => {
                await desktopApi.clearActivityLogs();
                await onRefresh();
                onNotifyToast("Activity logs cleared.");
              }}
            >
              <Trash2 size={14} /> Clear
            </button>
          </div>
        </div>
      </div>

      <div className="glass-panel stack-md" style={{ gap: 8 }}>
        <div className="panel-header">
          <h3 className="panel-title">
            <ScrollText size={17} color="var(--accent-cyan)" />
            Sanitized Audit & Event Logs ({filtered.length})
          </h3>
        </div>
        {filtered.length === 0 ? (
          <div className="field-hint">No matching activity records found.</div>
        ) : (
          filtered.map((entry) => (
            <div className="log-row" key={entry.id}>
              <span className="mono field-hint">
                {new Date(entry.timestamp_epoch_ms).toLocaleTimeString()}
              </span>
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
                <div style={{ fontWeight: 600 }}>{entry.title}</div>
                <div className="field-hint">{entry.detail}</div>
              </div>
              <span className="mono field-hint">{entry.severity}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
};
