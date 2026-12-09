import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { locale, t } from "./strings";
import { groupName, groupOrder, hookGroup, hookText } from "./hookTexts";
import type { HookGroup } from "./hookTexts";
import { defaultHooks, hookOn } from "./types";
import type { HookCatalogEntry, HookEvent, HookSettings, HookSetup, SettingsView } from "./types";

interface Props {
  events: HookEvent[];
  tabName: (tab: string) => string;
}

function time(ms: number) {
  return new Date(ms).toLocaleTimeString(locale(), { hour12: false });
}

function Switch({ on, disabled, label, onChange }: { on: boolean; disabled?: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      className={`switch${on ? " on" : ""}`}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => onChange(!on)}
    >
      <span className="switch-knob" />
    </button>
  );
}

function withChoice(hooks: HookSettings, entry: HookCatalogEntry, on: boolean): HookSettings {
  const events = { ...hooks.events };
  if (on === entry.defaultOn) delete events[entry.name];
  else events[entry.name] = on;
  return { ...hooks, events };
}

export function EventsPage({ events, tabName }: Props) {
  const [setup, setSetup] = useState<HookSetup | null>(null);
  const [catalog, setCatalog] = useState<HookCatalogEntry[]>([]);
  const [hooks, setHooks] = useState<HookSettings | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const saving = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    invoke<HookSetup>("hook_info").then(setSetup).catch(() => setSetup(null));
    invoke<HookCatalogEntry[]>("hook_catalog").then(setCatalog).catch(() => setCatalog([]));
    invoke<SettingsView>("get_settings")
      .then((v) => setHooks({ ...defaultHooks, ...v.settings.hooks }))
      .catch((e) => setSaveError(String(e)));
  }, []);

  const change = (next: HookSettings) => {
    setHooks(next);
    saving.current = saving.current
      .then(() => invoke<SettingsView>("get_settings"))
      .then((v) => invoke<SettingsView>("save_settings", { settings: { ...v.settings, hooks: next } }))
      .then(() => setSaveError(null))
      .catch((e) => setSaveError(String(e)));
  };

  const working = setup !== null && setup.hookFound && setup.settingsFile !== null && setup.error === null;
  const grouped = groupOrder
    .map((group) => ({ group, entries: catalog.filter((e) => (e.locked ? "locked" : hookGroup(e.name)) === group) }))
    .filter((g) => g.entries.length > 0);
  const permissionOff =
    hooks !== null && hooks.enabled && catalog.some((e) => e.name === "PermissionRequest" && !hookOn(hooks, e));

  const setGroup = (group: HookGroup, on: boolean) => {
    if (!hooks) return;
    let next = hooks;
    for (const entry of catalog) {
      if (!entry.locked && hookGroup(entry.name) === group) next = withChoice(next, entry, on);
    }
    change(next);
  };

  return (
    <div className="page-scroll">
      <div className="page page-wide hooks-page">
        <h1 className="page-title">{t.hooksTitle}</h1>

        <div className="hooks-intro">
          <p>{t.hooksIntro}</p>
          <ul>
            <li>{t.hooksUseStatus}</li>
            <li>{t.hooksUseApprove}</li>
            <li>{t.hooksUseNotify}</li>
          </ul>
          <p className="field-hint">{t.hooksOnlyReport}</p>
        </div>

        {hooks && (
          <div className="hooks-master">
            <Switch on={hooks.enabled} label={t.hooksMaster} onChange={(on) => change({ ...hooks, enabled: on })} />
            <div>
              <div className="hooks-master-label">{hooks.enabled ? t.hooksMasterOn : t.hooksMasterOff}</div>
              <div className="field-hint">{hooks.enabled ? t.hooksNewSessions : t.hooksOffMeans}</div>
            </div>
          </div>
        )}
        {saveError && <p className="field-bad">{saveError}</p>}
        {permissionOff && <p className="hooks-warn">{t.hooksPermissionOff}</p>}

        <div className="hooks-status">
          <span className={working ? "field-ok" : "field-bad"}>{working ? t.hooksWorking : t.hooksBroken}</span>
          {setup && (
            <details className="hooks-tech">
              <summary>{t.hooksTech}</summary>
              <div className="field-hint">
                {setup.hookFound ? t.hookFound : t.hookMissing}: {setup.hook}
              </div>
              <div className="field-hint">
                {t.hookPipe}: {setup.pipe}
              </div>
              {setup.settingsFile && (
                <div className="field-hint">
                  {t.hookSettings}: {setup.settingsFile}
                </div>
              )}
              {setup.error && <div className="field-bad">{setup.error}</div>}
            </details>
          )}
        </div>

        {hooks && (
          <div className={`hooks-groups${hooks.enabled ? "" : " muted"}`}>
            {grouped.map(({ group, entries }) => {
              const locked = group === "locked";
              const onCount = entries.filter((e) => hookOn(hooks, e)).length;
              return (
                <details key={group} className="hooks-group" open={!locked}>
                  <summary>
                    <span className="hooks-group-name">{groupName(group)}</span>
                    {!locked && (
                      <span className="hooks-group-count">
                        {onCount} / {entries.length}
                      </span>
                    )}
                    {!locked && (
                      <span className="hooks-group-actions">
                        <button
                          type="button"
                          className="link-button"
                          disabled={!hooks.enabled || onCount === entries.length}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={(e) => {
                            e.preventDefault();
                            setGroup(group, true);
                          }}
                        >
                          {t.hooksAllOn}
                        </button>
                        <button
                          type="button"
                          className="link-button"
                          disabled={!hooks.enabled || onCount === 0}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={(e) => {
                            e.preventDefault();
                            setGroup(group, false);
                          }}
                        >
                          {t.hooksAllOff}
                        </button>
                      </span>
                    )}
                  </summary>
                  {entries.map((entry) => {
                    const text = hookText(entry.name);
                    const on = hookOn(hooks, entry);
                    return (
                      <div key={entry.name} className={`hook-row${entry.locked ? " locked" : ""}`}>
                        <Switch
                          on={on}
                          disabled={entry.locked || !hooks.enabled}
                          label={text.label}
                          onChange={(value) => change(withChoice(hooks, entry, value))}
                        />
                        <div className="hook-body">
                          <div className="hook-title">
                            {text.label} <code className="hook-code">{entry.name}</code>
                            {entry.defaultOn && !entry.locked && <span className="hook-default">{t.hooksDefaultOn}</span>}
                          </div>
                          <div className="hook-what">{text.what}</div>
                          {text.off && (
                            <div className="hook-off">
                              {t.hooksIfOff}: {text.off}
                            </div>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </details>
              );
            })}
          </div>
        )}

        <h2 className="hooks-subtitle">{t.hooksRecent}</h2>
        {events.length === 0 ? (
          <p className="page-empty">{t.hookEventsEmpty}</p>
        ) : (
          <table className="events">
            <thead>
              <tr>
                <th>{t.hooksColTime}</th>
                <th>{t.hooksColTab}</th>
                <th>{t.hooksColEvent}</th>
                <th>{t.hooksColDetail}</th>
              </tr>
            </thead>
            <tbody>
              {events.map((e, i) => (
                <tr key={events.length - i}>
                  <td className="events-time">{time(e.at)}</td>
                  <td>{tabName(e.tab)}</td>
                  <td className="events-name" title={e.name}>
                    {hookText(e.name).label}
                  </td>
                  <td className="events-detail">{e.detail ?? ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
