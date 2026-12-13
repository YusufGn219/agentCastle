import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { message } from "@tauri-apps/plugin-dialog";
import { language, t } from "./strings";

export interface MenuAt {
  name: string;
  x: number;
  y: number;
}

interface Info {
  resume: string | null;
  code: boolean;
}

const WIDTH = 210;
const HEIGHT = 140;

export function ProjectMenu({
  at,
  onOpen,
  onClose,
}: {
  at: MenuAt;
  onOpen: (project: string, resume?: string) => void;
  onClose: () => void;
}) {
  const [info, setInfo] = useState<Info | null>(null);

  useEffect(() => {
    let alive = true;
    invoke<Info>("project_menu", { name: at.name, language: language() })
      .then((next) => alive && setInfo(next))
      .catch(() => alive && setInfo({ resume: null, code: false }));
    return () => {
      alive = false;
    };
  }, [at]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [onClose]);

  if (!info) return null;

  const open = (target: "code" | "card") =>
    invoke("project_open", { name: at.name, target, language: language() }).catch((e) =>
      message(String(e), { kind: "error" }),
    );

  const item = (label: string, run: () => void) => (
    <button
      role="menuitem"
      className="context-item"
      onClick={() => {
        onClose();
        run();
      }}
    >
      {label}
    </button>
  );

  return (
    <div
      className="context-backdrop"
      onMouseDown={onClose}
      onContextMenu={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div
        role="menu"
        className="context-menu"
        style={{ left: Math.min(at.x, window.innerWidth - WIDTH), top: Math.min(at.y, window.innerHeight - HEIGHT) }}
        onMouseDown={(e) => e.stopPropagation()}
      >
        {item(t.menuOpen, () => onOpen(at.name))}
        {info.resume && item(t.menuResume, () => onOpen(at.name, info.resume ?? undefined))}
        {info.code && item(t.menuCode, () => open("code"))}
        {item(t.menuCard, () => open("card"))}
      </div>
    </div>
  );
}
