// Workspace tree: one model for docks, splits and tab groups, serialized as is.

import { within } from "../lib/paths";

export type TabState = Record<string, unknown>;

export interface Tab {
  id: string;
  view: string;
  state: TabState;
  back: TabState[];
  forward: TabState[];
}

export interface Group {
  kind: "group";
  id: string;
  tabs: Tab[];
  active: number;
}

export interface Split {
  kind: "split";
  id: string;
  direction: "row" | "column";
  children: Node[];
  sizes: number[];
}

export type Node = Group | Split;

export interface Dock {
  node: Node;
  size: number;
  collapsed: boolean;
}

export interface Workspace {
  left: Dock;
  right: Dock;
  main: Node;
  focused: string;
  recent: string[];
  closed: Tab[];
}

export type Area = "left" | "right" | "main";
export type Edge = "left" | "right" | "top" | "bottom" | "center";

let counter = 0;
export const uid = (prefix: string): string => `${prefix}${Date.now().toString(36)}${(counter++).toString(36)}`;

export const tab = (view: string, state: TabState = {}): Tab => ({ id: uid("t"), view, state, back: [], forward: [] });
export const group = (tabs: Tab[] = []): Group => ({ kind: "group", id: uid("g"), tabs, active: 0 });

export function initial(): Workspace {
  const main = group();
  return {
    left: { node: group([tab("files"), tab("search"), tab("daily"), tab("tasks")]), size: 260, collapsed: false },
    right: {
      node: group([tab("outline"), tab("backlinks"), tab("tags"), tab("agenda"), tab("contacts")]),
      size: 280,
      collapsed: false,
    },
    main,
    focused: main.id,
    recent: [],
    closed: [],
  };
}

export function* groups(node: Node): Generator<Group> {
  if (node.kind === "group") yield node;
  else for (const c of node.children) yield* groups(c);
}

export function* allGroups(ws: Workspace): Generator<Group> {
  yield* groups(ws.main);
  yield* groups(ws.left.node);
  yield* groups(ws.right.node);
}

export function findGroup(ws: Workspace, id: string): Group | undefined {
  for (const g of allGroups(ws)) if (g.id === id) return g;
  return undefined;
}

export function findTab(ws: Workspace, tabId: string): { group: Group; index: number } | undefined {
  for (const g of allGroups(ws)) {
    const index = g.tabs.findIndex((t) => t.id === tabId);
    if (index >= 0) return { group: g, index };
  }
  return undefined;
}

export function areaOf(ws: Workspace, groupId: string): Area {
  for (const g of groups(ws.left.node)) if (g.id === groupId) return "left";
  for (const g of groups(ws.right.node)) if (g.id === groupId) return "right";
  return "main";
}

/** The main-area group that receives opened notes: the focused one, else the first. */
export function mainGroup(ws: Workspace): Group {
  const focused = findGroup(ws, ws.focused);
  if (focused && areaOf(ws, focused.id) === "main") return focused;
  const first = groups(ws.main).next().value;
  if (first) return first;
  const g = group();
  ws.main = g;
  return g;
}

export const activeTab = (g: Group): Tab | undefined => g.tabs[g.active];

/** Navigates a tab to new state, keeping its history. */
export function navigate(t: Tab, view: string, state: TabState): void {
  if (t.view === view && JSON.stringify(t.state) === JSON.stringify(state)) return;
  t.back.push({ ...t.state, view: t.view });
  if (t.back.length > 50) t.back.shift();
  t.forward = [];
  t.view = view;
  t.state = state;
}

export function goBack(t: Tab, forward = false): boolean {
  const from = forward ? t.forward : t.back;
  const to = forward ? t.back : t.forward;
  const prev = from.pop();
  if (!prev) return false;
  to.push({ ...t.state, view: t.view });
  const { view, ...state } = prev;
  t.view = typeof view === "string" ? view : t.view;
  t.state = state;
  return true;
}

export function addTab(g: Group, t: Tab, index = g.active + 1): Tab {
  const at = Math.min(Math.max(index, 0), g.tabs.length);
  g.tabs.splice(at, 0, t);
  g.active = at;
  return t;
}

/** Removes a tab, returning it. Empty non-root groups are pruned by `normalize`. */
export function removeTab(ws: Workspace, tabId: string): Tab | undefined {
  const found = findTab(ws, tabId);
  if (!found) return undefined;
  const { group: g, index } = found;
  const [t] = g.tabs.splice(index, 1);
  if (g.active >= g.tabs.length) g.active = Math.max(0, g.tabs.length - 1);
  else if (index < g.active) g.active--;
  return t;
}

export function closeTab(ws: Workspace, tabId: string): void {
  const t = removeTab(ws, tabId);
  if (!t) return;
  ws.closed.push(t);
  if (ws.closed.length > 20) ws.closed.shift();
  normalize(ws);
}

/** Splits `target` at `edge`, placing `t` in the new group. Returns the new group. */
export function split(ws: Workspace, targetId: string, edge: Exclude<Edge, "center">, t: Tab): Group {
  const direction = edge === "left" || edge === "right" ? "row" : "column";
  const fresh = group([t]);
  const before = edge === "left" || edge === "top";
  const replace = (node: Node): Node => {
    if (node.kind === "group") {
      if (node.id !== targetId) return node;
      return {
        kind: "split",
        id: uid("s"),
        direction,
        children: before ? [fresh, node] : [node, fresh],
        sizes: [1, 1],
      };
    }
    const i = node.children.findIndex((c) => c.kind === "group" && c.id === targetId);
    if (i >= 0 && node.direction === direction) {
      node.children.splice(before ? i : i + 1, 0, fresh);
      const share = (node.sizes[i] ?? 1) / 2;
      node.sizes.splice(i, 1, share, share);
      return node;
    }
    node.children = node.children.map(replace);
    return node;
  };
  ws.main = replace(ws.main);
  ws.left.node = replace(ws.left.node);
  ws.right.node = replace(ws.right.node);
  ws.focused = fresh.id;
  return fresh;
}

/** Moves a tab onto a group: `center` joins it at `index`, an edge splits it. */
export function moveTab(ws: Workspace, tabId: string, targetId: string, edge: Edge, index?: number): void {
  const found = findTab(ws, tabId);
  const target = findGroup(ws, targetId);
  if (!found || !target) return;
  if (edge !== "center" && found.group.id === targetId && found.group.tabs.length === 1) return;
  const t = removeTab(ws, tabId);
  if (!t) return;
  if (edge === "center") {
    addTab(target, t, index ?? target.tabs.length);
    ws.focused = target.id;
  } else {
    split(ws, targetId, edge, t);
  }
  normalize(ws);
}

/** Rescales sizes to average 1: CSS flex-grow below a total of 1 leaves part of the space empty. */
export function proportions(sizes: number[]): number[] {
  const sum = sizes.reduce((a, b) => a + (b > 0 ? b : 0), 0);
  if (!sum) return sizes.map(() => 1);
  return sizes.map((s) => ((s > 0 ? s : 0) / sum) * sizes.length);
}

/** Prunes empty groups and single-child splits; each area keeps at least one group. */
export function normalize(ws: Workspace): void {
  const prune = (node: Node): Node | null => {
    if (node.kind === "group") return node.tabs.length ? node : null;
    const kept: Node[] = [];
    const sizes: number[] = [];
    node.children.forEach((c, i) => {
      const n = prune(c);
      if (n) {
        kept.push(n);
        sizes.push(node.sizes[i] ?? 1);
      }
    });
    if (kept.length === 0) return null;
    if (kept.length === 1) return kept[0] ?? null;
    node.children = kept;
    node.sizes = proportions(sizes);
    return node;
  };
  const keep = (node: Node): Node => prune(node) ?? (node.kind === "group" ? node : group());
  ws.main = keep(ws.main);
  ws.left.node = keep(ws.left.node);
  ws.right.node = keep(ws.right.node);
  if (!findGroup(ws, ws.focused)) ws.focused = mainGroup(ws).id;
}

/** Updates every tab showing `from` after a rename. */
export function renamePath(ws: Workspace, from: string, to: string): void {
  for (const g of allGroups(ws))
    for (const t of g.tabs) {
      if (t.state.path === from) t.state = { ...t.state, path: to };
      for (const s of [...t.back, ...t.forward]) if (s.path === from) s.path = to;
    }
  ws.recent = ws.recent.map((p) => (p === from ? to : p));
}

/** Closes every tab showing `path` or a file inside it, and drops it from histories and recents. */
export function forgetPath(ws: Workspace, path: string): void {
  const gone = (s: TabState) => typeof s.path === "string" && within(s.path, path);
  for (const g of [...allGroups(ws)])
    for (const t of [...g.tabs]) {
      t.back = t.back.filter((s) => !gone(s));
      t.forward = t.forward.filter((s) => !gone(s));
      if (gone(t.state)) removeTab(ws, t.id);
    }
  ws.recent = ws.recent.filter((p) => !within(p, path));
  ws.closed = ws.closed.filter((t) => !gone(t.state));
  normalize(ws);
}

/** Joins a split main area into one group, in order, keeping the focused tab in front. */
export function flattenMain(ws: Workspace): void {
  if (ws.main.kind === "group") return;
  const front = activeTab(mainGroup(ws));
  const all = group([...groups(ws.main)].flatMap((g) => g.tabs));
  all.active = Math.max(
    0,
    all.tabs.findIndex((t) => t.id === front?.id),
  );
  if (areaOf(ws, ws.focused) === "main") ws.focused = all.id;
  ws.main = all;
}

export function touchRecent(ws: Workspace, path: string): void {
  ws.recent = [path, ...ws.recent.filter((p) => p !== path)].slice(0, 30);
}

/** Reads a stored workspace, falling back to the default layout on any mismatch. */
export function parse(json: string | null): Workspace {
  if (!json) return initial();
  try {
    const ws = JSON.parse(json) as Workspace;
    if (!ws.main || !ws.left?.node || !ws.right?.node) return initial();
    ws.recent ??= [];
    ws.closed ??= [];
    normalize(ws);
    return ws;
  } catch {
    return initial();
  }
}
