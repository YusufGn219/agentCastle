import { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { language, t } from "./strings";
import { today } from "./types";
import { ProjectMenu } from "./ProjectMenu";
import type { MenuAt } from "./ProjectMenu";
import type { Project, ProjectList as ProjectListData, TabStatus } from "./types";

function ProjectItem({
  project,
  selected,
  session,
  onSelect,
  onMenu,
}: {
  project: Project;
  selected: boolean;
  session?: TabStatus;
  onSelect: () => void;
  onMenu: (x: number, y: number) => void;
}) {
  return (
    <button
      className={`project-item${selected ? " selected" : ""}`}
      title={project.summary ? `${project.name}\n${project.summary}` : project.name}
      onClick={onSelect}
      onContextMenu={(e) => {
        e.preventDefault();
        const box = e.currentTarget.getBoundingClientRect();
        if (e.clientX === 0 && e.clientY === 0) onMenu(box.left + 24, box.bottom);
        else onMenu(e.clientX, e.clientY);
      }}
    >
      <span className={`dot ${project.status}`} />
      <span className="project-name">{project.name}</span>
      {project.codeMissing && (
        <span className="project-missing" title={`${t.codeMissing}: ${project.codeDir ?? ""}`}>
          !
        </span>
      )}
      {session ? (
        <span className={`status-badge ${session}`}>{t.status[session]}</span>
      ) : (
        project.lastSession && <span className="project-date">{project.lastSession.slice(5)}</span>
      )}
    </button>
  );
}

function NewProject({ onCreated }: { onCreated: (data: ProjectListData, name: string) => void }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [withCode, setWithCode] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!open)
    return (
      <button type="button" className="secondary side-action" onClick={() => setOpen(true)}>
        {t.newProject}
      </button>
    );

  const create = () => {
    setBusy(true);
    setError(null);
    invoke<ProjectListData>("create_project", { name, withCode, today: today(), language: language() })
      .then((data) => {
        onCreated(data, name.trim());
        setName("");
        setOpen(false);
      })
      .catch((e) => {
        const code = String(e);
        setError(
          code === "name"
            ? t.newProjectBadName
            : code === "exists"
              ? t.newProjectExists
              : code === "code-exists"
                ? t.newProjectFolderExists
                : code,
        );
      })
      .finally(() => setBusy(false));
  };

  return (
    <form
      className="new-project"
      onSubmit={(e) => {
        e.preventDefault();
        create();
      }}
    >
      <input
        className="field-input"
        autoFocus
        value={name}
        placeholder={t.newProjectName}
        aria-label={t.newProjectName}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && setOpen(false)}
      />
      <label className="kind-check">
        <input type="checkbox" checked={withCode} onChange={(e) => setWithCode(e.target.checked)} />
        {t.newProjectCode}
      </label>
      {error && <p className="side-error">{error}</p>}
      <div className="new-project-actions">
        <button type="submit" className="primary" disabled={busy || name.trim() === ""}>
          {t.newProjectCreate}
        </button>
        <button type="button" className="secondary" onClick={() => setOpen(false)}>
          {t.cancel}
        </button>
      </div>
    </form>
  );
}

export function ProjectList({
  data,
  selected,
  sessions,
  onSelect,
  onOpen,
  onCreated,
}: {
  data: ProjectListData | null;
  selected: string | null;
  sessions: Record<string, TabStatus>;
  onSelect: (name: string) => void;
  onOpen: (project: string, resume?: string) => void;
  onCreated: (data: ProjectListData, name: string) => void;
}) {
  const [showWaiting, setShowWaiting] = useState(false);
  const [showClosed, setShowClosed] = useState(false);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);

  if (data === null) return <p className="side-empty">{t.loading}</p>;
  if (data.kind === "error") return <p className="side-error">{data.message}</p>;

  const active = data.projects.filter((p) => p.status === "active");
  const waiting = data.projects.filter((p) => p.status === "waiting");
  const closed = data.projects.filter((p) => p.status === "closed");
  if (data.projects.length === 0) {
    return (
      <>
        <p className="side-empty">{t.projectsEmpty}</p>
        <NewProject onCreated={onCreated} />
      </>
    );
  }

  const item = (p: Project) => (
    <ProjectItem
      key={p.name}
      project={p}
      selected={p.name === selected}
      session={sessions[p.name]}
      onSelect={() => onSelect(p.name)}
      onMenu={(x, y) => setMenu({ name: p.name, x, y })}
    />
  );

  return (
    <div className="project-list">
      {active.map(item)}
      {waiting.length > 0 && (
        <>
          <button className="group-toggle" onClick={() => setShowWaiting((v) => !v)}>
            <span>{showWaiting ? "▾" : "▸"}</span>
            <span>
              {t.waitingProjects} ({waiting.length})
            </span>
          </button>
          {showWaiting && waiting.map(item)}
        </>
      )}
      {closed.length > 0 && (
        <>
          <button className="group-toggle" onClick={() => setShowClosed((v) => !v)}>
            <span>{showClosed ? "▾" : "▸"}</span>
            <span>
              {t.statusClosed} ({closed.length})
            </span>
          </button>
          {showClosed && closed.map(item)}
        </>
      )}
      <NewProject onCreated={onCreated} />
      {menu && <ProjectMenu at={menu} onOpen={onOpen} onClose={closeMenu} />}
    </div>
  );
}
