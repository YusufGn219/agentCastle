import { t } from "./strings";

export const CATEGORIES = ["security", "notify", "context", "log", "other"];

export function defaultCategory(action: string): string {
  if (action === "block") return "security";
  if (action === "context") return "context";
  if (action === "log") return "log";
  return "other";
}

export function categoryOf(hook: { category: string; action: string }): string {
  return hook.category || defaultCategory(hook.action);
}

export function categoryName(key: string): string {
  switch (key) {
    case "security":
      return t.catSecurity;
    case "notify":
      return t.catNotify;
    case "context":
      return t.catContext;
    case "log":
      return t.catLog;
    case "other":
      return t.catOther;
    default:
      return key;
  }
}

export function groupByCategory<T extends { category: string; action: string }>(hooks: T[]): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const hook of hooks) {
    const key = categoryOf(hook);
    groups.set(key, [...(groups.get(key) ?? []), hook]);
  }
  const rank = (key: string) => {
    const i = CATEGORIES.indexOf(key);
    return i < 0 ? CATEGORIES.length : i;
  };
  return [...groups.entries()].sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b));
}
