// What a property value is and what it points to. Types are inferred, as Obsidian does.

import type { Prop } from "../../lib/bindings";
import { webUrl } from "../../lib/url";

export type Value = Prop["value"];
export type Kind = "list" | "checkbox" | "number" | "date" | "datetime" | "text";

const LIST_KEYS = new Set(["tags", "aliases", "urls", "cssclasses"]);
/** Values are people from the contacts. */
const CONTACT_KEYS = new Set(["responsible", "people", "attendees", "contacts"]);
/** Values are web addresses even without a scheme ("example.com"). */
const URL_KEYS = new Set(["urls", "url", "website", "link", "links", "source"]);

const WIKI = /^\[\[([^\]|]+)(\|[^\]]*)?\]\]$/;
const SCHEME = /^(https?:|mailto:)/;
const HOST = /^(www\.)?[\w-]+(\.[\w-]+)+(\/\S*)?$/;

export const isPeople = (key: string): boolean => CONTACT_KEYS.has(key);

/** `permanent` properties are always lists. */
export function kindOfValue(key: string, v: Value, permanent: string[]): Kind {
  if (LIST_KEYS.has(key) || permanent.includes(key) || Array.isArray(v)) return "list";
  if (typeof v === "boolean") return "checkbox";
  if (typeof v === "number") return "number";
  if (typeof v !== "string") return "text";
  if (/^\d{4}-\d{2}-\d{2}$/.test(v)) return "date";
  return /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(v) ? "datetime" : "text";
}

export function asList(v: Value): string[] {
  if (Array.isArray(v)) return v.map(String);
  return typeof v === "string" && v ? v.split(",").map((s) => s.trim()) : [];
}

export const isEmpty = (v: Value): boolean => v === null || v === "" || (Array.isArray(v) && v.length === 0);

/** How a value reads: a wikilink shows its target. */
export const display = (v: string): string => WIKI.exec(v)?.[1] ?? v;

export type Target = { kind: "tag" | "person" | "note" | "web"; to: string };

/** What a click on the value opens, or `null` for plain text. */
export function targetOf(key: string, v: string): Target | null {
  if (key === "tags") return { kind: "tag", to: v };
  if (isPeople(key)) return { kind: "person", to: v };
  const note = WIKI.exec(v)?.[1];
  if (note) return { kind: "note", to: note };
  if (SCHEME.test(v)) return { kind: "web", to: v };
  return URL_KEYS.has(key) && HOST.test(v) ? { kind: "web", to: webUrl(v) ?? `https://${v}` } : null;
}

/** The list with what was typed added; `null` when there is nothing new to add. */
export function withItem(key: string, list: string[], typed: string): string[] | null {
  const item = typed.trim().replace(key === "tags" ? /^#+/ : /^$/, "");
  return !item || list.includes(item) ? null : [...list, item];
}
