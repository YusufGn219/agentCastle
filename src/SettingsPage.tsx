import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { languageNames, setLanguage, t } from "./strings";
import {
  FONT_SIZE_MAX,
  FONT_SIZE_MIN,
  clampFontSize,
  defaultHooks,
  defaultNotifications,
  defaultSession,
  defaultTerminal,
  noticeDelays,
  sessionDirModes,
  soundNames,
} from "./types";
import type {
  KindSetting,
  NotificationSettings,
  SessionDirMode,
  Settings,
  SettingsView,
  SoundName,
  TerminalSettings,
} from "./types";

const empty: Settings = {
  claudePath: null,
  vaultDir: null,
  rootDir: null,
  language: null,
  notifications: defaultNotifications,
  terminal: defaultTerminal,
  hooks: defaultHooks,
  session: defaultSession,
};

async function pickFolder(current: string | null): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false, defaultPath: current ?? undefined });
  return typeof picked === "string" ? picked : null;
}

async function pickProgram(current: string | null): Promise<string | null> {
  const picked = await open({
    directory: false,
    multiple: false,
    defaultPath: current ?? undefined,
    filters: [{ name: "Claude Code", extensions: ["exe", "cmd", "bat"] }],
  });
  return typeof picked === "string" ? picked : null;
}

const fontSizes = Array.from({ length: FONT_SIZE_MAX - FONT_SIZE_MIN + 1 }, (_, i) => FONT_SIZE_MIN + i);

type KindKey = "ask" | "yourTurn" | "error";

function KindRow({
  label,
  value,
  onChange,
}: {
  label: string;
  value: KindSetting;
  onChange: (next: KindSetting) => void;
}) {
  return (
    <div className="kind-row">
      <span className="kind-name">{label}</span>
      <label className="kind-check">
        <input
          type="checkbox"
          checked={value.enabled}
          onChange={(e) => onChange({ ...value, enabled: e.target.checked })}
        />
        {t.notifyOn}
      </label>
      <select
        className="field-input"
        value={value.sound}
        disabled={!value.enabled}
        onChange={(e) => onChange({ ...value, sound: e.target.value as SoundName })}
      >
        {soundNames.map((name) => (
          <option key={name} value={name}>
            {t.sounds[name]}
          </option>
        ))}
      </select>
    </div>
  );
}

function Field({
  label,
  hint,
  value,
  placeholder,
  status,
  onChange,
  browse,
}: {
  label: string;
  hint: string;
  value: string | null;
  placeholder?: string;
  status: { ok: boolean; text: string } | null;
  onChange: (v: string) => void;
  browse?: (current: string | null) => Promise<string | null>;
}) {
  const id = useId();
  const [browseError, setBrowseError] = useState<string | null>(null);
  const onBrowse = () => {
    if (!browse) return;
    browse(value || placeholder || null)
      .then((picked) => {
        setBrowseError(null);
        if (picked) onChange(picked);
      })
      .catch((e) => setBrowseError(String(e)));
  };
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <div className="field-row">
        <input
          id={id}
          className="field-input"
          value={value ?? ""}
          placeholder={placeholder}
          spellCheck={false}
          onChange={(e) => onChange(e.target.value)}
        />
        {browse && (
          <button type="button" className="secondary" onClick={onBrowse}>
            {t.browse}
          </button>
        )}
      </div>
      <span className="field-hint">{hint}</span>
      {status && <span className={status.ok ? "field-ok" : "field-bad"}>{status.text}</span>}
      {browseError && <span className="field-bad">{browseError}</span>}
    </div>
  );
}

export function SettingsPage({ onSaved }: { onSaved: (saved: SettingsView) => void }) {
  const [view, setView] = useState<SettingsView | null>(null);
  const [draft, setDraft] = useState<Settings>(empty);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<number | null>(null);

  const apply = (v: SettingsView) => {
    setView(v);
    setDraft({
      ...v.settings,
      terminal: { ...defaultTerminal, ...v.settings.terminal },
      session: { ...defaultSession, ...v.settings.session },
    });
    setError(null);
  };

  useEffect(() => {
    invoke<SettingsView>("get_settings").then(apply).catch((e) => setError(String(e)));
  }, []);

  const save = async () => {
    setSaving(true);
    try {
      const saved = await invoke<SettingsView>("save_settings", { settings: draft });
      apply(saved);
      setLanguage(saved.settings.language);
      setSavedAt(Date.now());
      onSaved(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const set = (key: "claudePath" | "vaultDir" | "rootDir") => (v: string) =>
    setDraft((d) => ({ ...d, [key]: v || null }));
  const notify = draft.notifications;
  const setNotify = (change: Partial<NotificationSettings>) =>
    setDraft((d) => ({ ...d, notifications: { ...d.notifications, ...change } }));
  const setKind = (key: KindKey) => (next: KindSetting) => setNotify({ [key]: next });
  const terminal = draft.terminal;
  const setTerminal = (change: Partial<TerminalSettings>) =>
    setDraft((d) => ({ ...d, terminal: { ...d.terminal, ...change } }));
  const claude = view?.claude;
  const session = draft.session;
  const setSession = (change: Partial<Settings["session"]>) =>
    setDraft((d) => ({ ...d, session: { ...d.session, ...change } }));

  return (
    <div className="page-scroll">
    <div className="page">
      <h1 className="page-title">{t.settings}</h1>
      {error && <p className="field-bad">{error}</p>}
      <Field
        label={t.claudePath}
        hint={t.claudePathHint}
        value={draft.claudePath}
        placeholder={claude?.path && !draft.claudePath ? claude.path : undefined}
        status={
          claude
            ? claude.version
              ? { ok: true, text: `${t.found}: ${claude.version}` }
              : { ok: false, text: `${t.notWorking}: ${claude.error ?? ""}` }
            : null
        }
        onChange={set("claudePath")}
        browse={pickProgram}
      />
      <Field
        label={t.vaultDir}
        hint={t.vaultDirHint}
        value={draft.vaultDir}
        status={view && view.settings.vaultDir ? { ok: view.vaultOk, text: view.vaultOk ? t.vaultOk : t.vaultBad } : null}
        onChange={set("vaultDir")}
        browse={pickFolder}
      />
      <Field
        label={t.rootDir}
        hint={t.rootDirHint}
        value={draft.rootDir}
        status={view && view.settings.rootDir ? { ok: view.rootOk, text: view.rootOk ? t.dirOk : t.dirBad } : null}
        onChange={set("rootDir")}
        browse={pickFolder}
      />
      <div className="field">
        <label className="field-label" htmlFor="session-mode">
          {t.sessionDir}
        </label>
        <select
          id="session-mode"
          className="field-input field-narrow"
          value={session.mode}
          onChange={(e) => setSession({ mode: e.target.value as SessionDirMode })}
        >
          {sessionDirModes.map((m) => (
            <option key={m} value={m}>
              {t.sessionDirModes[m]}
            </option>
          ))}
        </select>
        <span className="field-hint">{t.sessionDirHint}</span>
      </div>
      {session.mode === "custom" && (
        <Field
          label={t.sessionDirCustom}
          hint={t.sessionDirCustomHint}
          value={session.custom}
          status={null}
          onChange={(v) => setSession({ custom: v || null })}
          browse={pickFolder}
        />
      )}
      <label className="field">
        <span className="field-label">{t.language}</span>
        <select
          className="field-input"
          value={draft.language ?? "system"}
          onChange={(e) => setDraft((d) => ({ ...d, language: e.target.value === "system" ? null : e.target.value }))}
        >
          <option value="system">{t.languageSystem}</option>
          <option value="tr">{languageNames.tr}</option>
          <option value="en">{languageNames.en}</option>
        </select>
        <span className="field-hint">{t.languageHint}</span>
      </label>
      <h2 className="section-title">{t.notifications}</h2>
      <label className="field">
        <span className="check-field">
          <input type="checkbox" checked={notify.soundOn} onChange={(e) => setNotify({ soundOn: e.target.checked })} />
          {t.notifySound}
        </span>
        <span className="field-hint">{t.notifySoundHint}</span>
      </label>
      <KindRow label={t.askTitle} value={notify.ask} onChange={setKind("ask")} />
      <KindRow label={t.status.yourTurn} value={notify.yourTurn} onChange={setKind("yourTurn")} />
      <KindRow label={t.status.error} value={notify.error} onChange={setKind("error")} />
      <label className="field">
        <span className="field-label">{t.notifyDelay}</span>
        <select
          className="field-input"
          value={notify.delaySeconds}
          onChange={(e) => setNotify({ delaySeconds: Number(e.target.value) })}
        >
          {noticeDelays.map((n) => (
            <option key={n} value={n}>{`${n} ${t.secondsShort}`}</option>
          ))}
        </select>
        <span className="field-hint">{t.notifyDelayHint}</span>
      </label>
      <label className="field">
        <span className="check-field">
          <input
            type="checkbox"
            checked={notify.hideDetails}
            onChange={(e) => setNotify({ hideDetails: e.target.checked })}
          />
          {t.notifyHideDetails}
        </span>
        <span className="field-hint">{t.notifyHideDetailsHint}</span>
      </label>
      <h2 className="section-title">{t.terminal}</h2>
      <label className="field">
        <span className="field-label">{t.terminalFontSize}</span>
        <select
          className="field-input field-narrow"
          value={terminal.fontSize}
          onChange={(e) => setTerminal({ fontSize: clampFontSize(Number(e.target.value)) })}
        >
          {fontSizes.map((n) => (
            <option key={n} value={n}>{`${n} px`}</option>
          ))}
        </select>
        <span className="field-hint">{t.terminalFontSizeHint}</span>
      </label>
      <label className="field">
        <span className="check-field">
          <input
            type="checkbox"
            checked={terminal.composer}
            onChange={(e) => setTerminal({ composer: e.target.checked })}
          />
          {t.terminalComposer}
        </span>
        <span className="field-hint">{t.terminalComposerHint}</span>
      </label>
      <div className="page-actions">
        <button className="primary" onClick={save} disabled={saving}>
          {saving ? t.saving : t.save}
        </button>
        {savedAt && !saving && <span className="field-ok">{t.saved}</span>}
      </div>
      {view && <p className="field-hint">{`${t.settingsFile}: ${view.file}`}</p>}
    </div>
    </div>
  );
}
