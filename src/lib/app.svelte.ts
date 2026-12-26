// Application state and the actions commands and views call. Logic stays in Rust; this only coordinates.

import { tick } from "svelte";
import {
  commands,
  events,
  type Account_Serialize,
  type FileInfo,
  type Init_Serialize,
  type Listing_Serialize,
  type NoteMeta_Serialize,
  type Settings_Serialize,
} from "./bindings";
import { hideKeyboard, keyboardRaised, raiseKeyboard, releaseKeyboard } from "./keyboard.svelte";
import { basename, isLoose, join, kindFromName, parent, stem, within, type Kind } from "./paths";
import { sync } from "./sync.svelte";
import { applyTheme, onSystemTheme } from "./theme";
import { decodeTarget, webUrl } from "./url";
import {
  activeTab,
  addTab,
  allGroups,
  closeTab,
  findGroup,
  findTab,
  flattenMain,
  forgetPath,
  groups,
  mainGroup,
  navigate,
  parse,
  renamePath,
  split,
  tab,
  touchRecent,
  type Tab,
  type Workspace,
} from "../workspace/model";

export type Overlay =
  | { kind: "switcher"; tag?: string; query?: string }
  | { kind: "palette" }
  | { kind: "settings" }
  | { kind: "directories" }
  | { kind: "tabs" }
  | { kind: "templates"; mode: "insert" | "new" }
  | { kind: "image"; src: string; alt: string };

/** A question asked on top of whatever is open, so the overlay underneath keeps its state. */
export type Dialog =
  | { kind: "prompt"; title: string; value: string; suggestions: string[]; resolve: (v: string | null) => void }
  | { kind: "confirm"; title: string; action: string; resolve: (v: boolean) => void };

export type OpenMode = "current" | "tab" | "right";

export type Side = "left" | "right";

/** Click modifiers: Mod opens a new tab, Mod+Shift (or Mod+Alt) a split to the right. */
export function modeOf(e: MouseEvent | KeyboardEvent): OpenMode {
  const mod = e.metaKey || e.ctrlKey;
  if (mod && (e.shiftKey || e.altKey)) return "right";
  return mod ? "tab" : "current";
}

export interface Notice {
  id: number;
  message: string;
  error: boolean;
}

export const app = $state({
  init: null as Init_Serialize | null,
  settings: null as Settings_Serialize | null,
  listing: null as Listing_Serialize | null,
  ws: null as Workspace | null,
  activePath: null as string | null,
  meta: null as NoteMeta_Serialize | null,
  overlay: null as Overlay | null,
  dialog: null as Dialog | null,
  /** Dialogs on screen, whoever opened them. */
  modals: 0,
  notices: [] as Notice[],
  indexVersion: 0,
  indexReady: false,
  phone: false,
  touch: false,
  sourceMode: {} as Record<string, boolean>,
  /** Tabs showing a note for reading: no caret, no keyboard, links open on a tap. */
  viewMode: {} as Record<string, boolean>,
  /** Phones: the open drawer, and the tab each drawer shows (by id; the first one when unset). */
  drawer: null as Side | null,
  drawerTab: { left: null, right: null } as Record<Side, string | null>,
  /** Counts requests to type into the search view, which may be mounted already. */
  searchRequests: 0,
});

let noticeId = 0;
export function notify(message: string, error = false): void {
  const n = { id: ++noticeId, message, error };
  app.notices.push(n);
  setTimeout(() => (app.notices = app.notices.filter((x) => x.id !== n.id)), error ? 8000 : 4000);
}

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

export async function attempt<T>(p: Promise<T>): Promise<T | undefined> {
  try {
    return await p;
  } catch (e) {
    notify(errorMessage(e), true);
    return undefined;
  }
}

export const kindOf = (path: string): Kind => fileInfo(path)?.kind ?? kindFromName(path);

/** Opens an overlay; the ones made for typing bring the keyboard up with them. */
export function openOverlay(overlay: Overlay): void {
  if (overlay.kind === "switcher" || overlay.kind === "palette") raiseKeyboard();
  app.overlay = overlay;
}

export function prompt(title: string, value = "", suggestions: string[] = []): Promise<string | null> {
  raiseKeyboard();
  return new Promise((resolve) => (app.dialog = { kind: "prompt", title, value, suggestions, resolve }));
}

/** Asks before something that cannot be undone. `action` names it on the button. */
export function confirm(title: string, action: string): Promise<boolean> {
  return new Promise((resolve) => (app.dialog = { kind: "confirm", title, action, resolve }));
}

export async function saveSettings(): Promise<void> {
  if (!app.settings) return;
  applyTheme(app.settings, app.phone);
  window.dispatchEvent(new CustomEvent("bedrock:redraw"));
  await attempt(commands.settingsSave($state.snapshot(app.settings)));
}

// ── Boot and directories ────────────────────────────────────────────────────

/** Phones, and tablets sharing the screen with another app, get the phone shell; follows rotation and resizing. */
function updateLayout(): void {
  // The screen's short side tells a phone from a tablet in either orientation, keyboard or not.
  const phone = app.touch && (innerWidth < 768 || Math.min(screen.width, screen.height) < 600);
  app.phone = phone;
  document.documentElement.toggleAttribute("data-phone", phone);
  if (phone && app.ws) flattenMain(app.ws);
  if (app.settings) applyTheme(app.settings, phone);
}

export async function boot(): Promise<void> {
  const init = await commands.appInit();
  app.init = init;
  app.settings = init.config.settings;
  app.touch = init.mobile;
  document.documentElement.toggleAttribute("data-touch", app.touch);
  updateLayout();
  window.addEventListener("resize", updateLayout);
  onSystemTheme(() => app.settings && applyTheme(app.settings, app.phone));

  await events.indexChanged.listen((e) => {
    app.indexVersion++;
    if (e.payload.ready) app.indexReady = true;
    void refreshListing();
  });
  await events.notice.listen((e) => notify(e.payload.message, e.payload.error));
  await events.syncStatus.listen((e) => {
    const p = e.payload;
    sync.state = p.state;
    sync.message = p.message;
    const at = Date.now();
    if (p.message && p.state !== "running") sync.log.push({ at, message: p.message, error: p.error });
    for (const line of p.log) sync.log.push({ at, message: line, error: p.error });
    if (sync.log.length > 200) sync.log.splice(0, sync.log.length - 200);
  });
  await events.docMoved.listen((e) => {
    if (!app.ws) return;
    for (const [from, to] of e.payload.moved) {
      renamePath(app.ws, from, to);
      if (app.activePath === from) app.activePath = to;
    }
  });
  await events.openPaths.listen((e) => e.payload.paths.forEach((p) => void openPath(p, "tab")));

  const active = init.config.active;
  if (active && init.config.directories.some((d) => d.id === active)) await openDirectory(active);
  else app.overlay = { kind: "directories" };

  window.addEventListener("blur", () => void commands.docsFlush());
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) void commands.docsFlush();
  });
}

// Path lookup over the listing, rebuilt only when the listing is replaced. Editors ask per link on
// every redraw, so a scan through the reactive file list there costs seconds in large directories.
let byPath = new Map<string, FileInfo>();
let byPathFor: unknown = null;
export function fileInfo(path: string): FileInfo | undefined {
  const listing = app.listing;
  if (byPathFor !== listing) {
    byPathFor = listing;
    byPath = new Map((listing ? $state.snapshot(listing.files) : []).map((f) => [f.path, f]));
  }
  return byPath.get(path);
}

let listingTimer: ReturnType<typeof setTimeout> | undefined;
async function refreshListing(): Promise<void> {
  clearTimeout(listingTimer);
  listingTimer = setTimeout(async () => {
    const l = await commands.filesList().catch(() => null);
    if (l) app.listing = l;
  }, 50);
}

export async function openDirectory(id: string): Promise<void> {
  if (app.ws && app.listing) await saveWorkspace();
  const listing = await attempt(commands.dirOpen(id));
  if (!listing) return;
  app.indexReady = false;
  app.listing = listing;
  const stored = await commands.workspaceLoad(id);
  app.ws = parse(stored);
  // Phones have no splits: notes left in one would be out of reach.
  if (app.phone) flattenMain(app.ws);
  const g = mainGroup(app.ws);
  const t = activeTab(g);
  app.activePath = typeof t?.state.path === "string" ? t.state.path : null;
  if (app.init) app.init.config.active = id;
  if (app.overlay?.kind === "directories") app.overlay = null;
}

export async function addDirectory(path?: string): Promise<void> {
  const picked = path ?? (await commands.dirPick());
  if (!picked) return;
  const dir = await attempt(commands.dirAdd(picked));
  if (!dir || !app.init) return;
  if (!app.init.config.directories.some((d) => d.id === dir.id)) app.init.config.directories.push(dir);
  await openDirectory(dir.id);
}

/// Adds a directory mirroring a remote folder. Phones get a fresh folder in the app's storage;
/// desktops pick where the local copy lives.
export async function addRemoteDirectory(account: string, remotePath: string): Promise<boolean> {
  const name = remotePath.split("/").filter(Boolean).pop() ?? "Nextcloud";
  const local = app.touch ? name : await commands.dirPick();
  if (!local) return false;
  const dir = await attempt(commands.dirAddRemote(local, account, remotePath));
  if (!dir || !app.init) return false;
  app.init.config.directories = [...app.init.config.directories.filter((d) => d.id !== dir.id), dir];
  await openDirectory(dir.id);
  return true;
}

/// Signs in with Nextcloud's browser login and keeps the account.
export async function signInNextcloud(server: string): Promise<Account_Serialize | null> {
  const account = await attempt(commands.accountLogin(server.trim()));
  return account ? keepAccount(account) : null;
}

/// Mirrors an account the core just added. One that serves calendars becomes the only calendar
/// account, as the core enforces, and its calendars load right away.
export function keepAccount(account: Account_Serialize): Account_Serialize {
  if (!app.init) return account;
  if (account.calendars) for (const a of app.init.config.accounts) a.calendars = false;
  app.init.config.accounts.push(account);
  if (account.calendars) void commands.calSync().catch(() => undefined);
  return account;
}

let wsTimer: ReturnType<typeof setTimeout> | undefined;
export function scheduleWorkspaceSave(): void {
  clearTimeout(wsTimer);
  wsTimer = setTimeout(() => void saveWorkspace(), 500);
}

export async function saveWorkspace(): Promise<void> {
  const id = app.listing?.directory.id;
  if (!app.ws || !id) return;
  await commands.workspaceSave(id, JSON.stringify($state.snapshot(app.ws))).catch(() => undefined);
}

// ── Tabs and navigation ─────────────────────────────────────────────────────

/** Opens a file: in the focused tab, a new tab, or a split to the right. */
export async function openPath(
  path: string,
  mode: OpenMode = "current",
  state: Record<string, unknown> = {},
): Promise<void> {
  const ws = app.ws;
  const view = kindOf(path);
  if (view === "other") {
    await attempt(commands.fileOpenExternal(path));
    return;
  }
  if (!ws) return;
  const g = mainGroup(ws);
  const next = { path, ...state };
  if (mode === "right" && !app.phone) {
    split(ws, g.id, "right", tab(view, next));
  } else {
    const current = activeTab(g);
    if (mode !== "current" || !current) addTab(g, tab(view, next));
    // Somewhere else in the same note is not a step back would undo.
    else if (current.state.path === path) current.state = next;
    else navigate(current, view, next);
    ws.focused = g.id;
  }
  if (!isLoose(path)) touchRecent(ws, path);
  app.activePath = view === "note" || view === "drawing" ? path : app.activePath;
  closeDrawer();
}

/** Shows a drawer; whatever was being typed elsewhere is put down first. */
export function openDrawer(side: Side): void {
  hideKeyboard();
  app.drawer = side;
}

export function closeDrawer(): void {
  if (!app.drawer) return;
  // The keyboard goes with the drawer's field, unless it is up for the note about to open.
  if (!keyboardRaised()) hideKeyboard();
  app.drawer = null;
}

/** Brings a tool view to the front in whichever dock holds it; one in neither joins the right dock. */
export function openView(view: string): void {
  const ws = app.ws;
  if (!ws) return;
  const holding = (side: Side) => [...groups(ws[side].node)].find((g) => g.tabs.some((t) => t.view === view));
  const side: Side = holding("left") ? "left" : "right";
  let g = holding(side);
  if (g) g.active = g.tabs.findIndex((t) => t.view === view);
  else {
    g = groups(ws.right.node).next().value;
    if (!g) return;
    addTab(g, tab(view), g.tabs.length);
  }
  ws[side].collapsed = false;
  if (app.phone) {
    openDrawer(side);
    app.drawerTab[side] = activeTab(g)?.id ?? null;
  }
  if (view === "search") {
    raiseKeyboard();
    app.searchRequests++;
  }
}

/** Shows the active file in the file tree. */
export async function revealActive(): Promise<void> {
  openView("files");
  await tick();
  window.dispatchEvent(new CustomEvent("bedrock:reveal"));
}

export function focusGroup(id: string): void {
  if (!app.ws) return;
  app.ws.focused = id;
  const g = findGroup(app.ws, id);
  const t = g && activeTab(g);
  if (t && (t.view === "note" || t.view === "drawing") && typeof t.state.path === "string")
    app.activePath = t.state.path;
}

export function activateTab(groupId: string, index: number): void {
  const g = app.ws && findGroup(app.ws, groupId);
  if (!g) return;
  g.active = index;
  focusGroup(groupId);
}

export function closeTabById(id: string): void {
  if (!app.ws) return;
  const found = findTab(app.ws, id);
  const path = found?.group.tabs[found.index]?.state.path;
  if (typeof path === "string") void commands.docSave(path);
  closeTab(app.ws, id);
  settleActive();
}

/** After tabs went away: the outline and file commands never keep pointing at a note that is gone. */
function settleActive(): void {
  if (!app.ws) return;
  const open = [...allGroups(app.ws)].some((g) => g.tabs.some((t) => t.state.path === app.activePath));
  if (!open) app.activePath = app.meta = null;
  focusGroup(app.ws.focused);
}

export function focusedTab(): Tab | undefined {
  if (!app.ws) return undefined;
  const g = findGroup(app.ws, app.ws.focused) ?? mainGroup(app.ws);
  return activeTab(g);
}

// ── Notes ───────────────────────────────────────────────────────────────────

interface NewNote {
  title?: string;
  /** Unset: the directory's new-note folder. */
  folder?: string;
  template?: string;
}

/** Creates a note and puts the caret where writing starts: in the name, or in the text once it has one. */
export async function newNote(mode: OpenMode = "tab", { title = "", folder, template }: NewNote = {}): Promise<void> {
  raiseKeyboard();
  const path = await attempt(commands.noteCreate(folder ?? null, title, template ?? null));
  if (!path) return releaseKeyboard();
  await openPath(path, mode, { focus: title ? "body" : "title" });
  // A tab left in reading mode would open the new note read-only.
  const t = focusedTab();
  if (t) delete app.viewMode[t.id];
}

export async function newFolder(within = ""): Promise<void> {
  const name = (await prompt("Folder name"))?.trim();
  if (name) await attempt(commands.folderCreate(join(within, name)));
}

export async function newNoteFromTemplate(template: string): Promise<void> {
  const title = await prompt("Note name");
  if (title !== null) await newNote("tab", { title, template });
}

/** Follows a link: resolves it, or creates the note in the new-note folder. */
export async function openLink(link: string, from: string, mode: OpenMode = "current"): Promise<void> {
  const target = decodeTarget(link);
  const web = webUrl(target);
  if (web) {
    await attempt(commands.openUrl(web));
    return;
  }
  const [file, fragment] = splitFragment(target);
  if (/^[a-z][a-z0-9+.-]*:/i.test(file)) {
    await attempt(commands.openUrl(target));
    return;
  }
  let path = file ? await commands.resolveLink(file, from).catch(() => null) : from;
  if (!path) {
    path = (await attempt(commands.noteCreate(null, stem(file), null))) ?? null;
    if (!path) return;
  }
  await openPath(path, mode, fragment ? { fragment } : {});
}

export function splitFragment(target: string): [string, string | undefined] {
  const i = target.indexOf("#");
  return i < 0 ? [target, undefined] : [target.slice(0, i), target.slice(i + 1)];
}

export async function openDaily(offset = 0): Promise<void> {
  const path = await attempt(commands.dailyNote(offset));
  if (path) await openPath(path, "current");
}

export async function renamePathTo(path: string, next: string): Promise<boolean> {
  if (!next || next === path) return false;
  return (await attempt(commands.fileRename(path, next))) !== undefined;
}

export async function renameInteractive(path: string): Promise<void> {
  const isNote = path.endsWith(".md");
  const name = (await prompt("Rename", isNote ? stem(path) : basename(path)))?.trim();
  if (name) await renamePathTo(path, join(parent(path), isNote ? `${name}.md` : name));
}

export async function deletePath(path: string): Promise<void> {
  // Desktops move it to the trash; phones have none.
  if (app.touch && !(await confirm(`Delete ${stem(path)}?`, "Delete"))) return;
  if ((await attempt(commands.fileDelete(path))) === undefined || !app.ws) return;
  forgetPath(app.ws, path);
  if (app.activePath && within(app.activePath, path)) app.activePath = app.meta = null;
  settleActive();
}

export function openSwitcherForTag(tag: string): void {
  app.overlay = { kind: "switcher", tag };
}

/** Opens an image in the fullscreen viewer overlay. */
export function openImageViewer(src: string, alt = ""): void {
  hideKeyboard();
  app.overlay = { kind: "image", src, alt };
}
