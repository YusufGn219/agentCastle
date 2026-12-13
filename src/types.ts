export type ProjectStatus = "active" | "waiting" | "closed" | "unknown";

export interface Project {
  name: string;
  alias: string | null;
  summary: string;
  status: ProjectStatus;
  lastSession: string | null;
  codeDir: string | null;
  codeMissing: boolean;
  card: string | null;
}

export type SoundName = "none" | "default" | "mail" | "sms" | "reminder" | "im";

export const soundNames: SoundName[] = ["default", "reminder", "mail", "sms", "im", "none"];

export const noticeDelays = [10, 20, 60];

export interface KindSetting {
  enabled: boolean;
  sound: SoundName;
}

export interface NotificationSettings {
  soundOn: boolean;
  ask: KindSetting;
  yourTurn: KindSetting;
  error: KindSetting;
  delaySeconds: number;
  hideDetails: boolean;
}

export const defaultNotifications: NotificationSettings = {
  soundOn: true,
  ask: { enabled: true, sound: "reminder" },
  yourTurn: { enabled: true, sound: "default" },
  error: { enabled: true, sound: "default" },
  delaySeconds: 20,
  hideDetails: false,
};

export interface TerminalSettings {
  fontSize: number;
  composer: boolean;
}

export const FONT_SIZE_MIN = 10;
export const FONT_SIZE_MAX = 24;
export const FONT_SIZE_DEFAULT = 14;

export const defaultTerminal: TerminalSettings = { fontSize: FONT_SIZE_DEFAULT, composer: false };

export function clampFontSize(n: number): number {
  if (!Number.isFinite(n)) return FONT_SIZE_DEFAULT;
  return Math.min(FONT_SIZE_MAX, Math.max(FONT_SIZE_MIN, Math.round(n)));
}

export interface HookSettings {
  enabled: boolean;
  guard: boolean;
  events: Record<string, boolean>;
}

export const defaultHooks: HookSettings = { enabled: true, guard: true, events: {} };

export interface HookCatalogEntry {
  name: string;
  defaultOn: boolean;
  locked: boolean;
  required: boolean;
}

export interface ExtraHook {
  file: string;
  id: string;
  event: string;
  action: string;
  matcher: string;
  text: string;
  contains: string;
  script: string;
  category: string;
  description: string;
  enabled: boolean;
  error: string | null;
}

export interface ExtraDraft {
  id: string;
  event: string;
  matcher: string;
  description: string;
  action: string;
  text: string;
  contains: string;
  script: string;
  category: string;
}

export interface Imported {
  report: { added: number; replaced: number; skipped: number; conflicts: string[] };
  hooks: ExtraHook[];
}

export interface ExtraTest {
  code: number | null;
  stdout: string;
  stderr: string;
  ms: number;
  timedOut: boolean;
}

export function hookOn(hooks: HookSettings, entry: HookCatalogEntry): boolean {
  if (entry.locked) return false;
  if (entry.required) return true;
  return hooks.events[entry.name] ?? entry.defaultOn;
}

export interface Settings {
  claudePath: string | null;
  vaultDir: string | null;
  rootDir: string | null;
  language: string | null;
  notifications: NotificationSettings;
  terminal: TerminalSettings;
  hooks: HookSettings;
}

export interface ClaudeInfo {
  path: string | null;
  version: string | null;
  error: string | null;
}

export interface SettingsView {
  settings: Settings;
  claude: ClaudeInfo;
  home: string;
  rootOk: boolean;
  file: string;
}

export type ProjectList =
  | { kind: "ok"; projects: Project[] }
  | { kind: "error"; message: string };

export interface HookEvent {
  tab: string;
  project: string | null;
  name: string;
  session: string | null;
  detail: string | null;
  chat: number | null;
  at: number;
}

export interface HookSetup {
  pipe: string;
  hook: string;
  hookFound: boolean;
  extraFound: boolean;
  settingsFile: string | null;
  error: string | null;
}

export type TabStatus = "idle" | "running" | "permission" | "yourTurn" | "error";

export interface TabState {
  tab: string;
  status: TabStatus;
  since: number;
}

export const statusOrder: TabStatus[] = ["permission", "yourTurn", "error", "running", "idle"];

export interface PermissionAsk {
  id: number;
  tab: string;
  tool: string | null;
  summary: string | null;
  reason: string | null;
}

export interface ChatReply {
  reply: string;
  draft: ExtraDraft | null;
  cost: number;
}

export interface PersonalHook {
  key: string;
  enabled: boolean;
  event: string;
  matcher: string;
  command: string;
  kind: string;
}

export interface PersonalView {
  hooks: PersonalHook[];
  active: boolean;
  file: string;
}

export const today = () => new Date().toLocaleDateString("sv-SE");

export function chatName(project: string | null, chat: number | null | undefined, none: string) {
  const name = project ?? none;
  return chat && chat >= 2 ? `${name} · ${chat}` : name;
}

export interface HistoryRow {
  at: number;
  session: string;
  project: string | null;
  kind: "message" | "reply" | "command" | "edit" | "asked" | "allowed" | "denied" | "blocked" | "hookfailed";
  text: string;
  chat: number | null;
  resumable: boolean;
}
