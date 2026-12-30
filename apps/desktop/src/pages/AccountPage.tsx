import React, { useState } from "react";
import { KeyRound, LogIn, LogOut, RefreshCw, ShieldAlert, ShieldCheck } from "lucide-react";
import type { AppSettings, AuthSessionSummary } from "@shared-models";
import { desktopApi } from "../api/tauriClient";

interface Props {
  auth: AuthSessionSummary;
  settings: AppSettings;
  onRefresh: () => Promise<void>;
  onNotifyToast: (msg: string) => void;
}

export const AccountPage: React.FC<Props> = ({
  auth,
  settings,
  onRefresh,
  onNotifyToast,
}) => {
  const [clientId, setClientId] = useState(settings.discord_client_id || auth.client_id);
  const [redirectUri, setRedirectUri] = useState(
    settings.oauth_redirect_uri || "http://127.0.0.1:49215/oauth/callback"
  );
  const [busy, setBusy] = useState(false);

  const handleSaveClientConfig = async () => {
    setBusy(true);
    try {
      await desktopApi.saveSettings({
        ...settings,
        discord_client_id: clientId.trim(),
        oauth_redirect_uri: redirectUri.trim(),
      });
      await onRefresh();
      onNotifyToast("Discord OAuth2 configuration saved.");
    } catch (e) {
      onNotifyToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleLogin = async () => {
    setBusy(true);
    try {
      await desktopApi.saveSettings({
        ...settings,
        discord_client_id: clientId.trim(),
        oauth_redirect_uri: redirectUri.trim(),
      });
      await desktopApi.startDiscordOAuth(clientId.trim(), redirectUri.trim());
      await onRefresh();
      onNotifyToast("Discord OAuth2 PKCE authentication succeeded.");
    } catch (e) {
      onNotifyToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleRefreshSession = async () => {
    setBusy(true);
    try {
      await desktopApi.refreshDiscordSession();
      await onRefresh();
      onNotifyToast("Discord OAuth2 session refreshed.");
    } catch (e) {
      onNotifyToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleLogout = async () => {
    setBusy(true);
    try {
      await desktopApi.logoutDiscord();
      await onRefresh();
      onNotifyToast("Discord token revoked and session cleared.");
    } catch (e) {
      onNotifyToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const expiryText = auth.expires_at_epoch_ms
    ? new Date(auth.expires_at_epoch_ms).toLocaleString()
    : "—";

  return (
    <div className="stack-lg">
      <div className="notice notice-cyan">
        <ShieldCheck size={18} style={{ flexShrink: 0, marginTop: 2 }} />
        <div>
          <strong>OAuth2 PKCE + Minimum Scope Security:</strong> JABAZ uses Authorization Code Flow
          with PKCE (`S256`) and CSPRNG state verification requesting only `identify`. User passwords
          and personal user tokens are never requested, accepted, or stored.
        </div>
      </div>

      <div className="grid-2">
        {/* Profile Card */}
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">
              <KeyRound size={17} color="var(--accent-cyan)" />
              Discord Session
            </h3>
            <span
              className={`status-pill ${
                auth.state === "connected"
                  ? "pill-green"
                  : auth.state === "expiring_soon"
                  ? "pill-amber"
                  : auth.state === "error" || auth.state === "expired"
                  ? "pill-rose"
                  : "pill-muted"
              }`}
            >
              {auth.state.replace("_", " ")}
            </span>
          </div>

          {auth.user ? (
            <div className="row-between" style={{ padding: "8px 0" }}>
              <div className="row-wrap" style={{ gap: 14 }}>
                <img className="avatar" src={auth.user.avatar_url} alt={auth.user.username} />
                <div>
                  <div style={{ fontSize: 17, fontWeight: 700 }}>
                    {auth.user.global_name || auth.user.username}
                  </div>
                  <div className="mono field-hint">
                    @{auth.user.username} · ID {auth.user.id}
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <div className="field-hint">
              No active Discord OAuth2 session. Configure your Application Client ID and click{" "}
              <strong>Login with Discord</strong>.
            </div>
          )}

          <div className="stack-md" style={{ gap: 8, fontSize: 12.5 }}>
            <div className="row-between">
              <span className="field-hint">Granted Scopes</span>
              <span className="mono">{auth.scopes.join(", ") || "identify"}</span>
            </div>
            <div className="row-between">
              <span className="field-hint">Session Expiration</span>
              <span className="mono">{expiryText}</span>
            </div>
            <div className="row-between">
              <span className="field-hint">Token Encryption</span>
              <span className="mono">DPAPI + AES-256-GCM</span>
            </div>
          </div>

          {auth.last_error && (
            <div className="notice notice-rose">
              <ShieldAlert size={16} />
              <span>{auth.last_error}</span>
            </div>
          )}

          <div className="row-wrap" style={{ marginTop: 6 }}>
            <button
              className="btn btn-primary"
              disabled={busy || !clientId.trim()}
              onClick={handleLogin}
            >
              <LogIn size={15} />
              {auth.user ? "Reconnect Discord" : "Login with Discord"}
            </button>
            {auth.has_refresh_token && (
              <button className="btn" disabled={busy} onClick={handleRefreshSession}>
                <RefreshCw size={15} /> Refresh Token
              </button>
            )}
            {auth.user && (
              <button className="btn btn-danger" disabled={busy} onClick={handleLogout}>
                <LogOut size={15} /> Logout
              </button>
            )}
          </div>
        </div>

        {/* Client Configuration */}
        <div className="glass-panel stack-md">
          <div className="panel-header">
            <h3 className="panel-title">OAuth2 Application Configuration</h3>
          </div>
          <div className="field-group">
            <label className="field-label">Discord Application Client ID</label>
            <input
              className="input mono"
              placeholder="e.g. 1234567890123456789"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
            />
            <span className="field-hint">
              Numeric Discord Snowflake from Discord Developer Portal → OAuth2 (Public Client enabled).
            </span>
          </div>

          <div className="field-group">
            <label className="field-label">Loopback Redirect URI</label>
            <input
              className="input mono"
              value={redirectUri}
              onChange={(e) => setRedirectUri(e.target.value)}
            />
            <span className="field-hint">
              Register this exact URI under Discord Developer Portal → OAuth2 → Redirects.
            </span>
          </div>

          <div className="row-wrap">
            <button className="btn" disabled={busy} onClick={handleSaveClientConfig}>
              Save OAuth2 Settings
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
