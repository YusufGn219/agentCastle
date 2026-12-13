import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { language, t } from "./strings";

export interface KitDraft {
  name: string;
  description: string;
  body: string;
}

interface Reply {
  reply: string;
  draft: KitDraft | null;
  cost: number;
}

interface Message {
  from: "you" | "ai";
  text: string;
  draft?: KitDraft | null;
  cost?: number;
}

interface Props {
  kind: "agent" | "skill";
  onImport: (draft: KitDraft) => void;
  onClose: () => void;
}

export function KitChat({ kind, onImport, onClose }: Props) {
  const [session, setSession] = useState(() => crypto.randomUUID());
  const [started, setStarted] = useState(false);
  const [messages, setMessages] = useState<Message[]>([]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const send = () => {
    const message = input.trim();
    if (message === "" || busy) return;
    setMessages((m) => [...m, { from: "you", text: message }]);
    setInput("");
    setBusy(true);
    setError(null);
    invoke<Reply>("kit_chat_send", { kind, session, message, resume: started, language: language() })
      .then((r) => {
        setStarted(true);
        setMessages((m) => [...m, { from: "ai", text: r.reply, draft: r.draft, cost: r.cost }]);
      })
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  const restart = () => {
    setSession(crypto.randomUUID());
    setStarted(false);
    setMessages([]);
    setError(null);
  };

  return (
    <div className="hook-chat">
      <div className="hook-chat-head">
        <span className="hook-editor-title">{kind === "agent" ? t.kitChatAgent : t.kitChatSkill}</span>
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
          <p className="field-hint hook-chat-intro">{t.kitChatIntro}</p>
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
                <div className="hook-title">{m.draft.name}</div>
                <div className="hook-what">{m.draft.description}</div>
                <details>
                  <summary className="link-button">{t.kitChatShow}</summary>
                  <pre className="hook-pre">{m.draft.body}</pre>
                </details>
                <button type="button" className="hook-button primary" onClick={() => onImport(m.draft as KitDraft)}>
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
      </div>
      {error && <p className="field-bad">{error}</p>}
      <div className="hook-test-row">
        <textarea
          className="field-input hook-chat-input"
          rows={2}
          value={input}
          disabled={busy}
          placeholder={kind === "agent" ? t.kitChatAgentExample : t.kitChatSkillExample}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
        />
        <button type="button" className="hook-button primary" disabled={busy || input.trim() === ""} onClick={send}>
          {t.chatSend}
        </button>
      </div>
    </div>
  );
}
