import { categoryName, groupByCategory } from "./categories";
import { t } from "./strings";
import { Switch } from "./Switch";
import type { ExtraHook } from "./types";

interface Props {
  extras: ExtraHook[];
  locked: boolean;
  editing: boolean;
  selection: Set<string> | null;
  onSelect: (file: string) => void;
  onSwitch: (files: string[], on: boolean) => void;
  onEdit: (hook: ExtraHook) => void;
  onExport: (hook: ExtraHook) => void;
  onExportGroup: (files: string[], name: string) => void;
  onRemove: (hook: ExtraHook) => void;
}

function actionName(action: string): string {
  if (action === "block") return t.hookActBlock;
  if (action === "context") return t.hookActContext;
  if (action === "log") return t.hookActLog;
  if (action === "script") return t.hookActScript;
  return action;
}

function definitionProblem(error: string): string {
  const [kind, detail] = error.split(": ");
  if (error === "no event") return t.defNoEvent;
  if (kind === "event not allowed") return `${t.defBadEvent}: ${detail}`;
  if (error === "invalid id") return t.hookEdBadId;
  if (kind === "unknown action") return `${t.defBadAction}: ${detail}`;
  if (error === "missing contains") return t.defNoContains;
  if (error === "missing text") return t.hookEdBadText;
  if (error === "missing script") return t.hookEdBadScript;
  if (error === "missing file") return t.defNoFile;
  return error;
}

export function ExtraList({ extras, locked, editing, selection, onSelect, onSwitch, onEdit, onExport, onExportGroup, onRemove }: Props) {
  return (
    <>
      {groupByCategory(extras).map(([key, hooks]) => {
        const good = hooks.filter((x) => !x.error);
        const onCount = good.filter((x) => x.enabled).length;
        const files = good.map((x) => x.file);
        const group = (act: () => void) => (e: { preventDefault: () => void }) => {
          e.preventDefault();
          act();
        };
        return (
          <details key={key} className="extra-group" open>
            <summary>
              <span className="hooks-group-name">{categoryName(key)}</span>
              <span className="hooks-group-count">
                {onCount} / {hooks.length}
              </span>
              {!selection && good.length > 0 && (
                <span className="hooks-group-actions">
                  <button type="button" className="link-button" disabled={locked || onCount === good.length} onClick={group(() => onSwitch(files, true))}>
                    {t.hooksAllOn}
                  </button>
                  <button type="button" className="link-button" disabled={locked || onCount === 0} onClick={group(() => onSwitch(files, false))}>
                    {t.hooksAllOff}
                  </button>
                  <button type="button" className="link-button" onClick={group(() => onExportGroup(files, categoryName(key)))}>
                    {t.hookExport}
                  </button>
                </span>
              )}
            </summary>
            {hooks.map((extra) => (
              <div key={extra.file} className="hook-row">
                {selection ? (
                  <input
                    type="checkbox"
                    className="hook-pick"
                    aria-label={extra.id}
                    disabled={extra.error !== null}
                    checked={selection.has(extra.file)}
                    onChange={() => onSelect(extra.file)}
                  />
                ) : (
                  <Switch
                    on={extra.enabled}
                    disabled={locked || extra.error !== null}
                    label={extra.id}
                    onChange={(value) => onSwitch([extra.file], value)}
                  />
                )}
                <div className="hook-body">
                  <div className="hook-title">
                    {extra.id} {extra.event && <code className="hook-code">{extra.event}</code>}
                    <span className="hook-default">{extra.file}</span>
                  </div>
                  {extra.description && <div className="hook-what">{extra.description}</div>}
                  {extra.action && (
                    <div className="hook-off">
                      {t.hooksExtraAction}: {actionName(extra.action)}
                    </div>
                  )}
                  {extra.error && (
                    <div className="field-bad">
                      {t.hooksExtraBroken}: {definitionProblem(extra.error)}
                    </div>
                  )}
                  {!editing && !selection && (
                    <div className="hook-row-actions">
                      <button type="button" className="link-button" onClick={() => onEdit(extra)}>
                        {t.hookEdEdit}
                      </button>
                      {!extra.error && (
                        <button type="button" className="link-button" onClick={() => onExport(extra)}>
                          {t.hookExport}
                        </button>
                      )}
                      <button type="button" className="link-button" onClick={() => onRemove(extra)}>
                        {t.hookEdDelete}
                      </button>
                    </div>
                  )}
                </div>
              </div>
            ))}
          </details>
        );
      })}
    </>
  );
}
