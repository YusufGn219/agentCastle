import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ScriptRisks } from "./ScriptRisks";
import { language, t } from "./strings";
import type { ChatReply, ExtraDraft } from "./types";

interface Message {
  from: "you" | "ai";
  text: string;
  draft?: ExtraDraft | null;
  cost?: number;
}

interface Props {
  inbox: { n: number; text: string } | null;
  onImport: (draft: ExtraDraft) => void;
  onClose: () => void;
}

const actionName = (action: string) =>
  action === "block" ? t.hookActBlock : action === "context" ? t.hookActContext : action === "log" ? t.hookActLog : t.hookActScript;

export function HookChat({ inbox, onImport, onClose }: Props) {
  const [session, setSession] = useState(() => crypto.randomUUID());
  const [started, setStarted] = useState(false);
  const [messages, setMessages] = useState<Message[]>([]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const end = useRef<HTMLDivElement>(null);
  const handled = useRef(0);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "nearest" });
  }, [messages, busy]);

  const send = (text: string) => {
    const message = text.trim();
    if (message === "" || busy) return;
    setMessages((m) => [...m, { from: "you", text: message }]);
    setInput("");
    setBusy(true);
    setError(null);
    invoke<ChatReply>("hook_chat_send", { session, message, resume: started, language: language() })
      .then((r) => {
        setStarted(true);
        setMessages((m) => [...m, { from: "ai", text: r.reply, draft: r.draft, cost: r.cost }]);
      })
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  useEffect(() => {
    if (inbox && inbox.n !== handled.current) {
      handled.current = inbox.n;
      send(inbox.text);
    }
  }, [inbox]);

  const restart = () => {
    setSession(crypto.randomUUID());
    setStarted(false);
    setMessages([]);
    setError(null);
  };

  return (
    <div className="hook-chat">
      <div className="hook-chat-head">
        <span className="hook-editor-title">{t.chatTitle}</span>
        <span className="hook-chat-head-actions">
          <button type="button" className="link-button" disabled={busy} onClick={restart}>
            {t.chatNew}
          </button>
          <button type="button" className="link-button" onClick={onClose}>
            {t.chatClose}
          </button>
        </span>
      </div>
      {messages.length === 0 && (
        <>
          <p className="field-hint hook-chat-intro">{t.chatIntro}</p>
          <p className="field-hint hook-chat-intro">{t.chatNote}</p>
        </>
      )}
      <div className="hook-chat-log">
        {messages.map((m, i) => (
          <div key={i} className={`hook-msg ${m.from}`}>
            <div className="hook-msg-who">{m.from === "you" ? t.chatYou : t.chatAi}</div>
            <div className="hook-msg-text">{m.text}</div>
            {m.draft && (
              <div className="hook-card">
                <div className="hook-title">
                  {m.draft.id} <code className="hook-code">{m.draft.event}</code>
                  {m.draft.matcher && <code className="hook-code">{m.draft.matcher}</code>}
                  <span className="hook-default">{actionName(m.draft.action)}</span>
                </div>
                {m.draft.description && <div className="hook-what">{m.draft.description}</div>}
                {m.draft.action === "block" && m.draft.contains && <div className="hook-off">“{m.draft.contains}”</div>}
                {m.draft.text && <div className="hook-off">{m.draft.text}</div>}
                {m.draft.action === "script" && <ScriptRisks script={m.draft.script} />}
                {m.draft.action === "script" && (
                  <details>
                    <summary className="link-button">{t.chatShowScript}</summary>
                    <pre className="hook-pre">{m.draft.script}</pre>
                  </details>
                )}
                <button type="button" className="hook-button primary" onClick={() => onImport(m.draft as ExtraDraft)}>
                  {t.chatImport}
                </button>
              </div>
            )}
            {m.cost !== undefined && m.cost > 0 && (
              <div className="field-hint">
                {t.chatCost}: ${m.cost.toFixed(3)}
              </div>
            )}
          </div>
        ))}
        {busy && <div className="field-hint">{t.chatBusy}</div>}
        <div ref={end} />
      </div>
      {error && <p className="field-bad">{error}</p>}
      <div className="hook-test-row">
        <textarea
          className="field-input hook-chat-input"
          rows={2}
          value={input}
          disabled={busy}
          placeholder={t.chatPlaceholder}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send(input);
            }
          }}
        />
        <button type="button" className="hook-button primary" disabled={busy || input.trim() === ""} onClick={() => send(input)}>
          {t.chatSend}
        </button>
      </div>
    </div>
  );
}
