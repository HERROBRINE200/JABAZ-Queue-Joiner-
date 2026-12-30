import React, { useCallback, useEffect, useState } from "react";
import {
  Activity,
  Gauge,
  LayoutDashboard,
  Radio,
  ScrollText,
  ShieldCheck,
  SlidersHorizontal,
  Zap,
} from "lucide-react";
import type { SaveCredentialStatus } from "@shared-contracts";
import type {
  ActivityLogEntry,
  AppSettings,
  DashboardSnapshot,
  JoinAttempt,
  QueueEvent,
} from "@shared-models";
import { desktopApi } from "./api/tauriClient";
import { JabazLogo } from "./components/JabazLogo";
import { AccountPage } from "./pages/AccountPage";
import { ActivityPage } from "./pages/ActivityPage";
import { AutoJoinPage } from "./pages/AutoJoinPage";
import { CpsBenchmarkPage } from "./pages/CpsBenchmarkPage";
import { DashboardPage } from "./pages/DashboardPage";
import { DiagnosticsPage } from "./pages/DiagnosticsPage";
import { MonitorPage } from "./pages/MonitorPage";
import { SettingsPage } from "./pages/SettingsPage";

const NAV_ITEMS = [
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "account", label: "Discord Account", icon: ShieldCheck },
  { id: "monitor", label: "Queue Monitor", icon: Radio },
  { id: "autojoin", label: "Auto-Join", icon: Zap },
  { id: "cps", label: "CPS Benchmark", icon: Gauge },
  { id: "activity", label: "Activity Logs", icon: ScrollText },
  { id: "settings", label: "Notifications & Tray", icon: SlidersHorizontal },
  { id: "diagnostics", label: "Diagnostics", icon: Activity },
] as const;

export const App: React.FC = () => {
  const [activeTab, setActiveTab] = useState<string>("dashboard");
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [credentials, setCredentials] = useState<SaveCredentialStatus>({
    has_bot_token: false,
    has_operator_api_token: false,
    has_relay_api_key: false,
    vault_backend: "DPAPI + AES-256-GCM",
  });
  const [queueHistory, setQueueHistory] = useState<QueueEvent[]>([]);
  const [joinHistory, setJoinHistory] = useState<JoinAttempt[]>([]);
  const [activityLogs, setActivityLogs] = useState<ActivityLogEntry[]>([]);
  const [toast, setToast] = useState<string | null>(null);
  const [runtimeError, setRuntimeError] = useState<string | null>(null);

  const notifyToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((cur) => (cur === msg ? null : cur));
    }, 4200);
  }, []);

  const refreshAll = useCallback(async () => {
    try {
      const [snap, cfg, creds, qHist, jHist, logs] = await Promise.all([
        desktopApi.getDashboardSnapshot(),
        desktopApi.getSettings(),
        desktopApi.getCredentialStatus(),
        desktopApi.getQueueHistory(),
        desktopApi.getJoinHistory(),
        desktopApi.getActivityLogs(),
      ]);
      setSnapshot(snap);
      setSettings(cfg);
      setCredentials(creds);
      setQueueHistory(qHist);
      setJoinHistory(jHist);
      setActivityLogs(logs);
      setRuntimeError(null);
    } catch (e) {
      setRuntimeError(
        `Desktop IPC unavailable (${String(e)}). Launch inside the JABAZ Windows Tauri runtime.`
      );
    }
  }, []);

  useEffect(() => {
    refreshAll();
    const unlisten = desktopApi.onStateUpdated(() => {
      refreshAll();
    });
    return () => {
      unlisten.then((fn) => fn()).catch(() => {});
    };
  }, [refreshAll]);

  const activeMeta = NAV_ITEMS.find((n) => n.id === activeTab) ?? NAV_ITEMS[0];

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div>
          <div className="brand-header">
            <JabazLogo size={36} />
            <div className="brand-text">
              <div className="brand-title">JABAZ</div>
              <div className="brand-subtitle">Queue Joiner</div>
            </div>
          </div>

          <nav className="nav-list">
            {NAV_ITEMS.map((item) => {
              const Icon = item.icon;
              return (
                <button
                  key={item.id}
                  className={`nav-item ${activeTab === item.id ? "active" : ""}`}
                  onClick={() => setActiveTab(item.id)}
                >
                  <Icon size={17} />
                  <span className="nav-label">{item.label}</span>
                </button>
              );
            })}
          </nav>
        </div>

        <div className="sidebar-footer">
          <div className="row-between">
            <span className="metric-label">Engine</span>
            <span
              className={`status-pill ${
                snapshot?.monitor_state === "active" ? "pill-cyan" : "pill-muted"
              }`}
            >
              {snapshot?.monitor_state ?? "idle"}
            </span>
          </div>
          <div className="field-hint mono" style={{ fontSize: 11 }}>
            Vault: {credentials.vault_backend}
          </div>
        </div>
      </aside>

      <main className="main-stage">
        <header className="topbar">
          <div>
            <h1 className="page-title">{activeMeta.label}</h1>
            <p className="page-subtitle">
              Authorized Discord queue telemetry, compliant auto-join, and isolated benchmark suite
            </p>
          </div>
          <div className="topbar-actions">
            {snapshot && (
              <span
                className={`status-pill ${
                  snapshot.queue_status === "open" ? "pill-green" : "pill-purple"
                }`}
              >
                Queue: {snapshot.queue_status}
              </span>
            )}
          </div>
        </header>

        <div className="scroll-content">
          {runtimeError && (
            <div className="notice notice-amber" style={{ marginBottom: 16 }}>
              <span>{runtimeError}</span>
            </div>
          )}

          {snapshot && settings && (
            <>
              {activeTab === "dashboard" && (
                <DashboardPage
                  snapshot={snapshot}
                  onNavigate={setActiveTab}
                  onNotifyToast={notifyToast}
                  onRefresh={refreshAll}
                />
              )}
              {activeTab === "account" && (
                <AccountPage
                  auth={snapshot.auth}
                  settings={settings}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "monitor" && (
                <MonitorPage
                  settings={settings}
                  monitorState={snapshot.monitor_state}
                  credentials={credentials}
                  queueHistory={queueHistory}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "autojoin" && (
                <AutoJoinPage
                  settings={settings}
                  credentials={credentials}
                  joinHistory={joinHistory}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "cps" && (
                <CpsBenchmarkPage
                  settings={settings}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "activity" && (
                <ActivityPage
                  logs={activityLogs}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "settings" && (
                <SettingsPage
                  settings={settings}
                  onRefresh={refreshAll}
                  onNotifyToast={notifyToast}
                />
              )}
              {activeTab === "diagnostics" && (
                <DiagnosticsPage onNotifyToast={notifyToast} />
              )}
            </>
          )}
        </div>
      </main>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
};

export default App;
