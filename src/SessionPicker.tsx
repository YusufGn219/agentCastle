import { useEffect } from "react";
import { t } from "./strings";
import type { ProjectList } from "./types";

export function SessionPicker({
  data,
  onPick,
  onCancel,
}: {
  data: ProjectList | null;
  onPick: (project: string | null) => void;
  onCancel: () => void;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  const projects = data?.kind === "ok" ? data.projects.filter((p) => p.status !== "closed") : [];

  return (
    <div className="overlay" onMouseDown={onCancel}>
      <div className="picker" onMouseDown={(e) => e.stopPropagation()}>
        <h2 className="picker-title">{t.pickProject}</h2>
        <div className="picker-list">
          {projects.map((p) => (
            <button key={p.name} className="project-item" title={p.summary} onClick={() => onPick(p.name)}>
              <span className={`dot ${p.status}`} />
              <span className="project-name">{p.name}</span>
              {p.lastSession && <span className="project-date">{p.lastSession.slice(5)}</span>}
            </button>
          ))}
          <button className="project-item picker-none" onClick={() => onPick(null)}>
            <span className="dot" />
            <span className="project-name">{t.noProject}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
