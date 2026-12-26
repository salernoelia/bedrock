import { EditorSelection, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import { frontmatterField, livePreview, setFrontmatter } from "./livepreview";

const DOC = "---\ntags: [a]\n---\nbody";
function make() {
  const view = new EditorView({ state: EditorState.create({ doc: DOC, extensions: [frontmatterField, livePreview] }) });
  view.dispatch({ effects: setFrontmatter.of([0, 18]) });
  return view;
}

describe("frontmatter guard", () => {
  it("moves a caret at document start past the properties", () => {
    const v = make();
    expect(v.state.selection.main.head).toBe(18);
  });
  it("keeps backspace at the body start out of the YAML", () => {
    const v = make();
    v.dispatch({ changes: { from: 17, to: 18 }, userEvent: "delete.backward" });
    expect(v.state.doc.toString()).toBe(DOC);
  });
  it("select all and delete clears only the body", () => {
    const v = make();
    v.dispatch({ changes: { from: 0, to: v.state.doc.length } });
    expect(v.state.doc.toString()).toBe("---\ntags: [a]\n---\n");
  });
  it("lets the properties panel edit with filter off", () => {
    const v = make();
    v.dispatch({ changes: { from: 11, to: 12, insert: "b" }, filter: false });
    expect(v.state.doc.toString()).toContain("[b]");
    v.dispatch({ selection: EditorSelection.cursor(19) });
    expect(v.state.selection.main.head).toBe(19);
  });
});
