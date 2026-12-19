import type { UiLanguage } from "./types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { es } from "./i18n/es";
import { en } from "./i18n/en";

const MESSAGES = {
  es,
  en,
} as const;

export type TranslationKey = keyof (typeof MESSAGES)["es"];

export function getLocale(lang: UiLanguage): string {
  return lang === "en" ? "en-US" : "es-ES";
}

export function translate(
  lang: UiLanguage,
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  let text: string = MESSAGES[lang][key] ?? MESSAGES.es[key];
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      text = text.replaceAll(`{${k}}`, String(v));
    }
  }
  return text;
}

export function useI18n() {
  const lang = usePomodorumStore((s) => s.preferences?.language ?? "es");
  return {
    lang,
    locale: getLocale(lang),
    t: (key: TranslationKey, vars?: Record<string, string | number>) =>
      translate(lang, key, vars),
  };
}
