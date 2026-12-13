import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { confirm, open } from "@tauri-apps/plugin-dialog";
import { language, t } from "./strings";
import { KitChat } from "./KitChat";

type Kind = "agent" | "skill";

interface Kit {
  id: string;
  name: string;
  description: string;
}

interface Kits {
  agents: Kit[];
  skills: Kit[];
}

function problem(e: unknown): string {
  const code = String(e);
  if (code === "name") return t.kitBadName;
  if (code === "exists") return t.kitExists;
  if (code === "empty") return t.kitEmpty;
  if (code === "not-found") return t.kitNotFound;
  if (code === "no-description") return t.kitNoDescription;
  if (code === "too-large") return t.kitTooLarge;
  return code;
}

function Section({ kind, items, onChange }: { kind: Kind; items: Kit[]; onChange: (kits: Kits) => void }) {
  const [adding, setAdding] = useState(false);
  const [asking, setAsking] = useState(false);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [body, setBody] = useState("");
  const [error, setError] = useState<string | null>(null);

  const run = (command: string, args: Record<string, unknown>, done?: () => void) => {
    setError(null);
    invoke<Kits>(command, { kind, language: language(), ...args })
      .then((kits) => {
        onChange(kits);
        done?.();
      })
      .catch((e) => setError(problem(e)));
  };

  const importKit = async () => {
    const picked = await open(
      kind === "agent"
        ? { multiple: false, directory: false, filters: [{ name: "Markdown", extensions: ["md"] }] }
        : { multiple: false, directory: true },
    );
    if (typeof picked === "string") run("kit_import", { source: picked });
  };

  const remove = async (kit: Kit) => {
    if (!(await confirm(`${t.kitRemoveAsk}\n\n${kit.name}`, { kind: "warning" }))) return;
    run("kit_remove", { id: kit.id });
  };

  return (
    <section className="kit-section">
      <h2 className="section-title">{kind === "agent" ? t.kitAgents : t.kitSkills}</h2>
      <p className="field-hint">{kind === "agent" ? t.kitAgentsHint : t.kitSkillsHint}</p>
      <div className="new-project-actions">
        <button type="button" className="secondary" onClick={() => setAdding((v) => !v)}>
          {kind === "agent" ? t.kitNewAgent : t.kitNewSkill}
        </button>
        <button type="button" className="secondary" onClick={() => setAsking((v) => !v)}>
          ✦ {t.hooksAsk}
        </button>
        <button type="button" className="secondary" onClick={importKit}>
          {kind === "agent" ? t.kitImportAgent : t.kitImportSkill}
        </button>
      </div>
      {asking && (
        <KitChat
          kind={kind}
          onClose={() => setAsking(false)}
          onImport={(draft) => {
            setName(draft.name);
            setDescription(draft.description);
            setBody(draft.body);
            setError(null);
            setAdding(true);
          }}
        />
      )}
      {error && <p className="field-bad">{error}</p>}
      {adding && (
        <form
          className="new-project"
          onSubmit={(e) => {
            e.preventDefault();
            run("kit_add", { name, description, body }, () => {
              setName("");
              setDescription("");
              setBody("");
              setAdding(false);
            });
          }}
        >
          <input className="field-input" value={name} placeholder={t.kitName} onChange={(e) => setName(e.target.value)} />
          <input
            className="field-input"
            value={description}
            placeholder={t.kitDescription}
            onChange={(e) => setDescription(e.target.value)}
          />
          <textarea
            className="field-input"
            rows={6}
            value={body}
            placeholder={t.kitBody}
            onChange={(e) => setBody(e.target.value)}
          />
          <div className="new-project-actions">
            <button type="submit" className="primary">
              {t.save}
            </button>
            <button type="button" className="secondary" onClick={() => setAdding(false)}>
              {t.cancel}
            </button>
          </div>
        </form>
      )}
      {items.length === 0 && <p className="field-hint">{t.kitNone}</p>}
      {items.map((kit) => (
        <div key={kit.id} className="kit-row">
          <div>
            <div>{kit.name}</div>
            <div className="field-hint">{kit.description}</div>
          </div>
          <button type="button" className="link-button" onClick={() => remove(kit)}>
            {t.kitRemove}
          </button>
        </div>
      ))}
    </section>
  );
}

export function KitsPage() {
  const [kits, setKits] = useState<Kits>({ agents: [], skills: [] });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<Kits>("kits_list", { language: language() })
      .then(setKits)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <div className="page-scroll">
      <div className="page">
        <h1 className="page-title">{t.kits}</h1>
        <p className="field-hint">{t.kitsHint}</p>
        {error && <p className="field-bad">{error}</p>}
        <Section kind="agent" items={kits.agents} onChange={setKits} />
        <Section kind="skill" items={kits.skills} onChange={setKits} />
      </div>
    </div>
  );
}
