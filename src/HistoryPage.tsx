import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./strings";
import { chatName } from "./types";
import type { HistoryRow } from "./types";

const LIMIT = 2000;
const FILTERS_KEY = "historyFilters";
const DAY_MS = 86_400_000;

type Range = "today" | "week" | "month" | "all";
type Type = "command" | "edit" | "approval" | "hook" | "message";

const TYPES: Record<Type, HistoryRow["kind"][]> = {
  command: ["command"],
  edit: ["edit"],
  approval: ["asked", "allowed", "denied"],
  hook: ["blocked", "hookfailed"],
  message: ["message", "reply"],
};

interface Filters {
  project: string;
  range: Range;
  types: Type[];
}

const defaults: Filters = { project: "*", range: "week", types: [] };

function savedFilters(): Filters {
  try {
    return { ...defaults, ...JSON.parse(localStorage.getItem(FILTERS_KEY) ?? "{}") };
  } catch {
    return defaults;
  }
}

function since(range: Range) {
  const midnight = new Date().setHours(0, 0, 0, 0);
  if (range === "today") return midnight;
  if (range === "week") return midnight - 6 * DAY_MS;
  if (range === "month") return midnight - 29 * DAY_MS;
  return 0;
}

const day = (at: number) => new Date(at).toLocaleDateString("sv-SE");
const time = (at: number) => new Date(at).toLocaleTimeString("sv-SE", { hour: "2-digit", minute: "2-digit" });
const when = (at: number) => (day(at) === day(Date.now()) ? time(at) : `${day(at).slice(5)} ${time(at)}`);

function summarize(rows: HistoryRow[]) {
  const count = (kind: HistoryRow["kind"]) => rows.filter((r) => r.kind === kind).length;
  const parts = [
    [count("command"), t.historyCommands],
    [count("edit"), t.historyFiles],
    [count("denied"), t.historyDenials],
    [count("blocked"), t.historyBlocks],
  ];
  return parts
    .filter(([n]) => n)
    .map(([n, word]) => `${n} ${word}`)
    .join(" · ");
}

export function HistoryPage({ onOpen }: { onOpen: (row: HistoryRow) => void }) {
  const [rows, setRows] = useState<HistoryRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filters, setFilters] = useState(savedFilters);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [wide, setWide] = useState<Set<string>>(new Set());

  const load = useCallback(() => {
    invoke<HistoryRow[]>("history_list", { limit: LIMIT })
      .then(setRows)
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    load();
    const listening = [listen("hook-event", load), listen("history-changed", load)];
    return () => {
      listening.forEach((l) => l.then((u) => u()));
    };
  }, [load]);

  const change = (next: Partial<Filters>) => {
    const value = { ...filters, ...next };
    setFilters(value);
    localStorage.setItem(FILTERS_KEY, JSON.stringify(value));
  };

  const toggle = (session: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(session)) next.add(session);
      return next;
    });

  const what: Record<HistoryRow["kind"], string> = {
    message: t.historyMessage,
    reply: t.historyReply,
    command: t.historyCommand,
    edit: t.historyEdit,
    asked: t.historyAsked,
    allowed: t.historyAllowed,
    denied: t.historyDenied,
    blocked: t.historyBlocked,
    hookfailed: t.historyHookFailed,
  };

  const chats = new Map<string, HistoryRow[]>();
  for (const row of rows ?? []) {
    const list = chats.get(row.session);
    if (list) list.unshift(row);
    else chats.set(row.session, [row]);
  }
  const names = [...new Set((rows ?? []).map((r) => r.project ?? ""))].sort();
  const project = filters.project === "*" || names.includes(filters.project) ? filters.project : "*";
  const start = since(filters.range);
  const inProject = (row: HistoryRow) => project === "*" || (row.project ?? "") === project;
  const shown = [...chats.values()].filter((group) => {
    const latest = group[group.length - 1];
    return inProject(latest) && latest.at >= start;
  });
  const types = filters.types.filter((type) => type in TYPES);
  const kinds = new Set(types.flatMap((type) => TYPES[type]));
  const lines = types.length ? (rows ?? []).filter((r) => kinds.has(r.kind) && inProject(r) && r.at >= start) : [];
  const typeNames: Record<Type, string> = {
    command: t.historyCommand,
    edit: t.historyEdit,
    approval: t.historyApproval,
    hook: t.historyHook,
    message: t.historyTalk,
  };
  const flip = (type: Type) =>
    change({ types: types.includes(type) ? types.filter((x) => x !== type) : [...types, type] });
  const widen = (key: string) =>
    setWide((current) => {
      const next = new Set(current);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  const detail = (row: HistoryRow) => {
    const key = `${row.session}|${row.at}|${row.kind}`;
    const whole = wide.has(key);
    return (
      <>
        <span className="history-time">{when(row.at)}</span>
        <span className="history-kind">{what[row.kind]}</span>
        <button className={`history-text${whole ? " whole" : ""}`} aria-expanded={whole} onClick={() => widen(key)}>
          {row.text}
        </button>
      </>
    );
  };
  const nothing = types.length ? lines.length === 0 : shown.length === 0;

  return (
    <div className="page-scroll">
      <div className="page">
        <h1 className="page-title">{t.history}</h1>
        <p className="field-hint">{t.historyHint}</p>
        {error && <p className="field-bad">{error}</p>}
        <div className="history-filters">
          <select className="field-input" value={project} onChange={(e) => change({ project: e.target.value })}>
            <option value="*">{t.historyAll}</option>
            {names.map((name) => (
              <option key={name} value={name}>
                {name || t.noProject}
              </option>
            ))}
          </select>
          <select className="field-input" value={filters.range} onChange={(e) => change({ range: e.target.value as Range })}>
            <option value="today">{t.historyToday}</option>
            <option value="week">{t.historyWeek}</option>
            <option value="month">{t.historyMonth}</option>
            <option value="all">{t.historyAnyTime}</option>
          </select>
          {(Object.keys(TYPES) as Type[]).map((type) => (
            <button
              key={type}
              className={`history-type${types.includes(type) ? " on" : ""}`}
              aria-pressed={types.includes(type)}
              onClick={() => flip(type)}
            >
              {typeNames[type]}
            </button>
          ))}
        </div>
        {rows?.length === 0 && <p className="page-empty">{t.historyEmpty}</p>}
        {!!rows?.length && nothing && <p className="page-empty">{t.historyNoMatch}</p>}
        {lines.map((row, i) => (
          <div key={lines.length - i} className={`history-line ${row.kind}`}>
            <button className="history-chat" disabled={!row.resumable} onClick={() => onOpen(row)}>
              {chatName(row.project, row.chat, t.noProject)}
            </button>
            {detail(row)}
          </div>
        ))}
        {!types.length && shown.map((group) => {
          const latest = group[group.length - 1];
          const expanded = open.has(latest.session);
          const topic = [...group].reverse().find((r) => r.kind === "message")?.text ?? "";
          return (
            <section key={latest.session} className="history-group">
              <div className="history-head">
                <button className="history-toggle" aria-expanded={expanded} onClick={() => toggle(latest.session)}>
                  {expanded ? "▾" : "▸"}
                </button>
                <button className="history-chat" disabled={!latest.resumable} onClick={() => onOpen(latest)}>
                  {chatName(latest.project, latest.chat, t.noProject)}
                </button>
                <button className="history-topic" title={topic} onClick={() => toggle(latest.session)}>
                  {topic}
                </button>
                <span className="history-time">{summarize(group)}</span>
                <span className="history-time">{when(latest.at)}</span>
              </div>
              {expanded &&
                group.map((row, i) => (
                  <div key={i} className={`history-row ${row.kind}`}>
                    {detail(row)}
                  </div>
                ))}
            </section>
          );
        })}
      </div>
    </div>
  );
}
