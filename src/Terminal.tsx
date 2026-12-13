import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent as ReactKeyboardEvent, RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Terminal as XTerm } from "@xterm/xterm";
import type { ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { screens } from "./screens";
import { language, t } from "./strings";
import type { TabStatus } from "./types";

interface OutputEvent {
  id: number;
  data: string;
}

interface ExitEvent {
  id: number;
  code: number | null;
}

export type Zoom = 1 | -1 | 0;

const FONT_FAMILY = '"Cascadia Mono", Consolas, monospace';

const THEME: ITheme = {
  background: "#1A1A1F",
  foreground: "#E8E8EF",
  cursor: "#A78BFA",
  cursorAccent: "#1A1A1F",
  selectionBackground: "#3b2a66",
  selectionInactiveBackground: "#2f2547",
  scrollbarSliderBackground: "rgba(154, 154, 168, 0.22)",
  scrollbarSliderHoverBackground: "rgba(154, 154, 168, 0.4)",
  scrollbarSliderActiveBackground: "rgba(167, 139, 250, 0.55)",
  black: "#2A2A33",
  red: "#FF6B6B",
  green: "#4ADE80",
  yellow: "#F5B83D",
  blue: "#60A5FA",
  magenta: "#C084FC",
  cyan: "#22D3EE",
  white: "#C8C8D2",
  brightBlack: "#71717F",
  brightRed: "#FF9494",
  brightGreen: "#86EFAC",
  brightYellow: "#FCD34D",
  brightBlue: "#93C5FD",
  brightMagenta: "#D8B4FE",
  brightCyan: "#67E8F9",
  brightWhite: "#FFFFFF",
};

export function zoomKey(e: { ctrlKey: boolean; altKey: boolean; metaKey: boolean; key: string }): Zoom | null {
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  if (e.key === "=" || e.key === "+") return 1;
  if (e.key === "-" || e.key === "_") return -1;
  if (e.key === "0") return 0;
  return null;
}

const windowsBuild: Promise<number | null> = invoke<number | null>("windows_build").catch(() => null);

const PASTE_START = "\x1b[200~";
const PASTE_END = "\x1b[201~";
const SUBMIT_DELAY_MS = 30;

interface Props {
  tabId: string;
  project: string | null;
  resume?: string;
  chat?: number;
  active: boolean;
  exitText: string;
  fontSize: number;
  composer: boolean;
  status: TabStatus;
  exited: boolean;
  onExit: (code: number | null) => void;
  onInput: () => void;
  onZoom: (zoom: Zoom) => void;
  onOpenSettings: () => void;
}

const CLAUDE_NOT_FOUND = "claude-not-found";

type StartFailure = { notFound: true } | { notFound: false; detail: string };

export function Terminal({
  tabId,
  project,
  resume,
  chat,
  active,
  exitText,
  fontSize,
  composer,
  status,
  exited,
  onExit,
  onInput,
  onZoom,
  onOpenSettings,
}: Props) {
  const host = useRef<HTMLDivElement>(null);
  const [failure, setFailure] = useState<StartFailure | null>(null);
  const termRef = useRef<XTerm | null>(null);
  const fitRef = useRef<(() => void) | null>(null);
  const idRef = useRef<number | null>(null);
  const earlyRef = useRef<string[]>([]);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const onExitRef = useRef(onExit);
  onExitRef.current = onExit;
  const onInputRef = useRef(onInput);
  onInputRef.current = onInput;
  const onZoomRef = useRef(onZoom);
  onZoomRef.current = onZoom;
  const exitTextRef = useRef(exitText);
  exitTextRef.current = exitText;
  const fontSizeRef = useRef(fontSize);
  fontSizeRef.current = fontSize;

  const write = (data: string) => {
    const id = idRef.current;
    if (id !== null) return invoke("pty_write", { id, data }).catch(() => {});
    earlyRef.current.push(data);
    return Promise.resolve();
  };

  useEffect(() => {
    const el = host.current;
    if (!el) return;

    const term = new XTerm({
      fontFamily: FONT_FAMILY,
      fontSize: fontSizeRef.current,
      lineHeight: 1,
      cursorBlink: true,
      allowProposedApi: true,
      scrollback: 10000,
      theme: THEME,
    });
    windowsBuild.then((buildNumber) => {
      if (buildNumber !== null) term.options.windowsPty = { backend: "conpty", buildNumber };
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    termRef.current = term;
    screens.set(tabId, () => {
      const buffer = term.buffer.active;
      const lines: string[] = [];
      for (let i = Math.max(0, buffer.length - term.rows); i < buffer.length; i++) {
        lines.push(buffer.getLine(i)?.translateToString(true) ?? "");
      }
      return lines;
    });

    let disposed = false;
    const unlisten: Array<() => void> = [];

    const resize = () => {
      if (el.clientWidth === 0 || el.clientHeight === 0) return;
      fit.fit();
      const id = idRef.current;
      if (id !== null) invoke("pty_resize", { id, cols: term.cols, rows: term.rows }).catch(() => {});
    };
    fitRef.current = resize;
    resize();

    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      const key = e.key.toLowerCase();
      if (e.ctrlKey && !e.altKey && /^[1-9]$/.test(e.key)) return false;
      const zoom = zoomKey(e);
      if (zoom !== null) {
        e.preventDefault();
        onZoomRef.current(zoom);
        return false;
      }
      if (e.ctrlKey && !e.shiftKey && key === "c" && term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection());
        term.clearSelection();
        return false;
      }
      if (e.ctrlKey && key === "v") return false;
      return true;
    });

    let wheelSum = 0;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      e.stopPropagation();
      wheelSum += e.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? e.deltaY : e.deltaY * 40;
      if (Math.abs(wheelSum) < 40) return;
      onZoomRef.current(wheelSum < 0 ? 1 : -1);
      wheelSum = 0;
    };
    el.addEventListener("wheel", onWheel, { capture: true, passive: false });
    const onContext = (e: MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection()).catch(() => {});
        term.clearSelection();
      } else {
        invoke<string>("clipboard_text")
          .then((text) => {
            if (text && !disposed) term.paste(text);
          })
          .catch(() => {});
      }
      term.focus();
    };
    el.addEventListener("contextmenu", onContext, { capture: true });

    const input = term.onData((data) => {
      onInputRef.current();
      if (data === "\x1b" || data === "\x03") invoke("tab_interrupt", { tab: tabId }).catch(() => {});
      const id = idRef.current;
      if (id !== null) invoke("pty_write", { id, data }).catch(() => {});
      else earlyRef.current.push(data);
    });

    let resizeTimer: number | undefined;
    const observer = new ResizeObserver(() => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resize, 100);
    });
    observer.observe(el);

    (async () => {
      unlisten.push(
        await listen<OutputEvent>("pty-output", (e) => {
          if (e.payload.id === idRef.current) term.write(e.payload.data);
        }),
      );
      unlisten.push(
        await listen<ExitEvent>("pty-exit", (e) => {
          if (e.payload.id !== idRef.current) return;
          const code = e.payload.code === null ? null : e.payload.code | 0;
          idRef.current = null;
          term.write("", () => {
            const buf = term.buffer.active;
            let last = buf.length - 1;
            while (last >= 0 && !(buf.getLine(last)?.translateToString(true).trim() ?? "")) last--;
            const cursor = buf.baseY + buf.cursorY;
            let prefix = "\x1b[0m\x1b[?25h";
            if (last > cursor) prefix += `\x1b[${last - buf.baseY + 1};1H`;
            term.write(`${prefix}\r\n\x1b[90m${exitTextRef.current} (${code ?? "?"})\x1b[0m\r\n`);
          });
          onExitRef.current(code);
        }),
      );
      try {
        const spawned = await invoke<number>("pty_spawn", {
          cols: term.cols,
          rows: term.rows,
          tab: tabId,
          project,
          resume: resume ?? null,
          chat: chat ?? null,
          language: language(),
        });
        if (disposed) {
          invoke("pty_close", { id: spawned }).catch(() => {});
          return;
        }
        idRef.current = spawned;
        for (const data of earlyRef.current.splice(0)) invoke("pty_write", { id: spawned, data }).catch(() => {});
        resize();
      } catch (err) {
        if (disposed) return;
        const text = String(err);
        setFailure(text === CLAUDE_NOT_FOUND ? { notFound: true } : { notFound: false, detail: text });
      }
    })();

    return () => {
      disposed = true;
      screens.delete(tabId);
      observer.disconnect();
      window.clearTimeout(resizeTimer);
      el.removeEventListener("wheel", onWheel, { capture: true });
      el.removeEventListener("contextmenu", onContext, { capture: true });
      input.dispose();
      unlisten.forEach((u) => u());
      const id = idRef.current;
      if (id !== null) invoke("pty_close", { id }).catch(() => {});
      idRef.current = null;
      termRef.current = null;
      fitRef.current = null;
      term.dispose();
    };
  }, [tabId, project]);

  useEffect(() => {
    const term = termRef.current;
    if (!term || term.options.fontSize === fontSize) return;
    term.options.fontSize = fontSize;
    fitRef.current?.();
  }, [fontSize]);

  const blocked = status === "permission";
  const composerOn = composer && !exited;

  useEffect(() => {
    if (!active) return;
    const frame = requestAnimationFrame(() => {
      fitRef.current?.();
      if (composerOn && !blocked) composerRef.current?.focus();
      else termRef.current?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [active]);

  useEffect(() => {
    if (!composerOn && active && document.activeElement === document.body) termRef.current?.focus();
  }, [composerOn, active]);

  const send = async (text: string) => {
    onInputRef.current();
    const body = text.replace(/\r\n?/g, "\n").split(PASTE_START).join("").split(PASTE_END).join("");
    const data = body.includes("\n") ? `${PASTE_START}${body.replace(/\n/g, "\r")}${PASTE_END}` : body;
    await write(data);
    await new Promise((r) => setTimeout(r, SUBMIT_DELAY_MS));
    await write("\r");
  };

  return (
    <>
      {failure && (
        <div className="start-error" role="alert">
          <div className="start-error-title">{failure.notFound ? t.claudeNotFoundTitle : t.startFailedTitle}</div>
          <p className="start-error-body">{failure.notFound ? t.claudeNotFoundBody : t.startFailedBody}</p>
          {!failure.notFound && <code className="start-error-detail">{failure.detail}</code>}
          <div className="start-error-actions">
            <button className="primary" onClick={onOpenSettings}>
              {t.openSettings}
            </button>
          </div>
        </div>
      )}
      <div className="terminal" ref={host} />
      {composer && (
        <Composer
          ref={composerRef}
          fontSize={fontSize}
          exited={exited}
          blocked={blocked}
          onSend={send}
          onZoom={(z) => onZoomRef.current(z)}
        />
      )}
    </>
  );
}

const MAX_ROWS = 8;

function Composer({
  ref,
  fontSize,
  exited,
  blocked,
  onSend,
  onZoom,
}: {
  ref: RefObject<HTMLTextAreaElement | null>;
  fontSize: number;
  exited: boolean;
  blocked: boolean;
  onSend: (text: string) => void;
  onZoom: (zoom: Zoom) => void;
}) {
  const [value, setValue] = useState("");
  const history = useRef<string[]>([]);
  const [cursor, setCursor] = useState(0);
  const lineHeight = Math.round(fontSize * 1.4);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, lineHeight * MAX_ROWS + 14)}px`;
  }, [value, lineHeight, ref]);

  const browsing = cursor < history.current.length && value === history.current[cursor];

  const onKeyDown = (e: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    const zoom = zoomKey(e);
    if (zoom !== null) {
      e.preventDefault();
      onZoom(zoom);
      return;
    }
    if (e.nativeEvent.isComposing) return;
    if (blocked) return;
    if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      if (value.trim() === "") return;
      const list = history.current;
      if (list[list.length - 1] !== value) list.push(value);
      if (list.length > 200) list.shift();
      onSend(value);
      setValue("");
      setCursor(list.length);
      return;
    }
    const plain = !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey;
    if (plain && (e.key === "ArrowUp" || e.key === "ArrowDown") && (value === "" || browsing)) {
      const list = history.current;
      if (list.length === 0) return;
      const from = value === "" && !browsing ? list.length : cursor;
      const next = e.key === "ArrowUp" ? Math.max(0, from - 1) : Math.min(list.length, from + 1);
      if (next === from) return;
      e.preventDefault();
      setCursor(next);
      setValue(next === list.length ? "" : list[next]);
    }
  };

  const hint = exited ? t.composerExited : blocked ? t.composerPermission : null;

  return (
    <div className={`composer${blocked ? " blocked" : ""}`}>
      {hint && (
        <p className="composer-hint" role="status">
          {hint}
        </p>
      )}
      <textarea
        ref={ref}
        className="composer-input"
        rows={1}
        value={value}
        placeholder={t.composerPlaceholder}
        aria-label={t.terminalComposer}
        spellCheck={false}
        disabled={exited}
        readOnly={blocked}
        aria-disabled={blocked || exited}
        style={{ fontSize, lineHeight: `${lineHeight}px`, maxHeight: lineHeight * MAX_ROWS + 14 }}
        onChange={(e) => {
          setValue(e.target.value);
          setCursor(history.current.length);
        }}
        onKeyDown={onKeyDown}
      />
    </div>
  );
}
