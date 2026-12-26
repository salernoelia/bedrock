// Every view, the one list behind layout, palette and mobile drawers.

import type { Component } from "svelte";
import Folder from "@lucide/svelte/icons/folder";
import SearchIcon from "@lucide/svelte/icons/search";
import ListTree from "@lucide/svelte/icons/list-tree";
import Link2 from "@lucide/svelte/icons/link-2";
import Hash from "@lucide/svelte/icons/hash";
import SquareCheck from "@lucide/svelte/icons/square-check";
import CalendarDays from "@lucide/svelte/icons/calendar-days";
import RefreshCw from "@lucide/svelte/icons/refresh-cw";
import FileText from "@lucide/svelte/icons/file-text";
import CalendarClock from "@lucide/svelte/icons/calendar-clock";
import Users from "@lucide/svelte/icons/users";
import type { Tab } from "../workspace/model";
import { basename } from "../lib/paths";
import Files from "./files/Files.svelte";
import Search from "./search/Search.svelte";
import Outline from "./outline/Outline.svelte";
import Backlinks from "./backlinks/Backlinks.svelte";
import Tags from "./tags/Tags.svelte";
import Tasks from "./tasks/Tasks.svelte";
import Agenda from "./agenda/Agenda.svelte";
import SyncLog from "./synclog/SyncLog.svelte";
import Daily from "./daily/Daily.svelte";
import Contacts from "./contacts/Contacts.svelte";
import Note from "./note/Note.svelte";
import Drawing from "./drawing/Drawing.svelte";
import Image from "./image/Image.svelte";
import Empty from "./empty/Empty.svelte";

type Icon = Component<{ size?: number; strokeWidth?: number }>;

export interface ViewDef {
  id: string;
  title: string;
  icon: Icon;
  component: Component<{ tab: Tab; groupId: string }>;
  /** Content views show a file; tool views (files, outline…) can sit in the docks. */
  content: boolean;
}

const tool = (id: string, title: string, icon: Icon, component: Component): ViewDef => ({
  id,
  title,
  icon,
  component: component as ViewDef["component"],
  content: false,
});
const content = (id: string, title: string, component: Component<{ tab: Tab; groupId: string }>): ViewDef => ({
  id,
  title,
  icon: FileText,
  component,
  content: true,
});

export const views: ViewDef[] = [
  tool("files", "Files", Folder, Files),
  tool("search", "Search", SearchIcon, Search),
  tool("outline", "Outline", ListTree, Outline),
  tool("backlinks", "Backlinks", Link2, Backlinks),
  tool("tags", "Tags", Hash, Tags),
  tool("tasks", "Tasks", SquareCheck, Tasks),
  tool("agenda", "Agenda", CalendarDays, Agenda),
  tool("daily", "Daily notes", CalendarClock, Daily),
  tool("contacts", "Contacts", Users, Contacts),
  tool("synclog", "Sync log", RefreshCw, SyncLog),
  content("note", "Note", Note as ViewDef["component"]),
  content("drawing", "Drawing", Drawing as ViewDef["component"]),
  content("image", "Image", Image as ViewDef["component"]),
  content("empty", "New tab", Empty as unknown as ViewDef["component"]),
];

const byId = new Map(views.map((v) => [v.id, v]));

export const view = (id: string): ViewDef => byId.get(id) ?? (byId.get("empty") as ViewDef);

export function tabTitle(t: Tab): string {
  const p = t.state.path;
  if (typeof p === "string") return basename(p).replace(/\.md$/i, "");
  return view(t.view).title;
}
