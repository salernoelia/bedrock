import { describe, expect, it } from "vitest";
import {
  addTab,
  allGroups,
  closeTab,
  flattenMain,
  forgetPath,
  goBack,
  group,
  initial,
  mainGroup,
  moveTab,
  navigate,
  parse,
  renamePath,
  split,
  tab,
  type Split,
} from "./model";

describe("workspace model", () => {
  it("opens tabs in the main group", () => {
    const ws = initial();
    const g = mainGroup(ws);
    addTab(g, tab("note", { path: "a.md" }));
    addTab(g, tab("note", { path: "b.md" }));
    expect(g.tabs.map((t) => t.state.path)).toEqual(["a.md", "b.md"]);
    expect(g.active).toBe(1);
  });

  it("splits and prunes back", () => {
    const ws = initial();
    const g = mainGroup(ws);
    const a = addTab(g, tab("note", { path: "a.md" }));
    const fresh = split(ws, g.id, "right", tab("note", { path: "b.md" }));
    expect(ws.main.kind).toBe("split");
    expect((ws.main as Split).children.length).toBe(2);
    expect(ws.focused).toBe(fresh.id);
    closeTab(ws, fresh.tabs[0]!.id);
    expect(ws.main.kind).toBe("group");
    expect(mainGroup(ws).tabs[0]!.id).toBe(a.id);
  });

  it("moves a tab from a dock into the main area and back to an edge", () => {
    const ws = initial();
    const outline = (ws.right.node as ReturnType<typeof group>).tabs[0]!;
    const main = mainGroup(ws);
    addTab(main, tab("note", { path: "a.md" }));
    moveTab(ws, outline.id, main.id, "center");
    expect(main.tabs.map((t) => t.view)).toContain("outline");
    moveTab(ws, outline.id, main.id, "bottom");
    expect(ws.main.kind).toBe("split");
    expect((ws.main as Split).direction).toBe("column");
  });

  it("same-direction splits stay flat", () => {
    const ws = initial();
    const g = mainGroup(ws);
    addTab(g, tab("note"));
    const b = split(ws, g.id, "right", tab("note"));
    split(ws, b.id, "right", tab("note"));
    expect((ws.main as Split).children.length).toBe(3);
  });

  it("closing a nested split never leaves unused space", () => {
    const ws = initial();
    const g = mainGroup(ws);
    addTab(g, tab("note"));
    const b = split(ws, g.id, "right", tab("empty"));
    const c = split(ws, b.id, "right", tab("empty"));
    split(ws, c.id, "right", tab("empty"));
    closeTab(ws, g.tabs[0]!.id);
    const sizes = (ws.main as Split).sizes;
    expect(sizes.reduce((a, x) => a + x, 0)).toBeCloseTo(sizes.length);
  });

  it("keeps per-tab history", () => {
    const t = tab("note", { path: "a.md" });
    navigate(t, "note", { path: "b.md" });
    navigate(t, "note", { path: "c.md" });
    expect(goBack(t)).toBe(true);
    expect(t.state.path).toBe("b.md");
    expect(goBack(t, true)).toBe(true);
    expect(t.state.path).toBe("c.md");
    expect(goBack(t, true)).toBe(false);
  });

  it("follows renames and survives serialization", () => {
    const ws = initial();
    addTab(mainGroup(ws), tab("note", { path: "a.md" }));
    renamePath(ws, "a.md", "z.md");
    const back = parse(JSON.stringify(ws));
    expect([...allGroups(back)].flatMap((g) => g.tabs).some((t) => t.state.path === "z.md")).toBe(true);
    expect(parse("{bad").main.kind).toBe("group");
  });

  it("forgets a deleted folder everywhere", () => {
    const ws = initial();
    const g = mainGroup(ws);
    const kept = addTab(g, tab("note", { path: "work/a.md" }));
    navigate(kept, "note", { path: "home.md" });
    addTab(g, tab("note", { path: "work/b.md" }));
    addTab(g, tab("note", { path: "workshop.md" }));
    ws.recent = ["work/a.md", "home.md"];
    ws.closed = [tab("note", { path: "work/c.md" })];
    forgetPath(ws, "work");
    expect(mainGroup(ws).tabs.map((t) => t.state.path)).toEqual(["home.md", "workshop.md"]);
    expect([kept.back, ws.recent, ws.closed]).toEqual([[], ["home.md"], []]);
  });

  it("joins splits for a phone and keeps the focused note in front", () => {
    const ws = initial();
    const g = mainGroup(ws);
    addTab(g, tab("note", { path: "a.md" }));
    ws.focused = split(ws, g.id, "right", tab("note", { path: "b.md" })).id;
    flattenMain(ws);
    const main = mainGroup(ws);
    expect(ws.main).toBe(main);
    expect(main.tabs.map((t) => t.state.path)).toEqual(["a.md", "b.md"]);
    expect([main.active, ws.focused]).toEqual([1, main.id]);
  });
});
