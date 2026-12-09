import { tr, type Strings } from "./i18n/tr";
import { en } from "./i18n/en";

export type Language = "tr" | "en";

export const tables: Record<Language, Strings> = { tr, en };

export const languageNames: Record<Language, string> = { tr: "Türkçe", en: "English" };

export function pickLanguage(tag: string | undefined): Language {
  return tag?.toLowerCase().startsWith("tr") ? "tr" : "en";
}

export function resolveLanguage(choice: string | null | undefined): Language {
  return choice === "tr" || choice === "en" ? choice : pickLanguage(navigator.language);
}

let current: Language = resolveLanguage(null);
document.documentElement.lang = current;
const listeners = new Set<() => void>();

export function setLanguage(choice: string | null | undefined) {
  const next = resolveLanguage(choice);
  document.documentElement.lang = next;
  if (next === current) return;
  current = next;
  listeners.forEach((listener) => listener());
}

export function onLanguage(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function language(): Language {
  return current;
}

export function locale(): string {
  return current === "tr" ? "tr-TR" : "en-US";
}

export const t: Strings = new Proxy({} as Strings, {
  get: (_, key) => tables[current][key as keyof Strings],
});
