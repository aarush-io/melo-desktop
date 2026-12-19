// The UI's languages. English text is the key, so anything not yet translated shows in
// English rather than as a code. Placeholders are written {name}.

import de from "../locales/de.json";
import es from "../locales/es.json";
import fr from "../locales/fr.json";
import it from "../locales/it.json";
import ptBR from "../locales/pt-BR.json";

type Table = Record<string, string>;

export const languages: { tag: string | null; name: string }[] = [
  { tag: null, name: "System" },
  { tag: "en", name: "English" },
  { tag: "de", name: "Deutsch" },
  { tag: "es", name: "Español" },
  { tag: "fr", name: "Français" },
  { tag: "it", name: "Italiano" },
  { tag: "pt-BR", name: "Português (Brasil)" },
];

const tables: Record<string, Table> = { de, es, fr, it, "pt-BR": ptBR };

const current = $state({ lang: "en" });

/** The language a tag (or, for null, the system) comes out as. */
export function resolveLanguage(tag: string | null): string {
  const wanted = (tag ?? (typeof navigator !== "undefined" ? navigator.language : "en")) || "en";
  const lower = wanted.toLowerCase();
  if (lower.startsWith("pt")) return "pt-BR";
  const base = lower.split("-")[0]!;
  return base in tables ? base : "en";
}

export function setLanguage(tag: string | null): void {
  current.lang = resolveLanguage(tag);
  if (typeof document !== "undefined") document.documentElement.lang = current.lang;
}

export function language(): string {
  return current.lang;
}

/** `text` in the UI's language, with each {name} filled from `vars`. */
export function t(text: string, vars?: Record<string, string | number>): string {
  const out = tables[current.lang]?.[text] || text;
  if (!vars) return out;
  return out.replace(/\{(\w+)\}/g, (whole, name: string) =>
    name in vars ? String(vars[name]) : whole,
  );
}
