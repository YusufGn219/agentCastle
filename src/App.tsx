import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { language, onLanguage, setLanguage, t } from "./strings";
import { ProjectList } from "./ProjectList";
import { SettingsPage } from "./SettingsPage";
import { SessionPicker } from "./SessionPicker";
import { Terminal } from "./Terminal";
import type { Zoom } from "./Terminal";
import { EventsPage } from "./EventsPage";
import { KitsPage } from "./KitsPage";
import { HistoryPage } from "./HistoryPage";
import { WaitingList, isWaiting } from "./WaitingList";
import { screens } from "./screens";
import { FONT_SIZE_DEFAULT, clampFontSize, chatName, defaultTerminal, statusOrder, today } from "./types";
import markUrl from "./assets/agentcastle-mark.svg?no-inline";
import type {
  HookEvent,
  PermissionAsk,
  ProjectList as ProjectListData,
  SettingsView,
  TabState,
  TabStatus,
  TerminalSettings,
} from "./types";

const ZOOM_SAVE_DELAY_MS = 500;

const BRAND_SPLIT = 5;

type View = "workspace" | "settings" | "events" | "kits" | "history";

interface Tab {
  id: string;
  project: string | null;
  resume?: string;
  session?: string;
  chat?: number;
  exited: boolean;
  status: TabStatus;
  since: number;
}

function SidebarLink({
  label,
  soon,
  active,
  onClick,
}: {
  label: string;
  soon?: boolean;
  active?: boolean;
  onClick?: () => void;
}) {
  return (
    <button className={`side-link${active ? " active" : ""}`} disabled={soon} onClick={onClick}>
      <span>{label}</span>
      {soon && <span className="badge">{t.soon}</span>}
    </button>
  );
}

let tabCounter = 0;
const NOTICE_DELAY_MS = 20000;
type Notice = "yourTurn" | "error";

export default function App() {
  const [projects, setProjects] = useState<ProjectListData | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [view, setView] = useState<View>("workspace");
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [activeTab, setActiveTab] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [events, setEvents] = useState<HookEvent[]>([]);
  const [asks, setAsks] = useState<PermissionAsk[]>([]);
  const notices = useRef(new Map<string, number>());

  const cancelNotice = (id: string) => {
    const timer = notices.current.get(id);
    if (timer === undefined) return;
    clearTimeout(timer);
    notices.current.delete(id);
  };

  const notice = (id: string, project: string | null, kind: Notice) => {
    cancelNotice(id);
    const send = (force: boolean) => invoke<boolean>("notify_turn", { tab: id, project, kind, force });
    send(false)
      .then(async (shown) => {
        if (shown) return;
        notices.current.set(id, -1);
        const delay = await invoke<SettingsView>("get_settings")
          .then((v) => v.settings.notifications.delaySeconds * 1000)
          .catch(() => NOTICE_DELAY_MS);
        if (notices.current.get(id) !== -1) return;
        notices.current.set(
          id,
          window.setTimeout(() => {
            notices.current.delete(id);
            send(true).catch(() => {});
          }, delay),
        );
      })
      .catch(() => {});
  };

  const [, setLanguageTick] = useState(0);
  const [terminalPrefs, setTerminalPrefs] = useState<TerminalSettings>(defaultTerminal);
  const terminalPrefsRef = useRef(terminalPrefs);
  terminalPrefsRef.current = terminalPrefs;
  const zoomSaveTimer = useRef<number | undefined>(undefined);

  const applyTerminal = (next: TerminalSettings | undefined) => {
    const value = { ...defaultTerminal, ...next };
    setTerminalPrefs({ ...value, fontSize: clampFontSize(value.fontSize) });
  };

  const zoom = useCallback((z: Zoom) => {
    const current = terminalPrefsRef.current.fontSize;
    const next = z === 0 ? FONT_SIZE_DEFAULT : clampFontSize(current + z);
    if (next === current) return;
    const prefs = { ...terminalPrefsRef.current, fontSize: next };
    terminalPrefsRef.current = prefs;
    setTerminalPrefs(prefs);
    window.clearTimeout(zoomSaveTimer.current);
    zoomSaveTimer.current = window.setTimeout(() => {
      invoke<SettingsView>("get_settings")
        .then((v) =>
          invoke("save_settings", {
            settings: {
              ...v.settings,
              terminal: { ...defaultTerminal, ...v.settings.terminal, fontSize: terminalPrefsRef.current.fontSize },
            },
          }),
        )
        .catch(() => {});
    }, ZOOM_SAVE_DELAY_MS);
  }, []);

  useEffect(() => {
    const sendTexts = () =>
      invoke("notify_texts", {
        texts: {
          askTitle: t.askTitle,
          approve: t.approve,
          deny: t.deny,
          focusTab: t.focusTab,
          noProject: t.noProject,
          yourTurn: t.status.yourTurn,
          yourTurnBody: t.yourTurnBody,
          error: t.status.error,
          errorBody: t.errorBody,
        },
      }).catch(() => {});
    sendTexts();
    const stop = onLanguage(() => {
      setLanguageTick((n) => n + 1);
      sendTexts();
    });
    invoke<SettingsView>("get_settings")
      .then((v) => {
        setLanguage(v.settings.language);
        applyTerminal(v.settings.terminal);
      })
      .catch(() => {});
    return stop;
  }, []);

  useEffect(() => {
    const unlisten = listen<HookEvent>("hook-event", (e) => {
      setEvents((xs) => [e.payload, ...xs].slice(0, 300));
      const { tab, session, chat } = e.payload;
      if (!session) return;
      setTabs((ts) =>
        ts.map((x) =>
          x.id === tab && (x.session !== session || (chat !== null && x.chat !== chat))
            ? { ...x, session, chat: chat ?? x.chat }
            : x,
        ),
      );
    });
    const unlistenState = listen<TabState>("tab-state", (e) => {
      const { tab, status, since } = e.payload;
      const known = tabsRef.current.find((x) => x.id === tab && !x.exited);
      setTabs((ts) => ts.map((x) => (x.id === tab && !x.exited ? { ...x, status, since } : x)));
      if (!known) return;
      const shown = known.project && chatName(known.project, known.chat, t.noProject);
      if (status === "yourTurn") notice(tab, shown, "yourTurn");
      else if (status === "error") notice(tab, shown, "error");
      else cancelNotice(tab);
    });
    const unlistenAsk = listen<PermissionAsk>("permission-ask", (e) => {
      const ask = e.payload;
      setAsks((xs) => [...xs, ask]);
      let tries = 0;
      const look = () => {
        tries += 1;
        const last = tries >= 10;
        invoke<string | null>("permission_screen", { id: ask.id, lines: screens.get(ask.tab)?.() ?? [], last })
          .then((found) => {
            if (found === null && !last) setTimeout(look, 150);
          })
          .catch(() => {});
      };
      setTimeout(look, 150);
    });
    const unlistenReason = listen<PermissionAsk>("permission-reason", (e) =>
      setAsks((xs) => xs.map((x) => (x.id === e.payload.id ? { ...x, reason: e.payload.reason } : x))),
    );
    const unlistenFocus = listen<string>("focus-tab", (e) => {
      const tab = tabsRef.current.find((x) => x.id === e.payload);
      if (!tab) return;
      setActiveTab(tab.id);
      setView("workspace");
      if (tab.project) setSelected(tab.project);
    });
    const unlistenClosed = listen<number>("permission-closed", (e) =>
      setAsks((xs) => xs.filter((x) => x.id !== e.payload)),
    );
    return () => {
      unlisten.then((u) => u());
      unlistenState.then((u) => u());
      unlistenAsk.then((u) => u());
      unlistenReason.then((u) => u());
      unlistenFocus.then((u) => u());
      unlistenClosed.then((u) => u());
    };
  }, []);

  const loadProjects = useCallback(() => {
    invoke<ProjectListData>("list_projects", { today: today(), language: language() })
      .then(setProjects)
      .catch((e) => setProjects({ kind: "error", message: String(e) }));
  }, []);

  useEffect(loadProjects, [loadProjects]);

  useEffect(() => {
    const unlisten = listen<HookEvent>("hook-event", (e) => {
      const { name, project } = e.payload;
      if (name === "UserPromptSubmit" && project) {
        invoke<ProjectListData>("touch_project", { name: project, today: today(), language: language() })
          .then(setProjects)
          .catch(loadProjects);
      }
      if (name === "PostToolUse" || name === "Stop") loadProjects();
    });
    window.addEventListener("focus", loadProjects);
    return () => {
      unlisten.then((u) => u());
      window.removeEventListener("focus", loadProjects);
    };
  }, [loadProjects]);

  const opening = useRef(new Set<string>());

  const openSession = (project: string | null, resume?: string) => {
    setPicking(false);
    setView("workspace");
    if (project) setSelected(project);
    const same = resume ? tabsRef.current.find((x) => x.session === resume && !x.exited) : undefined;
    if (same) {
      setActiveTab(same.id);
      return;
    }
    if (resume) {
      if (opening.current.has(resume)) return;
      opening.current.add(resume);
    }
    tabCounter += 1;
    const id = `t${Date.now().toString(36)}${tabCounter}`;
    invoke<{ own: number | null; used: number[] }>("chat_numbers", { project, session: resume ?? null })
      .catch(() => ({ own: null, used: [] as number[] }))
      .then(({ own, used }) => {
        setTabs((ts) => {
          const taken = new Set([...used, ...ts.filter((x) => x.project === project).map((x) => x.chat)]);
          let chat = own ?? 1;
          if (own === null) while (taken.has(chat)) chat += 1;
          return [...ts, { id, project, resume, session: resume, chat, exited: false, status: "idle", since: Date.now() }];
        });
        setActiveTab(id);
        if (resume) opening.current.delete(resume);
      });
  };

  const closeTab = (id: string) => {
    cancelNotice(id);
    invoke("notify_clear", { tab: id }).catch(() => {});
    setTabs((ts) => {
      const index = ts.findIndex((x) => x.id === id);
      const rest = ts.filter((x) => x.id !== id);
      if (id === activeTab) {
        const next = rest[Math.min(index, rest.length - 1)];
        setActiveTab(next ? next.id : null);
      }
      return rest;
    });
  };

  const markExited = (id: string, code: number | null) => {
    const tab = tabsRef.current.find((x) => x.id === id);
    setTabs((ts) =>
      ts.map((x) =>
        x.id === id ? { ...x, exited: true, status: code === 0 ? "idle" : "error", since: Date.now() } : x,
      ),
    );
    if (tab && code !== 0) notice(id, tab.project && chatName(tab.project, tab.chat, t.noProject), "error");
    else cancelNotice(id);
  };

  useEffect(() => {
    if (!activeTab || view !== "workspace") return;
    cancelNotice(activeTab);
    invoke("notify_clear", { tab: activeTab }).catch(() => {});
  }, [activeTab, view]);

  const waiting = tabs
    .filter((x) => !x.exited && isWaiting(x.status))
    .map((x) => ({ id: x.id, name: chatName(x.project, x.chat, t.noProject), status: x.status, since: x.since }));

  const sessions: Record<string, TabStatus> = {};
  for (const tab of tabs) {
    if (!tab.project) continue;
    const prev = sessions[tab.project];
    if (!prev || statusOrder.indexOf(tab.status) < statusOrder.indexOf(prev)) sessions[tab.project] = tab.status;
  }

  const focusTab = (tab: Tab) => {
    setActiveTab(tab.id);
    setView("workspace");
    if (tab.project) setSelected(tab.project);
  };

  const selectProject = (name: string) => {
    setSelected(name);
    const tab = tabs.find((x) => x.project === name);
    if (tab) focusTab(tab);
  };

  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;
  const [confirmClose, setConfirmClose] = useState(false);
  const openCount = tabs.filter((x) => !x.exited).length;
  const openCountRef = useRef(openCount);
  openCountRef.current = openCount;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || !/^[1-9]$/.test(e.key)) return;
      const tab = tabsRef.current[Number(e.key) - 1];
      e.preventDefault();
      if (tab) {
        setActiveTab(tab.id);
        setView("workspace");
        if (tab.project) setSelected(tab.project);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      if (openCountRef.current > 0) {
        event.preventDefault();
        setConfirmClose(true);
      }
    });
    return () => {
      unlisten.then((u) => u());
    };
  }, []);

  const decide = (ask: PermissionAsk, allow: boolean) => {
    setAsks((xs) => xs.filter((x) => x.id !== ask.id));
    invoke("permission_decide", { id: ask.id, allow }).catch(() => {});
    invoke("notify_clear", { tab: ask.tab }).catch(() => {});
    requestAnimationFrame(() =>
      document.querySelector<HTMLTextAreaElement>(".terminal-wrap:not(.hidden) .xterm-helper-textarea")?.focus(),
    );
  };

  const showWorkspace = view === "workspace";

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand" role="img" aria-label={t.appName}>
          <img className="brand-mark" src={markUrl} alt="" />
          <span aria-hidden="true">
            {t.appName.slice(0, BRAND_SPLIT)}
            <span className="brand-accent">{t.appName.slice(BRAND_SPLIT)}</span>
          </span>
        </div>
        <section className="side-section side-projects">
          <h2 className="side-title">{t.projects}</h2>
          <ProjectList
            data={projects}
            selected={selected}
            sessions={sessions}
            onSelect={selectProject}
            onOpen={openSession}
            onCreated={(data, name) => {
              setProjects(data);
              selectProject(name);
            }}
          />
        </section>
        <section className="side-section">
          <h2 className="side-title">
            {t.waiting}
            {waiting.length > 0 && ` (${waiting.length})`}
          </h2>
          <WaitingList
            items={waiting}
            onOpen={(id) => {
              const tab = tabs.find((x) => x.id === id);
              if (tab) focusTab(tab);
            }}
          />
        </section>
        <nav className="side-bottom">
          <SidebarLink label={t.memory} soon />
          <SidebarLink label={t.alerts} soon />
          <SidebarLink
            label={t.kits}
            active={view === "kits"}
            onClick={() => setView(view === "kits" ? "workspace" : "kits")}
          />
          <SidebarLink
            label={t.hookEvents}
            active={view === "events"}
            onClick={() => setView(view === "events" ? "workspace" : "events")}
          />
          <SidebarLink
            label={t.history}
            active={view === "history"}
            onClick={() => setView(view === "history" ? "workspace" : "history")}
          />
          <SidebarLink
            label={t.settings}
            active={view === "settings"}
            onClick={() => setView(view === "settings" ? "workspace" : "settings")}
          />
        </nav>
      </aside>
      <main className="workspace">
        <div className="tabbar">
          {tabs.map((tab) => (
            <div
              key={tab.id}
              className={`tab${tab.id === activeTab && showWorkspace ? " active" : ""}${tab.exited ? " exited" : ""}`}
              onMouseDown={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  closeTab(tab.id);
                }
              }}
              onClick={() => focusTab(tab)}
              role="tab"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.target !== e.currentTarget) return;
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  focusTab(tab);
                }
              }}
            >
              <span className={`status-dot ${tab.status}`} title={t.status[tab.status]} />
              <span>{chatName(tab.project, tab.chat, t.noProject)}</span>
              <button
                className="tab-close"
                title={t.closeSession}
                onClick={(e) => {
                  e.stopPropagation();
                  closeTab(tab.id);
                }}
              >
                ×
              </button>
            </div>
          ))}
          <button className="tab-new" title={t.newSession} onClick={() => setPicking(true)}>
            +
          </button>
        </div>
        {view === "settings" && (
          <SettingsPage
            onSaved={(saved) => {
              loadProjects();
              applyTerminal(saved.settings.terminal);
            }}
          />
        )}
        {view === "kits" && <KitsPage />}
        {view === "events" && (
          <EventsPage events={events} />
        )}
        {view === "history" && (
          <HistoryPage
            onOpen={(row) => {
              const tab = tabs.find((x) => x.session === row.session && !x.exited);
              if (tab) focusTab(tab);
              else if (row.resumable) openSession(row.project, row.session);
            }}
          />
        )}
        {tabs.map((tab) => {
          const visible = showWorkspace && tab.id === activeTab;
          return (
            <div key={tab.id} className={`terminal-wrap${visible ? "" : " hidden"}`}>
              {asks
                .filter((a) => a.tab === tab.id)
                .slice(0, 1)
                .map((ask) => (
                  <div key={ask.id} className="ask-bar">
                    <span className="status-dot permission" />
                    <span className="ask-text">
                      <span
                        className="ask-line"
                        title={`${t.askTitle}: ${ask.tool ?? "?"}${ask.summary ? ` ${ask.summary}` : ""}`}
                      >
                        <strong>{t.askTitle}:</strong> {ask.tool ?? "?"}
                        {ask.summary && <code>{ask.summary}</code>}
                      </span>
                      {ask.reason && <span className="ask-reason">{ask.reason}</span>}
                    </span>
                    <button className="secondary" onClick={() => decide(ask, false)}>
                      {t.deny}
                    </button>
                    <button className="primary" onClick={() => decide(ask, true)}>
                      {t.approve}
                    </button>
                  </div>
                ))}
              <Terminal
                tabId={tab.id}
                project={tab.project}
                resume={tab.resume}
                chat={tab.chat}
                active={visible}
                exitText={t.sessionEnded}
                fontSize={terminalPrefs.fontSize}
                composer={terminalPrefs.composer}
                status={tab.status}
                exited={tab.exited}
                onExit={(code) => markExited(tab.id, code)}
                onInput={() => cancelNotice(tab.id)}
                onZoom={zoom}
                onOpenSettings={() => setView("settings")}
              />
            </div>
          );
        })}
        {showWorkspace && tabs.length === 0 && (
          <div className="empty">
            <img className="empty-mark" src={markUrl} alt="" />
            <h1>{t.noSessionTitle}</h1>
            <p>{t.noSessionBody}</p>
            <button className="primary" onClick={() => setPicking(true)}>
              {t.newSession}
            </button>
          </div>
        )}
      </main>
      {picking && <SessionPicker data={projects} onPick={openSession} onCancel={() => setPicking(false)} />}
      {confirmClose && (
        <div className="overlay" onMouseDown={() => setConfirmClose(false)}>
          <div className="picker confirm" onMouseDown={(e) => e.stopPropagation()}>
            <h2 className="picker-title">{t.closeConfirmTitle(openCount)}</h2>
            <p className="confirm-body">{t.closeConfirmBody}</p>
            <div className="confirm-actions">
              <button className="secondary" autoFocus onClick={() => setConfirmClose(false)}>
                {t.cancel}
              </button>
              <button className="danger" onClick={() => getCurrentWindow().destroy()}>
                {t.closeAll}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
