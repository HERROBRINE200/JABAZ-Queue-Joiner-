import React, { useState } from "react";
import { Bell, RefreshCw, ShieldAlert, SlidersHorizontal, Trash2 } from "lucide-react";
import type { AppSettings } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  settings: AppSettings;
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

export const SettingsPage: React.FC<Props> = ({
  settings,
  onRefresh,
  onNotifyToast,
}) => {
  const [form, setForm] = useState<AppSettings>(settings);

  const saveUpdated = async (next: AppSettings) => {
    setForm(next);
    try {
      await desktopApi.saveSettings(next);
      await onRefresh();
      onNotifyToast("Settings applied.");
    } catch (e) {
      onNotifyToast(String(e));
    }
  };

  return (
    <div className="stack-lg">
      <div className="grid-2">
        {/* Notification Settings */}
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <Bell size={17} color="var(--accent-cyan)" />
              Notification Preferences
            </h3>
            <button
              className="btn"
              onClick={async () => {
                try {
                  await desktopApi.sendTestNotification();
                  onNotifyToast("Desktop notification sent.");
                } catch (e) {
                  onNotifyToast(String(e));
                }
              }}
            >
              Test Alert
            </button>
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Enable Desktop Notifications</div>
              <div className="field-hint">Native Windows Toast alerts via Tauri runtime.</div>
            </div>
            <button
              className={`toggle ${form.notifications.enabled ? "on" : ""}`}
              onClick={() =>
                saveUpdated({
                  ...form,
                  notifications: {
                    ...form.notifications,
                    enabled: !form.notifications.enabled,
                  },
                })
              }
            />
          </div>

          <div className="switch-row">
            <span>Notify on Queue Open</span>
            <button
              className={`toggle ${form.notifications.notify_on_queue_open ? "on" : ""}`}
              onClick={() =>
                saveUpdated({
                  ...form,
                  notifications: {
                    ...form.notifications,
                    notify_on_queue_open: !form.notifications.notify_on_queue_open,
                  },
                })
              }
            />
          </div>

          <div className="switch-row">
            <span>Notify on Queue Close</span>
            <button
              className={`toggle ${form.notifications.notify_on_queue_close ? "on" : ""}`}
              onClick={() =>
                saveUpdated({
                  ...form,
                  notifications: {
                    ...form.notifications,
                    notify_on_queue_close: !form.notifications.notify_on_queue_close,
                  },
                })
              }
            />
          </div>

          <div className="switch-row">
            <span>Notify on Join Success / Failure</span>
            <button
              className={`toggle ${form.notifications.notify_on_join_result ? "on" : ""}`}
              onClick={() =>
                saveUpdated({
                  ...form,
                  notifications: {
                    ...form.notifications,
                    notify_on_join_result: !form.notifications.notify_on_join_result,
                  },
                })
              }
            />
          </div>

          <div className="switch-row">
            <span>Notify on Connection Drop / Reconnect</span>
            <button
              className={`toggle ${form.notifications.notify_on_connection_drop ? "on" : ""}`}
              onClick={() =>
                saveUpdated({
                  ...form,
                  notifications: {
                    ...form.notifications,
                    notify_on_connection_drop: !form.notifications.notify_on_connection_drop,
                  },
                })
              }
            />
          </div>
        </div>

        {/* Windows Tray, Autostart & Sync */}
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <SlidersHorizontal size={17} color="var(--accent-purple-soft)" />
              Windows Behavior & Sync
            </h3>
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Minimize to System Tray</div>
              <div className="field-hint">
                Closing the window keeps JABAZ monitoring quietly in the Windows tray.
              </div>
            </div>
            <button
              className={`toggle ${form.minimize_to_tray ? "on" : ""}`}
              onClick={() =>
                saveUpdated({ ...form, minimize_to_tray: !form.minimize_to_tray })
              }
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Start with Windows</div>
              <div className="field-hint">
                Launch JABAZ Queue Joiner automatically on Windows user sign-in.
              </div>
            </div>
            <button
              className={`toggle ${form.start_with_windows ? "on" : ""}`}
              onClick={() =>
                saveUpdated({ ...form, start_with_windows: !form.start_with_windows })
              }
            />
          </div>

          <div className="switch-row">
            <div>
              <div style={{ fontWeight: 600 }}>Cross-Device Relay Sync</div>
              <div className="field-hint">
                Synchronize settings, queue events, and join state with Android via Relay.
              </div>
            </div>
            <button
              className={`toggle ${form.sync_enabled ? "on" : ""}`}
              onClick={() =>
                saveUpdated({ ...form, sync_enabled: !form.sync_enabled })
              }
            />
          </div>

          <div className="row-wrap" style={{ marginTop: 6 }}>
            <button
              className="btn btn-cyan"
              onClick={async () => {
                try {
                  const res = await desktopApi.syncWithRelay();
                  await onRefresh();
                  onNotifyToast(
                    `Synced rev ${res.envelope.revision} (+${res.merged_events_count} events).`
                  );
                } catch (e) {
                  onNotifyToast(String(e));
                }
              }}
            >
              <RefreshCw size={14} /> Sync Now
            </button>
            <button
              className="btn btn-danger"
              onClick={async () => {
                try {
                  await desktopApi.clearStoredSecrets();
                  await onRefresh();
                  onNotifyToast("Encrypted credential vault cleared.");
                } catch (e) {
                  onNotifyToast(String(e));
                }
              }}
            >
              <Trash2 size={14} /> Clear Encrypted Vault
            </button>
          </div>

          <div className="notice notice-amber" style={{ marginTop: 6 }}>
            <ShieldAlert size={16} style={{ flexShrink: 0, marginTop: 2 }} />
            <span>
              All stored tokens are encrypted at rest via Windows DPAPI + AES-256-GCM and are
              never written to SQLite or log exports.
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};
