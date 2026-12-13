import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CATEGORIES, categoryName, defaultCategory } from "./categories";
import { hookText } from "./hookTexts";
import { ScriptRisks } from "./ScriptRisks";
import { t } from "./strings";
import type { ExtraDraft, ExtraHook, ExtraTest } from "./types";

const TOOL_EVENTS = ["PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"];
const TOOLS = ["Bash|PowerShell", "Bash", "PowerShell", "Edit", "Write", "Read", "Glob", "Grep", "WebFetch", "Task"];
const ACTIONS = ["block", "context", "log", "script"] as const;

const EMPTY: ExtraDraft = {
  id: "",
  event: "PreToolUse",
  matcher: "",
  description: "",
  action: "block",
  text: "",
  contains: "",
  script: "",
  category: "",
};

interface Props {
  events: string[];
  editing: ExtraHook | null;
  initial: ExtraDraft | null;
  onReport?: (text: string) => void;
  onSaved: (list: ExtraHook[]) => void;
  onCancel: () => void;
}

function actionText(action: string): { name: string; what: string } {
  switch (action) {
    case "log":
      return { name: t.hookActLog, what: t.hookActLogWhat };
    case "context":
      return { name: t.hookActContext, what: t.hookActContextWhat };
    case "block":
      return { name: t.hookActBlock, what: t.hookActBlockWhat };
    default:
      return { name: t.hookActScript, what: t.hookActScriptWhat };
  }
}

function problem(d: ExtraDraft): string | null {
  if (!/^[A-Za-z0-9_-]{1,48}$/.test(d.id)) return t.hookEdBadId;
  if (d.action === "script" && d.script.trim() === "") return t.hookEdBadScript;
  if (d.action === "context" && d.text.trim() === "") return t.hookEdBadText;
  return null;
}

export function HookEditor({ events, editing, initial, onReport, onSaved, onCancel }: Props) {
  const [draft, setDraft] = useState<ExtraDraft>(
    editing
      ? {
          id: editing.id,
          event: editing.event,
          matcher: editing.matcher,
          description: editing.description,
          action: editing.action,
          text: editing.text,
          contains: editing.contains,
          script: editing.script,
          category: editing.category,
        }
      : (initial ?? EMPTY),
  );
  const [sample, setSample] = useState("rm -rf build");
  const [result, setResult] = useState<ExtraTest | null>(null);
  const [testing, setTesting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reported, setReported] = useState(false);
  const [ownCategory, setOwnCategory] = useState(() => draft.category !== "" && !CATEGORIES.includes(draft.category));

  useEffect(() => {
    setResult(null);
  }, [draft]);

  useEffect(() => {
    setReported(false);
  }, [result]);

  const report = (r: ExtraTest, label: string) => {
    if (!onReport) return;
    const parts = [`${t.chatReportText}: ${sample}`, `${t.chatReportResult}: ${label}${r.code !== null ? `, ${t.hookEdExit} ${r.code}` : ""}`];
    if (r.stdout.trim()) parts.push(`${t.hookEdOut}: ${r.stdout.trim()}`);
    if (r.stderr.trim()) parts.push(`${t.hookEdErr}: ${r.stderr.trim()}`);
    onReport(parts.join("\n"));
    setReported(true);
  };

  const set = (patch: Partial<ExtraDraft>) => setDraft((d) => ({ ...d, ...patch }));
  const issue = problem(draft);
  const toolEvent = TOOL_EVENTS.includes(draft.event);
  const eventText = hookText(draft.event);

  const test = () => {
    setTesting(true);
    setError(null);
    invoke<ExtraTest>("extra_hook_test", { draft, sample })
      .then(setResult)
      .catch((e) => setError(String(e)))
      .finally(() => setTesting(false));
  };

  const save = () => {
    setError(null);
    invoke<ExtraHook[]>("extra_hook_save", { draft, overwrite: editing !== null })
      .then(onSaved)
      .catch((e) => setError(String(e) === "exists" ? t.hookEdExists : String(e)));
  };

  const verdict = (r: ExtraTest) => {
    if (r.timedOut) return { text: t.hookEdResultTimeout, cls: "field-bad" };
    if (r.code === 0) return { text: t.hookEdResultPass, cls: "field-ok" };
    if (r.code === 2) return { text: t.hookEdResultBlock, cls: "hook-blocked" };
    return { text: t.hookEdResultFail, cls: "field-bad" };
  };

  return (
    <div className="hook-editor">
      <div className="hook-editor-title">{editing ? t.hookEdTitleEdit : t.hookEdTitleNew}</div>

      <label className="hook-field">
        <span>{t.hookEdName}</span>
        <input
          className="field-input"
          value={draft.id}
          disabled={editing !== null}
          spellCheck={false}
          placeholder={t.hookEdNameExample}
          onChange={(e) => set({ id: e.target.value })}
        />
        <span className="field-hint">{t.hookEdNameHint}</span>
      </label>

      <label className="hook-field">
        <span>{t.hookEdDescription}</span>
        <input className="field-input" value={draft.description} onChange={(e) => set({ description: e.target.value })} />
        <span className="field-hint">{t.hookEdDescriptionHint}</span>
      </label>

      <div className="hook-field">
        <span>{t.hookCategory}</span>
        <select
          className="field-input"
          aria-label={t.hookCategory}
          value={ownCategory ? "__own" : draft.category}
          onChange={(e) => {
            const own = e.target.value === "__own";
            setOwnCategory(own);
            set({ category: own ? "" : e.target.value });
          }}
        >
          <option value="">
            {t.hookCategoryAuto} ({categoryName(defaultCategory(draft.action))})
          </option>
          {CATEGORIES.map((key) => (
            <option key={key} value={key}>
              {categoryName(key)}
            </option>
          ))}
          <option value="__own">{t.hookCategoryCustom}</option>
        </select>
        {ownCategory && (
          <input
            className="field-input"
            maxLength={40}
            aria-label={t.hookCategoryName}
            placeholder={t.hookCategoryName}
            value={draft.category}
            onChange={(e) => set({ category: e.target.value })}
          />
        )}
      </div>

      <label className="hook-field">
        <span>{t.hookEdEvent}</span>
        <select className="field-input" value={draft.event} onChange={(e) => set({ event: e.target.value })}>
          {events.map((name) => (
            <option key={name} value={name}>
              {hookText(name).label} ({name})
            </option>
          ))}
        </select>
        {eventText.what && <span className="field-hint">{eventText.what}</span>}
      </label>

      {toolEvent && (
        <label className="hook-field">
          <span>{t.hookEdMatcher}</span>
          <input
            className="field-input"
            list="hook-tools"
            value={draft.matcher}
            spellCheck={false}
            placeholder="Bash"
            onChange={(e) => set({ matcher: e.target.value })}
          />
          <datalist id="hook-tools">
            {TOOLS.map((tool) => (
              <option key={tool} value={tool} />
            ))}
          </datalist>
          <span className="field-hint">{t.hookEdMatcherHint}</span>
          {/\bBash\b/.test(draft.matcher) && !/PowerShell/.test(draft.matcher) && (
            <span className="hooks-warn">
              {t.hookEdMatcherWindows}{" "}
              <button type="button" className="link-button" onClick={() => set({ matcher: "Bash|PowerShell" })}>
                {t.hookEdMatcherFix}
              </button>
            </span>
          )}
        </label>
      )}

      <div className="hook-field">
        <span>{t.hookEdAction}</span>
        <div className="hook-actions">
          {ACTIONS.map((action) => (
            <label key={action} className={`hook-action${draft.action === action ? " on" : ""}`}>
              <input type="radio" name="hook-action" checked={draft.action === action} onChange={() => set({ action })} />
              <span>
                <b>{actionText(action).name}</b>
                <span className="field-hint">{actionText(action).what}</span>
              </span>
            </label>
          ))}
        </div>
      </div>

      {draft.action === "block" && (
        <>
          <label className="hook-field">
            <span>{t.hookEdContains}</span>
            <input className="field-input" value={draft.contains} spellCheck={false} placeholder="rm -rf" onChange={(e) => set({ contains: e.target.value })} />
            <span className="field-hint">{t.hookEdContainsHint}</span>
          </label>
          <label className="hook-field">
            <span>{t.hookEdBlockReason}</span>
            <input className="field-input" value={draft.text} onChange={(e) => set({ text: e.target.value })} />
          </label>
        </>
      )}

      {(draft.action === "context" || draft.action === "log") && (
        <label className="hook-field">
          <span>{draft.action === "log" ? t.hookEdLogText : t.hookEdContextText}</span>
          <input className="field-input" value={draft.text} onChange={(e) => set({ text: e.target.value })} />
        </label>
      )}

      {draft.action === "script" && (
        <div className="hook-field">
          <span>
            {t.hookEdScript}
            <button type="button" className="link-button hook-template" onClick={() => set({ script: t.hookEdScriptSample })}>
              {t.hookEdTemplate}
            </button>
          </span>
          <textarea
            className="field-input hook-script"
            value={draft.script}
            spellCheck={false}
            rows={10}
            onChange={(e) => set({ script: e.target.value })}
          />
          <span className="field-hint">{t.hookEdScriptHint}</span>
          <span className="hooks-warn">{t.hookEdScriptWarn}</span>
          <ScriptRisks script={draft.script} />
        </div>
      )}

      <div className="hook-field">
        <span>{t.hookEdSample}</span>
        <div className="hook-test-row">
          <input className="field-input" value={sample} spellCheck={false} onChange={(e) => setSample(e.target.value)} />
          <button type="button" className="hook-button" disabled={testing || issue !== null} onClick={test}>
            {testing ? t.hookEdTesting : t.hookEdTest}
          </button>
        </div>
        <span className="field-hint">{t.hookEdSampleHint}</span>
      </div>

      {result && (
        <div className="hook-result">
          <div className={verdict(result).cls}>
            {verdict(result).text}
            {result.code !== null && (
              <span className="field-hint">
                {" "}
                · {t.hookEdExit} {result.code}
              </span>
            )}
            <span className="field-hint"> · {result.ms} ms</span>
          </div>
          {result.stdout.trim() !== "" && (
            <div>
              <div className="field-hint">{t.hookEdOut}</div>
              <pre className="hook-pre">{result.stdout.trim()}</pre>
            </div>
          )}
          {result.stderr.trim() !== "" && (
            <div>
              <div className="field-hint">{t.hookEdErr}</div>
              <pre className="hook-pre">{result.stderr.trim()}</pre>
            </div>
          )}
          {onReport && (
            <div>
              <button type="button" className="link-button" disabled={reported} onClick={() => report(result, verdict(result).text)}>
                {reported ? t.chatReportSent : t.chatReport}
              </button>
            </div>
          )}
        </div>
      )}

      {issue && <p className="field-bad">{issue}</p>}
      {error && <p className="field-bad">{error}</p>}

      <div className="hook-editor-buttons">
        <button type="button" className="hook-button primary" disabled={issue !== null} onClick={save}>
          {t.hookEdSave}
        </button>
        <button type="button" className="hook-button" onClick={onCancel}>
          {t.hookEdCancel}
        </button>
      </div>
    </div>
  );
}
