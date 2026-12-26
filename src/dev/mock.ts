// Browser-only development mode: a small in-memory backend behind the generated bindings, so the UI
// can be exercised in a plain browser (layout work, screenshot tests). Never bundled into the app:
// main.ts imports it only when Tauri is absent in a dev build. The data deliberately includes long
// names and values so overflow can be checked.

import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { addDays, isoDate } from "../lib/dates";

type Value = null | boolean | number | string | Value[];

const LONG = "A very long note name that keeps going well past the width of any sidebar or picker row";

const files: Record<string, string> = {
  "Welcome.md": [
    "---",
    "tags:",
    "  - start",
    "  - project/bedrock",
    "  - inbox",
    "  - a-rather-long-tag-name-for-overflow-checks",
    "  - design",
    "aliases:",
    "  - Home",
    "  - Start page",
    "urls:",
    "  - https://example.com/a/very/long/path/that/should/truncate/in/the/pill/instead/of/pushing",
    "  - https://obsidian.md",
    "responsible:",
    "  - Ada Lovelace",
    "  - Grace Hopper",
    "status: In progress, waiting for review from the design team before the next milestone",
    "due: 2026-12-24",
    "priority: 2",
    "done: false",
    "related: '[[Alpha]]'",
    "---",
    "# Welcome",
    "",
    "See [[Alpha]] and [[Beta|the beta]]. #inbox #project/bedrock",
    "",
    "## Tasks",
    "",
    "- [ ] task",
    "- [x] done",
    "",
    "## Math",
    "",
    "$e^{i\\pi}+1=0$",
    "",
    "### A heading that is long enough to need truncation in the outline view of a narrow dock",
    "",
    "| Name | Value |",
    "| --- | ---: |",
    "| one | 1 |",
    "| two | 2 |",
    "",
    "After table.",
    "",
  ].join("\n"),
  "Projects/Alpha.md": "# Alpha\n\nBack to [[Welcome]].\n## Goals\n#### Deep goal\n",
  "Projects/Archive/Old project with a fairly long folder and file name.md": "Old.\n",
  [`Projects/${LONG}.md`]: "Long.\n",
  "Beta.md": "Beta links to [[Alpha]].\n",
  "Meeting notes 2026-12-01.md": "---\nresponsible: Ada Lovelace\n---\nNotes.\n",
  "Daily/2026-12-15.md": "Daily.\n",
  "Daily/2026-12-16.md": "Daily.\n",
  "Daily/2026-12-17.md": "Daily.\n",
  "Daily/2026-11-30.md": "Daily.\n",
  "Templates/Daily.md": "# {{date}}\n",
  "Templates/Meeting.md": "# Meeting\n",
  "attachments/diagram.png": "",
};
let folders = ["Projects", "Projects/Archive", "Daily", "Templates", "attachments"];

const kindOf = (path: string) =>
  path.endsWith(".md") ? "note" : /\.(png|jpe?g|gif|svg)$/.test(path) ? "image" : "other";
const info = (path: string) => ({
  path,
  kind: kindOf(path),
  size: files[path]?.length ?? 0,
  mtime: Date.now() - (path.length % 7) * 3600000,
  created: Date.now() - 86400000 * 3,
});
const settings = {
  theme: "system",
  accent: "",
  editorFont: "",
  editorFontSize: 16,
  permanentProps: ["tags", "urls", "aliases"],
  linkedMentions: true,
  linkDates: true,
  sourceModeDefault: false,
  spellcheck: true,
  hotkeys: {},
  switcherTagSort: { key: "modified", descending: true },
  filesSort: { key: "name", descending: false },
  tagsSortByCount: false,
  taskDueDays: 1,
  taskDueTime: "09:00",
};
const directory = {
  id: "mock",
  name: "Mock directory with a long name",
  path: "/Users/someone/Documents/Notes/Mock directory with a long name",
  settings: {
    newNoteFolder: "",
    attachmentFolder: "attachments",
    dailyFolder: "Daily",
    dailyFormat: "YYYY-MM-DD",
    dailyTemplate: "",
    templatesFolder: "Templates",
    ignore: [],
  },
  sync: null as null | { account: string; remotePath: string; skipAboveMb: number | null },
};
const accounts = [
  {
    id: "acc1",
    kind: "nextcloud",
    server: "https://cloud.example.com",
    user: "someone",
    calendars: true,
    defaultTaskList: null,
  },
];
const listing = () => ({ directory, files: Object.keys(files).map(info), folders });

// Frontmatter: a tiny YAML subset (scalars and block lists), enough for the properties panel.
function frontmatter(text: string): { end: number; props: Array<{ key: string; value: Value }> } | null {
  if (!text.startsWith("---\n")) return null;
  const close = text.indexOf("\n---\n", 4);
  if (close < 0) return null;
  const props: Array<{ key: string; value: Value }> = [];
  for (const line of text.slice(4, close).split("\n")) {
    const item = /^\s+-\s+(.*)$/.exec(line);
    const last = props[props.length - 1];
    if (item && last) {
      last.value = [...(Array.isArray(last.value) ? last.value : []), scalar(item[1] ?? "")];
      continue;
    }
    const kv = /^([^:]+):\s*(.*)$/.exec(line);
    if (kv) props.push({ key: kv[1] ?? "", value: kv[2] ? scalar(kv[2]) : null });
  }
  return { end: close + 5, props };
}

function scalar(s: string): Value {
  const t = s.trim().replace(/^'(.*)'$/, "$1");
  if (t === "true" || t === "false") return t === "true";
  if (/^-?\d+(\.\d+)?$/.test(t)) return Number(t);
  return t;
}

function serialize(props: Array<{ key: string; value: Value }>): string {
  const out = ["---"];
  for (const { key, value } of props) {
    if (Array.isArray(value)) {
      out.push(`${key}:`);
      for (const v of value) out.push(`  - ${String(v)}`);
    } else out.push(`${key}: ${value === null ? "" : /^\[\[/.test(String(value)) ? `'${value}'` : String(value)}`);
  }
  out.push("---", "");
  return out.join("\n");
}

const meta = (text: string) => {
  const fm = frontmatter(text);
  return {
    headings: [...text.matchAll(/^(#{1,6}) (.*)$/gm)].map((m) => ({
      level: m[1]?.length ?? 1,
      text: m[2] ?? "",
      line: text.slice(0, m.index).split("\n").length,
    })),
    props: fm?.props ?? [],
    tags: [],
    frontmatter: fm ? [0, fm.end] : null,
  };
};

const tags = [
  { name: "inbox", count: 3 },
  { name: "start", count: 1 },
  { name: "design", count: 12 },
  { name: "project/bedrock", count: 7 },
  { name: "project/bedrock/ui", count: 2 },
  { name: "project/website", count: 1 },
  { name: "a-rather-long-tag-name-for-overflow-checks-in-the-tags-view", count: 4 },
];

let backlinks = [
  { source: "Beta.md", line: 1, context: "Beta links to [[Alpha]] and back to this note." },
  {
    source: `Projects/${LONG}.md`,
    line: 3,
    context: "A long line of context that mentions [[Welcome]] and keeps going so the row has to truncate nicely.",
  },
];

const contacts = [
  { name: "Ada Lovelace", org: "Analytical Engines Ltd" },
  { name: "Grace Hopper", org: "US Navy" },
  { name: "Alan Turing", org: null },
  {
    name: "Bartholomew Maximilian Featherstonehaugh-Cholmondeley",
    org: "An organisation with a long name and department",
  },
  { name: "Edsger Dijkstra", org: "Eindhoven University of Technology" },
].map((c, i) => ({
  href: `/card/c${i}.vcf`,
  uid: `c${i}`,
  book: "/card/",
  full_name: c.name,
  org: c.org,
  emails: [`${c.name.split(" ")[0]?.toLowerCase()}@example.com`],
  phones: ["+41 44 000 00 00"],
}));

const today = () => isoDate(new Date());
const dayOffset = (n: number) => addDays(n);
const task = (uid: string, summary: string, due: string | null, extra: Record<string, unknown> = {}) => ({
  href: `/cal/personal/${uid}.ics`,
  uid,
  calendar: "/cal/personal/",
  summary,
  description: null,
  due: due ? { kind: "date", date: due } : null,
  priority: "none",
  completed: false,
  completed_at: null,
  parent: null,
  has_children: false,
  recurring: false,
  reminders: [],
  ...extra,
});

const tasks = [
  task("t1", "Send the invoice for November", dayOffset(-2), { priority: "high" }),
  task("t2", "Review pull request", today(), { has_children: true }),
  task("t3", "Subtask with a long title that should truncate before the due label", today(), { parent: "t2" }),
  task("t4", "Book flights", dayOffset(5)),
  task("t5", "Read a book", null),
  task("t6", "Finished thing", null, { completed: true, completed_at: "2026-12-01T09:00:00+00:00" }),
];

/** Other content for the same backend: the website's screenshots set it before the app loads. */
export interface Demo {
  name: string;
  linkDates: boolean;
  folders: string[];
  files: Record<string, string>;
  tags: Array<{ name: string; count: number }>;
  backlinks: Array<{ source: string; line: number; context: string }>;
  /** Summary, then the day it is due, counted from today. */
  tasks: Array<[string, number]>;
  /** Day counted from today, hour, summary and place. */
  events: Array<[number, number, string, string?]>;
}

function load(demo: Demo): void {
  for (const path of Object.keys(files)) delete files[path];
  Object.assign(files, demo.files);
  folders = demo.folders;
  settings.linkDates = demo.linkDates;
  directory.name = demo.name;
  directory.path = `/Users/sam/${demo.name}`;
  tags.splice(0, tags.length, ...demo.tags);
  backlinks = demo.backlinks;
  tasks.splice(0, tasks.length, ...demo.tasks.map(([summary, day], i) => task(`t${i}`, summary, dayOffset(day))));
  events.splice(
    0,
    events.length,
    ...demo.events.map(([day, hour, summary, location], i) =>
      event({ uid: `e${i}`, day, hour, summary, location: location ?? null }),
    ),
  );
}

const calChanged = () => void emit("cal-changed", null);
const indexChanged = (...paths: string[]) => void emit("index-changed", { paths, ready: true });

type Seed = {
  uid: string;
  day: number;
  hour: number;
  summary: string;
  all_day?: boolean;
  location?: string | null;
  description?: string | null;
};

function event({ uid, day, hour, all_day = false, ...rest }: Seed) {
  const date = dayOffset(day);
  const at = (h: number) =>
    all_day
      ? { kind: "date", date: h === hour ? date : dayOffset(day + 1) }
      : { kind: "dateTime", at: `${date}T${String(h).padStart(2, "0")}:00:00`, tz: "Europe/Zurich" };
  return {
    href: `/cal/personal/${uid}.ics`,
    uid,
    calendar: "/cal/personal/",
    location: null as string | null,
    description: null as string | null,
    start: at(hour),
    end: at(hour + 1),
    all_day,
    repeat: "none",
    recurrence_id: null,
    reminders: [
      { kind: "before", minutes: 30 },
      { kind: "before", minutes: 120 },
    ],
    ...rest,
  };
}

// Calendar events by day offset; editors change them in place.
const events = [
  { uid: "e0", day: 0, hour: 0, summary: "Company holiday", all_day: true },
  { uid: "e1", day: 0, hour: 11, summary: "Example event", description: "A longer description\nwith several lines." },
  {
    uid: "e2",
    day: 0,
    hour: 14,
    summary: "Quarterly planning review with the whole product and design organisation",
    location: "Main building, third floor, large conference room by the stairs",
  },
  { uid: "e3", day: 1, hour: 9, summary: "Dentist", location: "Bahnhofstrasse 1" },
  { uid: "e4", day: 3, hour: 12, summary: "Lunch" },
].map(event);

/** Applies the fields an editor sends (`summary`, `due`, …) to a task or an event. */
function assign(target: object | undefined, fields: unknown): void {
  for (const f of fields as Array<{ field: string; value: unknown }>)
    if (target) Object.assign(target, { [f.field]: f.value });
  calChanged();
}

const change = (href: unknown, fields: unknown): void =>
  assign(
    tasks.find((t) => t.href === href),
    fields,
  );

function addTask(fields: unknown): string {
  const t = task(`t${tasks.length + 1}`, "", null);
  tasks.push(t);
  change(t.href, fields);
  return t.href;
}

/** `folder/stem.md`, numbered when taken, as the core names new files. */
function freeName(folder: string, stem: string, ext: string): string {
  for (let i = 0; ; i++) {
    const path = `${folder ? `${folder}/` : ""}${stem}${i ? ` ${i}` : ""}.${ext}`;
    if (!(path in files)) return path;
  }
}

/** Every file at `old` or inside it, with its path under `next`. */
const moves = (old: string, next: string): Array<[string, string]> =>
  Object.keys(files)
    .filter((p) => p === old || p.startsWith(`${old}/`))
    .map((p) => [p, next + p.slice(old.length)]);

export function installMock(): void {
  const { demo } = window as Window & { demo?: Demo };
  if (demo) load(demo);
  mockWindows("main");
  mockConvertFileSrc("macos");
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      const path = String(a.path ?? "");
      switch (cmd) {
        case "app_init":
          return {
            config: { settings, directories: [directory], active: "mock", accounts },
            // `?platform=android` tries what only that platform has.
            platform: new URLSearchParams(location.search).get("platform") ?? "macos",
            // A narrow window (phone viewport emulation) gets the phone shell.
            mobile: window.innerWidth < 768,
            device: "browser",
            version: "dev",
          };
        case "dir_open":
        case "files_list":
          return listing();
        case "doc_open":
          return { text: files[path] ?? "", meta: meta(files[path] ?? "") };
        case "doc_update":
          files[path] = String(a.text);
          return meta(String(a.text));
        case "prop_set": {
          const text = files[path] ?? "";
          const fm = frontmatter(text);
          const props = fm?.props ?? [];
          const value = a.value as Value;
          const empty = value === null || value === "" || (Array.isArray(value) && value.length === 0);
          const at = props.findIndex((p) => p.key === a.key);
          if (at >= 0 && empty) props.splice(at, 1);
          else if (at >= 0) props[at] = { key: String(a.key), value };
          else if (!empty) props.push({ key: String(a.key), value });
          const insert = props.length ? serialize(props) : "";
          return { from: 0, to: fm?.end ?? 0, insert, frontmatter: insert ? [0, insert.length] : null };
        }
        case "resolve_link": {
          const t = String(a.target).toLowerCase();
          return Object.keys(files).find((p) => p.toLowerCase().replace(/\.md$/, "").endsWith(t)) ?? null;
        }
        case "link_text":
          return path.replace(/\.md$/, "").split("/").pop();
        case "switcher_files":
          return Object.keys(files)
            .filter((p) => p.toLowerCase().includes(String(a.query).toLowerCase()))
            .map((p) => ({ file: info(p), alias: null, indices: [] }));
        case "backlinks":
          return backlinks;
        case "search": {
          const q = String((a.query as { text: string }).text).toLowerCase();
          const hits = Object.entries(files)
            .map(([p, text]) => ({
              path: p,
              hits: text
                .split("\n")
                .map((line, i) => ({ line: i + 1, text: line, at: line.toLowerCase().indexOf(q) }))
                .filter((l) => l.at >= 0)
                .map((l) => ({ line: l.line, text: l.text, ranges: [[l.at, l.at + q.length]] })),
            }))
            .filter((f) => f.hits.length);
          return { files: hits, more: false };
        }
        case "tags":
          return tags;
        case "switcher_tags":
          return tags.filter((t) => t.name.includes(String(a.query).toLowerCase())).sort((x, y) => y.count - x.count);
        case "tag_files":
          return Object.keys(files)
            .filter((p) => p.endsWith(".md"))
            .slice(0, 4)
            .map(info);
        case "note_create": {
          const p = freeName(String(a.folder ?? ""), String(a.title || "Untitled"), "md");
          files[p] = a.template ? (files[String(a.template)] ?? "") : "";
          indexChanged(p);
          return p;
        }
        case "daily_note": {
          const p = `Daily/${dayOffset(Number(a.offset))}.md`;
          files[p] ??= "";
          indexChanged(p);
          return p;
        }
        case "attachment_save": {
          const [, stem = "", ext = ""] = /^(.*)\.(\w+)$/.exec(String(a.name)) ?? [];
          const p = freeName("attachments", stem, ext);
          files[p] = String(a.data);
          indexChanged(p);
          return p;
        }
        case "folder_create":
          folders = [...new Set([...folders, path])];
          indexChanged();
          return null;
        case "file_rename": {
          const [old, next] = [String(a.old), String(a.new)];
          if (next in files) throw { message: `Already exists: ${next}` };
          const moved = moves(old, next);
          for (const [from, to] of moved) {
            files[to] = files[from] ?? "";
            delete files[from];
          }
          folders = folders.map((f) => (f === old || f.startsWith(`${old}/`) ? next + f.slice(old.length) : f));
          void emit("doc-moved", { moved });
          indexChanged(old, next);
          return { moved, paths: [old, next], reloads: [] };
        }
        case "file_delete":
          for (const [p] of moves(path, path)) delete files[p];
          folders = folders.filter((f) => f !== path && !f.startsWith(`${path}/`));
          indexChanged(path);
          return null;
        case "template_render":
          return files[path] ?? "";
        case "cal_calendars":
          return [
            {
              href: "/cal/personal/",
              name: "Personal",
              color: "#3b82f6",
              components: ["VEVENT", "VTODO"],
              visible: true,
            },
            {
              href: "/cal/work/",
              name: "Work calendar shared with a team that has a long name",
              color: "#22c55e",
              components: ["VEVENT", "VTODO"],
              visible: false,
            },
          ];
        case "cal_timezone":
          return "Europe/Zurich";
        case "cal_events": {
          const day = (e: (typeof events)[number]) => (e.start.date ?? e.start.at ?? "").slice(0, 10);
          return [...new Set(events.map(day))]
            .sort()
            .map((date) => ({ date, occurrences: events.filter((e) => day(e) === date) }));
        }
        case "cal_event_create":
          events.push({ ...events[1]!, href: `/cal/personal/e${events.length}.ics`, uid: `e${events.length}` });
          assign(events.at(-1), a.fields);
          return events.at(-1)?.href;
        case "cal_event_update":
          assign(
            events.find((e) => e.href === a.href),
            a.fields,
          );
          return null;
        case "cal_event_delete":
          events.splice(
            events.findIndex((e) => e.href === a.href),
            1,
          );
          calChanged();
          return null;
        case "cal_event":
          return null;
        case "cal_task_create":
          return addTask(a.fields);
        case "cal_day_task_create":
          return addTask([
            { field: "summary", value: a.summary },
            { field: "due", value: { kind: "date", date: today() } },
          ]);
        case "cal_task_update":
          change(a.href, a.fields);
          return null;
        case "cal_task_complete":
          change(a.href, [
            { field: "completed", value: a.done },
            { field: "completed_at", value: a.done ? new Date().toISOString() : null },
          ]);
          return null;
        case "cal_task_delete":
          tasks.splice(
            tasks.findIndex((t) => t.href === a.href),
            1,
          );
          calChanged();
          return null;
        case "cal_day_tasks":
          return /\d{4}-\d{2}-\d{2}\.md$/.test(path)
            ? tasks.filter((t) => !t.completed && !t.parent && t.due && t.due.date <= today())
            : null;
        case "cal_tasks": {
          const open = tasks.filter((t) => !t.completed);
          const due = (test: (d: string) => boolean) => open.filter((t) => t.due && test(t.due.date));
          const { show_completed } = a.filter as { show_completed: boolean };
          return {
            overdue: due((d) => d < today()),
            today: due((d) => d === today()),
            upcoming: due((d) => d > today()),
            no_date: open.filter((t) => !t.due),
            completed: show_completed ? tasks.filter((t) => t.completed) : [],
          };
        }
        case "templates":
          return ["Templates/Daily.md", "Templates/Meeting.md"];
        case "prop_keys":
          return ["tags", "aliases", "urls", "responsible", "status", "due"];
        case "contacts": {
          const q = String(a.query ?? "").toLowerCase();
          return contacts.filter((c) => c.full_name.toLowerCase().includes(q));
        }
        case "sync_enable":
          directory.sync = { account: String(a.account), remotePath: String(a.remotePath ?? ""), skipAboveMb: null };
          return directory;
        case "sync_disable":
          directory.sync = null;
          return directory;
        case "contact_update": {
          const c = contacts.find((x) => x.href === a.href);
          const name = (a.fields as Array<{ field: string; value: unknown }>).find((f) => f.field === "fullName");
          if (c && name) c.full_name = String(name.value);
          calChanged();
          return null;
        }
        case "contact_groups":
          return ["Family", "Work"];
        case "contact_books":
          return [{ href: "/card/", name: "Contacts", visible: true }];
        case "contact": {
          const c = contacts.find((x) => x.href === a.href) ?? contacts[0];
          return {
            ...c,
            name: { family: "", given: "", additional: "", prefix: "", suffix: "" },
            title: "Engineer",
            emails: (c?.emails ?? []).map((value) => ({ value, types: ["work"] })),
            phones: (c?.phones ?? []).map((value) => ({ value, types: ["cell"] })),
            addresses: [],
            birthday: { year: 1815, month: 12, day: 10 },
            url: "https://example.com",
            note: "",
            has_photo: false,
            groups: ["Work"],
          };
        }
        case "dir_pick":
          return "/Users/someone/Notes";
        case "remote_folders": {
          const tree: Record<string, string[]> = {
            "": ["Documents", "notes", "Photos", "A very long folder name that keeps going past the edge"],
            notes: ["Excalidraw", "Journal", "Work"],
          };
          return tree[String(a.path)] ?? [];
        }
        case "account_add_opencloud":
        case "account_add_dav": {
          const account = {
            id: `acc${accounts.length + 1}`,
            kind: cmd === "account_add_opencloud" ? "opencloud" : "dav",
            server: String(a.server),
            user: String(a.user),
            calendars: false,
            defaultTaskList: null,
          };
          accounts.push(account);
          return account;
        }
        case "dir_add_remote":
          return {
            ...directory,
            id: "remote",
            name: String(a.path).split("/").pop(),
            path: String(a.path),
            sync: { account: a.account, remotePath: a.remotePath, skipAboveMb: null },
          };
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
