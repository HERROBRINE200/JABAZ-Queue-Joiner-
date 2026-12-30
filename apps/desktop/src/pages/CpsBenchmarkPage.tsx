import React, { useEffect, useState } from "react";
import { Gauge, MousePointerClick, Play, ShieldCheck, Square } from "lucide-react";
import type {
  AppSettings,
  CpsBenchmarkMode,
  CpsBenchmarkStats,
} from "@shared-models";
import { MAX_CPS_TARGET, MIN_CPS_TARGET } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  settings: AppSettings;
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

const DEFAULT_STATS: CpsBenchmarkStats = {
  mode: "manual_input",
  target_cps: 20,
  elapsed_ms: 0,
  total_events: 0,
  current_cps: 0,
  average_cps: 0,
  peak_cps: 0,
  mean_interval_ms: 0,
  p95_jitter_ms: 0,
  stability_percent: 100,
  running: false,
  samples_cps: [],
};

export const CpsBenchmarkPage: React.FC<Props> = ({
  settings,
  onRefresh,
  onNotifyToast,
}) => {
  const [targetCps, setTargetCps] = useState<number>(settings.cps_target || 20);
  const [durationSecs, setDurationSecs] = useState<number>(10);
  const [mode, setMode] = useState<CpsBenchmarkMode>("manual_input");
  const [stats, setStats] = useState<CpsBenchmarkStats>(DEFAULT_STATS);

  useEffect(() => {
    desktopApi.getCpsBenchmarkStats().then(setStats).catch(() => {});
    const unlistenPromise = desktopApi.onCpsUpdated((s) => setStats(s));
    return () => {
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!stats.running || mode !== "manual_input") return;
    const id = window.setInterval(() => {
      desktopApi.getCpsBenchmarkStats().then(setStats).catch(() => {});
    }, 150);
    return () => window.clearInterval(id);
  }, [stats.running, mode]);

  const clampTarget = (v: number) =>
    Math.max(MIN_CPS_TARGET, Math.min(MAX_CPS_TARGET, Math.round(v) || 1));

  const handleSaveTarget = async (nextTarget: number) => {
    const clamped = clampTarget(nextTarget);
    setTargetCps(clamped);
    try {
      await desktopApi.saveSettings({ ...settings, cps_target: clamped });
      await onRefresh();
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  const handleStart = async () => {
    try {
      const clamped = clampTarget(targetCps);
      setTargetCps(clamped);
      const res = await desktopApi.startCpsBenchmark({
        target_cps: clamped,
        duration_secs: durationSecs,
        mode,
      });
      setStats(res);
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  const handleStop = async () => {
    try {
      const res = await desktopApi.stopCpsBenchmark();
      setStats(res);
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  const handleManualPadClick = async () => {
    if (!stats.running || mode !== "manual_input") return;
    try {
      const res = await desktopApi.recordCpsManualClick();
      setStats(res);
    } catch {
      // Ignore if test just elapsed
    }
  };

  // Build SVG sparkline points
  const sparkPoints = (() => {
    const arr = stats.samples_cps.length > 0 ? stats.samples_cps : [0];
    const maxVal = Math.max(targetCps, ...arr, 1);
    return arr
      .map((val, i) => {
        const x = arr.length === 1 ? 300 : (i / (arr.length - 1)) * 560;
        const y = 94 - (val / maxVal) * 80;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  })();

  return (
    <div className="stack-lg">
      <div className="notice notice-purple">
        <ShieldCheck size={18} style={{ flexShrink: 0, marginTop: 2 }} />
        <div>
          <strong>Isolated Local CPS Benchmark Module:</strong> This module is architecturally
          isolated from Discord and Queue Joiner pipelines. It never injects external OS clicks or
          interacts with Discord UI or rate limits.
        </div>
      </div>

      <div className="grid-2">
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <Gauge size={17} color="var(--accent-cyan)" />
              Target & Benchmark Configuration
            </h3>
            <span className="status-pill pill-cyan mono">TARGET: {targetCps} CPS</span>
          </div>

          <div className="field-group">
            <div className="row-between">
              <label className="field-label">Target CPS (1 – 1000)</label>
              <input
                className="input mono"
                style={{ width: 100, textAlign: "right" }}
                type="number"
                min={MIN_CPS_TARGET}
                max={MAX_CPS_TARGET}
                value={targetCps}
                onChange={(e) => setTargetCps(clampTarget(Number(e.target.value)))}
                onBlur={() => handleSaveTarget(targetCps)}
              />
            </div>
            <input
              type="range"
              min={MIN_CPS_TARGET}
              max={MAX_CPS_TARGET}
              value={targetCps}
              onChange={(e) => setTargetCps(clampTarget(Number(e.target.value)))}
              onMouseUp={() => handleSaveTarget(targetCps)}
              style={{ width: "100%", accentColor: "#22d3ee" }}
            />
            <div className="row-between field-hint mono">
              <span>1 CPS</span>
              <span>250</span>
              <span>500</span>
              <span>750</span>
              <span>1000 CPS (MAX)</span>
            </div>
          </div>

          <div className="grid-2">
            <div className="field-group">
              <label className="field-label">Benchmark Mode</label>
              <select
                className="select"
                value={mode}
                disabled={stats.running}
                onChange={(e) => setMode(e.target.value as CpsBenchmarkMode)}
              >
                <option value="manual_input">Manual Input Click Test</option>
                <option value="synthetic_timer">Local High-Res Timer Cadence</option>
              </select>
            </div>
            <div className="field-group">
              <label className="field-label">Duration (seconds)</label>
              <select
                className="select mono"
                value={durationSecs}
                disabled={stats.running}
                onChange={(e) => setDurationSecs(Number(e.target.value))}
              >
                <option value={5}>5s</option>
                <option value={10}>10s</option>
                <option value={30}>30s</option>
                <option value={60}>60s</option>
              </select>
            </div>
          </div>

          <div className="row-wrap">
            {!stats.running ? (
              <button className="btn btn-primary" onClick={handleStart}>
                <Play size={14} /> Start Benchmark
              </button>
            ) : (
              <button className="btn btn-danger" onClick={handleStop}>
                <Square size={14} /> Stop Benchmark
              </button>
            )}
          </div>
        </div>

        {/* Interactive Click Surface or Synthetic Cadence Live Display */}
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <MousePointerClick size={17} color="var(--accent-purple-soft)" />
              {mode === "manual_input" ? "Isolated Click Pad" : "Synthetic Cadence Monitor"}
            </h3>
            <span className={`status-pill ${stats.running ? "pill-green" : "pill-muted"}`}>
              {stats.running ? "RUNNING" : "READY"}
            </span>
          </div>

          {mode === "manual_input" ? (
            <button
              className="cps-pad"
              onMouseDown={handleManualPadClick}
              disabled={!stats.running}
              type="button"
            >
              <div className="metric-value mono" style={{ fontSize: 38, color: "var(--accent-cyan)" }}>
                {stats.current_cps.toFixed(1)} <span style={{ fontSize: 16 }}>CPS</span>
              </div>
              <div className="field-hint">
                {stats.running
                  ? `Click rapidly here! Target: ${targetCps} CPS`
                  : "Press Start Benchmark, then click inside this isolated pad."}
              </div>
            </button>
          ) : (
            <div className="cps-pad" style={{ cursor: "default" }}>
              <div className="metric-value mono" style={{ fontSize: 38, color: "var(--accent-purple-soft)" }}>
                {stats.current_cps.toFixed(1)} <span style={{ fontSize: 16 }}>CPS</span>
              </div>
              <div className="field-hint">
                Local Tokio cadence timer targeting {targetCps} Hz (in-memory only)
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Live Statistics */}
      <div className="grid-4">
        <div className="glass-panel">
          <div className="metric-label">Average CPS</div>
          <div className="metric-value mono">{stats.average_cps.toFixed(2)}</div>
        </div>
        <div className="glass-panel">
          <div className="metric-label">Peak 1s CPS</div>
          <div className="metric-value mono" style={{ color: "var(--accent-cyan)" }}>
            {stats.peak_cps.toFixed(1)}
          </div>
        </div>
        <div className="glass-panel">
          <div className="metric-label">Mean Interval / P95 Jitter</div>
          <div className="metric-value mono" style={{ fontSize: 18 }}>
            {stats.mean_interval_ms.toFixed(2)}ms · ±{stats.p95_jitter_ms.toFixed(2)}ms
          </div>
        </div>
        <div className="glass-panel">
          <div className="metric-label">Stability Score</div>
          <div className="metric-value mono" style={{ color: "var(--status-open)" }}>
            {stats.stability_percent.toFixed(1)}%
          </div>
        </div>
      </div>

      {/* Sparkline */}
      <div className="glass-panel">
        <div className="panel-header">
          <h3 className="panel-title">Per-Second Throughput Telemetry</h3>
          <span className="mono field-hint">
            Events: {stats.total_events} · Elapsed: {(stats.elapsed_ms / 1000).toFixed(1)}s
          </span>
        </div>
        <svg viewBox="0 0 560 100" style={{ width: "100%", height: 100 }}>
          <polyline
            fill="none"
            stroke="var(--accent-cyan)"
            strokeWidth="2.5"
            points={sparkPoints}
          />
        </svg>
      </div>
    </div>
  );
};
