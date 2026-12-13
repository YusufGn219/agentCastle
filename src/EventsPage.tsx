import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { confirm, open, save } from "@tauri-apps/plugin-dialog";
import { locale, t } from "./strings";
import { groupName, groupOrder, hookGroup, hookText } from "./hookTexts";
import type { HookGroup } from "./hookTexts";
import { HookChat } from "./HookChat";
import { ExtraList } from "./ExtraList";
import { HookEditor } from "./HookEditor";
import { Switch } from "./Switch";
import { defaultHooks, hookOn } from "./types";
import type { ExtraDraft, ExtraHook, HookCatalogEntry, Imported, PersonalHook, PersonalView, HookEvent, HookSettings, HookSetup, SettingsView } from "./types";
import { chatName } from "./types";

interface Props {
  events: HookEvent[];
}

function time(ms: number) {
  return new Date(ms).toLocaleTimeString(locale(), { hour12: false });
}

function withChoice(hooks: HookSettings, entry: HookCatalogEntry, on: boolean): HookSettings {
  const events = { ...hooks.events };
  if (on === entry.defaultOn) delete events[entry.name];
  else events[entry.name] = on;
  return { ...hooks, events };
}

export function EventsPage({ events }: Props) {
  const [setup, setSetup] = useState<HookSetup | null>(null);
  const [catalog, setCatalog] = useState<HookCatalogEntry[]>([]);
  const [hooks, setHooks] = useState<HookSettings | null>(null);
  const [extras, setExtras] = useState<ExtraHook[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [editor, setEditor] = useState<{ editing: ExtraHook | null; initial: ExtraDraft | null; n: number } | null>(null);
  const [chatOpen, setChatOpen] = useState(false);
  const [personal, setPersonal] = useState<PersonalView | null>(null);
  const [inbox, setInbox] = useState<{ n: number; text: string } | null>(null);
  const [extraEvents, setExtraEvents] = useState<string[]>([]);
  const [savedNote, setSavedNote] = useState(false);
  const [shareNote, setShareNote] = useState<string | null>(null);
  const [personalError, setPersonalError] = useState<string | null>(null);
  const [selection, setSelection] = useState<Set<string> | null>(null);
  const saving = useRef<Promise<unknown>>(Promise.resolve());

  const switchExtras = async (files: string[], enabled: boolean) => {
    try {
      let list: ExtraHook[] | null = null;
      for (const file of files) list = await invoke<ExtraHook[]>("extra_hook_set", { file, enabled });
      if (list) setExtras(list);
      setSaveError(null);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  const removeExtra = async (extra: ExtraHook) => {
    try {
      if (!(await confirm(`${t.hookEdDeleteAsk}\n\n${extra.id}`, { kind: "warning" }))) return;
      setExtras(await invoke<ExtraHook[]>("extra_hook_delete", { file: extra.file }));
      setSaveError(null);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  const switchPersonal = async (hook: PersonalHook, name: string, enabled: boolean) => {
    try {
      if (!enabled) {
        const guards = hook.event === "PreToolUse" || hook.event === "PermissionRequest";
        const message = [name, t.hooksPersonalConfirm, guards ? t.hooksPersonalProtect : ""].filter(Boolean).join("\n\n");
        if (!(await confirm(message, { kind: "warning", okLabel: t.hooksPersonalTurnOff, cancelLabel: t.hookEdCancel }))) return;
      }
      setPersonal(await invoke<PersonalView>("personal_hook_set", { key: hook.key, enabled }));
      setPersonalError(null);
    } catch (e) {
      setPersonalError(String(e));
    }
  };

  const importExtra = async () => {
    setShareNote(null);
    try {
      const source = await open({ multiple: false, directory: false, filters: [{ name: "Hook", extensions: ["json"] }] });
      if (typeof source !== "string") return;
      let result = await invoke<Imported>("extra_hook_import", { source, existing: "ask" });
      const conflicts = result.report.conflicts;
      if (conflicts.length > 0) {
        const replace = await confirm(`${t.hookImportReplaceMany}\n\n${conflicts.join(", ")}`, {
          kind: "warning",
          okLabel: t.hookImportOverwrite,
          cancelLabel: t.hookImportSkip,
        });
        result = await invoke<Imported>("extra_hook_import", { source, existing: replace ? "replace" : "skip" });
      }
      const { added, replaced, skipped } = result.report;
      const parts = [`${added} ${t.hookImportAdded}`];
      if (replaced > 0) parts.push(`${replaced} ${t.hookImportReplaced}`);
      if (skipped > 0) parts.push(`${skipped} ${t.hookImportSkipped}`);
      setExtras(result.hooks);
      setSavedNote(false);
      setSaveError(null);
      setShareNote(`${parts.join(", ")}. ${added + replaced > 0 ? t.hookImportOff : ""}`);
    } catch (e) {
      setSaveError(`${t.hookImportFailed}: ${String(e)}`);
    }
  };

  const exportMany = async (files: string[], name: string) => {
    setShareNote(null);
    try {
      const target = await save({ defaultPath: `${name}.json`, filters: [{ name: "Hook", extensions: ["json"] }] });
      if (!target) return;
      const count = await invoke<number>("extra_hook_export_many", { files, target });
      setSelection(null);
      setSaveError(null);
      setShareNote(`${t.hookExported} (${count}): ${target}`);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  const exportable = extras.filter((x) => !x.error).map((x) => x.file);

  const exportExtra = async (extra: ExtraHook) => {
    setShareNote(null);
    try {
      const target = await save({ defaultPath: `${extra.id}.json`, filters: [{ name: "Hook", extensions: ["json"] }] });
      if (!target) return;
      await invoke("extra_hook_export", { file: extra.file, target });
      setSaveError(null);
      setShareNote(`${t.hookExported}: ${target}`);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  useEffect(() => {
    invoke<PersonalView>("personal_hooks").then(setPersonal).catch(() => setPersonal(null));
    invoke<string[]>("extra_events").then(setExtraEvents).catch(() => setExtraEvents([]));
    invoke<ExtraHook[]>("extra_hooks").then(setExtras).catch(() => setExtras([]));
    invoke<HookSetup>("hook_info").then(setSetup).catch(() => setSetup(null));
    invoke<HookCatalogEntry[]>("hook_catalog").then(setCatalog).catch(() => setCatalog([]));
    invoke<SettingsView>("get_settings")
      .then((v) => setHooks({ ...defaultHooks, ...v.settings.hooks }))
      .catch((e) => setSaveError(String(e)));
  }, []);

  const toggleGuard = async (on: boolean) => {
    if (!hooks) return;
    if (!on && !(await confirm(t.hooksGuardOffAsk, { kind: "warning", okLabel: t.hooksGuardTurnOff, cancelLabel: t.hookEdCancel }))) return;
    change({ ...hooks, guard: on });
  };

  const change = (next: HookSettings) => {
    setHooks(next);
    saving.current = saving.current
      .then(() => invoke<SettingsView>("get_settings"))
      .then((v) => invoke<SettingsView>("save_settings", { settings: { ...v.settings, hooks: next } }))
      .then(() => setSaveError(null))
      .catch((e) => setSaveError(String(e)));
  };

  const working = setup !== null && setup.hookFound && setup.settingsFile !== null && setup.error === null;
  const required = catalog.filter((e) => e.required);
  const grouped = groupOrder
    .map((group) => ({
      group,
      entries: catalog.filter((e) => !e.required && (e.locked ? "locked" : hookGroup(e.name)) === group),
    }))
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
            <div className="hook-row">
              <Switch on={hooks.guard} label={t.hooksGuard} onChange={toggleGuard} />
              <div className="hook-body">
                <div className="hook-title">{t.hooksGuard}</div>
                <div className="hook-what">{t.hooksGuardWhat}</div>
                <div className="hook-off">
                  {t.hooksRequiredWhy}: {t.hooksGuardOff}
                </div>
              </div>
            </div>
            {required.length > 0 && (
              <details className="hooks-group" open>
                <summary>
                  <span className="hooks-group-name">{t.hooksRequired}</span>
                  <span className="hooks-group-count">
                    {required.length} / {required.length}
                  </span>
                </summary>
                <div className="field-hint hooks-required-hint">{t.hooksRequiredHint}</div>
                {required.map((entry) => {
                  const text = hookText(entry.name);
                  return (
                    <div key={entry.name} className="hook-row locked">
                      <Switch on={hooks.enabled} disabled label={text.label} onChange={() => undefined} />
                      <div className="hook-body">
                        <div className="hook-title">
                          {text.label} <code className="hook-code">{entry.name}</code>
                          <span className="hook-default">{t.hooksRequiredBadge}</span>
                        </div>
                        <div className="hook-what">{text.what}</div>
                        {text.off && (
                          <div className="hook-off">
                            {t.hooksRequiredWhy}: {text.off}
                          </div>
                        )}
                      </div>
                    </div>
                  );
                })}
              </details>
            )}
            <details className="hooks-group" open>
              <summary>
                <span className="hooks-group-name">{t.hooksExtra}</span>
                <span className="hooks-group-count">
                  {extras.filter((x) => x.enabled).length} / {extras.length}
                </span>
              </summary>
              <div className="field-hint hooks-required-hint">{t.hooksExtraHint}</div>
              {setup && !setup.extraFound && <div className="field-bad hooks-required-hint">{t.hooksExtraMissing}</div>}
              {extras.length === 0 && !editor && <div className="field-hint hooks-required-hint">{t.hooksExtraEmpty}</div>}
              {savedNote && !editor && <div className="field-ok hooks-required-hint">{t.hookEdSaved}</div>}
              {shareNote && !editor && <div className="field-ok hooks-required-hint">{shareNote}</div>}
              {saveError && <div className="field-bad hooks-required-hint">{saveError}</div>}
              {editor ? (
                <HookEditor
                  key={`${editor.editing?.file ?? "new"}-${editor.n}`}
                  events={extraEvents}
                  editing={editor.editing}
                  initial={editor.initial}
                  onReport={chatOpen ? (text) => setInbox((i) => ({ n: (i?.n ?? 0) + 1, text })) : undefined}
                  onSaved={(list) => {
                    setExtras(list);
                    setEditor(null);
                    setSavedNote(true);
                  }}
                  onCancel={() => setEditor(null)}
                />
              ) : (
                <div className="hooks-required-hint hook-new-row">
                  <button
                    type="button"
                    className="hook-button primary"
                    onClick={() => {
                      setSavedNote(false);
                      setEditor({ editing: null, initial: null, n: Date.now() });
                    }}
                  >
                    + {t.hooksNew}
                  </button>
                  <button type="button" className="hook-button" disabled={chatOpen} onClick={() => setChatOpen(true)}>
                    ✦ {t.hooksAsk}
                  </button>
                  <button type="button" className="hook-button" onClick={importExtra}>
                    {t.hookImport}
                  </button>
                  <button
                    type="button"
                    className="hook-button"
                    disabled={selection !== null || exportable.length === 0}
                    onClick={() => setSelection(new Set(exportable))}
                  >
                    {t.hookExport}
                  </button>
                </div>
              )}
              {chatOpen && (
                <HookChat
                  inbox={inbox}
                  onClose={() => setChatOpen(false)}
                  onImport={(draft) => {
                    setSavedNote(false);
                    setEditor({ editing: null, initial: draft, n: Date.now() });
                  }}
                />
              )}
              {selection && (
                <div className="hooks-required-hint hook-new-row">
                  <button
                    type="button"
                    className="hook-button primary"
                    disabled={selection.size === 0}
                    onClick={() => exportMany([...selection], "agentcastle-hooks")}
                  >
                    {t.hookExportSelected} ({selection.size})
                  </button>
                  <button type="button" className="hook-button" onClick={() => setSelection(null)}>
                    {t.hookEdCancel}
                  </button>
                </div>
              )}
              <ExtraList
                extras={extras}
                locked={!hooks.enabled || (setup !== null && !setup.extraFound)}
                editing={editor !== null}
                selection={selection}
                onSelect={(file) =>
                  setSelection((current) => {
                    const next = new Set(current ?? []);
                    if (!next.delete(file)) next.add(file);
                    return next;
                  })
                }
                onSwitch={switchExtras}
                onEdit={(extra) => {
                  setSavedNote(false);
                  setEditor({ editing: extra, initial: null, n: Date.now() });
                }}
                onExport={exportExtra}
                onExportGroup={exportMany}
                onRemove={removeExtra}
              />
            </details>
            {personal && (
              <details className="hooks-group">
                <summary>
                  <span className="hooks-group-name">{t.hooksPersonal}</span>
                  <span className="hooks-group-count">
                    {personal.hooks.filter((h) => h.enabled).length} / {personal.hooks.length}
                  </span>
                </summary>
                <div className="field-hint hooks-required-hint">{t.hooksPersonalHint}</div>
                {!personal.active && <div className="hooks-warn hooks-required-hint">{t.hooksPersonalOff}</div>}
                {personal.hooks.length === 0 && <div className="field-hint hooks-required-hint">{t.hooksPersonalEmpty}</div>}
                {personalError && <div className="field-bad hooks-required-hint">{personalError}</div>}
                {personal.hooks.map((h) => {
                  const name = h.command.replace(/\\/g, "/").split("/").pop() ?? h.command;
                  return (
                    <div key={h.key} className="hook-row">
                      <Switch on={h.enabled} label={name} onChange={(value) => switchPersonal(h, name, value)} />
                      <div className="hook-body">
                        <div className="hook-title">
                          {hookText(h.event).label} <code className="hook-code">{h.event}</code>
                          {h.matcher && <span className="hook-default">{t.hooksPersonalMatcher}: {h.matcher}</span>}
                        </div>
                        <div className="hook-what" title={h.command}>{name}</div>
                      </div>
                    </div>
                  );
                })}
                <div className="field-hint hooks-required-hint">
                  {t.hooksPersonalFile}: {personal.file}
                </div>
              </details>
            )}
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
                  <td>{chatName(e.project, e.chat, t.noProject)}</td>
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
