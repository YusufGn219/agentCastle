import { useState } from "react";
import { t } from "./strings";
import type { Project, ProjectList as ProjectListData, TabStatus } from "./types";

function ProjectItem({
  project,
  selected,
  session,
  onSelect,
}: {
  project: Project;
  selected: boolean;
  session?: TabStatus;
  onSelect: () => void;
}) {
  return (
    <button
      className={`project-item${selected ? " selected" : ""}`}
      title={project.summary ? `${project.name}\n${project.summary}` : project.name}
      onClick={onSelect}
    >
      <span className={`dot ${project.status}`} />
      <span className="project-name">{project.name}</span>
      {session ? (
        <span className={`status-badge ${session}`}>{t.status[session]}</span>
      ) : (
        project.lastSession && <span className="project-date">{project.lastSession.slice(5)}</span>
      )}
    </button>
  );
}

export function ProjectList({
  data,
  selected,
  sessions,
  onSelect,
  onOpenSettings,
}: {
  data: ProjectListData | null;
  selected: string | null;
  sessions: Record<string, TabStatus>;
  onSelect: (name: string) => void;
  onOpenSettings: () => void;
}) {
  const [showWaiting, setShowWaiting] = useState(false);

  if (data === null) return <p className="side-empty">{t.loading}</p>;
  if (data.kind === "needsVault")
    return (
      <>
        <p className="side-empty">{t.needsVault}</p>
        <button className="secondary side-action" onClick={onOpenSettings}>
          {t.settings}
        </button>
      </>
    );
  if (data.kind === "error") return <p className="side-error">{data.message}</p>;

  const active = data.projects.filter((p) => p.status === "active");
  const waiting = data.projects.filter((p) => p.status === "waiting");
  if (active.length === 0 && waiting.length === 0) {
    return <p className="side-empty">{t.projectsEmpty}</p>;
  }

  const item = (p: Project) => (
    <ProjectItem
      key={p.name}
      project={p}
      selected={p.name === selected}
      session={sessions[p.name]}
      onSelect={() => onSelect(p.name)}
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
    </div>
  );
}
