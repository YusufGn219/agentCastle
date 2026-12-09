export type ProjectStatus = "active" | "waiting" | "closed" | "unknown";

export interface Project {
  name: string;
  alias: string | null;
  summary: string;
  status: ProjectStatus;
  lastSession: string | null;
  codeDir: string | null;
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
  events: Record<string, boolean>;
}

export const defaultHooks: HookSettings = { enabled: true, events: {} };

export interface HookCatalogEntry {
  name: string;
  defaultOn: boolean;
  locked: boolean;
}

export function hookOn(hooks: HookSettings, entry: HookCatalogEntry): boolean {
  if (entry.locked) return false;
  return hooks.events[entry.name] ?? entry.defaultOn;
}

export type SessionDirMode = "vault" | "project" | "custom";

export const sessionDirModes: SessionDirMode[] = ["vault", "project", "custom"];

export interface SessionSettings {
  mode: SessionDirMode;
  custom: string | null;
}

export const defaultSession: SessionSettings = { mode: "vault", custom: null };

export interface Settings {
  claudePath: string | null;
  vaultDir: string | null;
  rootDir: string | null;
  language: string | null;
  notifications: NotificationSettings;
  terminal: TerminalSettings;
  hooks: HookSettings;
  session: SessionSettings;
}

export interface ClaudeInfo {
  path: string | null;
  version: string | null;
  error: string | null;
}

export interface SettingsView {
  settings: Settings;
  claude: ClaudeInfo;
  vaultOk: boolean;
  rootOk: boolean;
  file: string;
}

export type ProjectList =
  | { kind: "ok"; projects: Project[] }
  | { kind: "needsVault" }
  | { kind: "error"; message: string };

export interface HookEvent {
  tab: string;
  project: string | null;
  name: string;
  session: string | null;
  detail: string | null;
  at: number;
}

export interface HookSetup {
  pipe: string;
  hook: string;
  hookFound: boolean;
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
