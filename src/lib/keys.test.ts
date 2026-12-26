import { describe, expect, it } from "vitest";
import { normalize, toCodeMirror } from "./keys";

describe("chords", () => {
  it("normalizes modifier order and case", () => {
    expect(normalize("shift+mod+f")).toBe("Mod+Shift+F");
    expect(normalize("Alt+Mod+ArrowLeft")).toBe("Mod+Alt+ArrowLeft");
  });

  it("converts to CodeMirror notation", () => {
    expect(toCodeMirror("Mod+Shift+F")).toBe("Mod-Shift-f");
    expect(toCodeMirror("Alt+Enter")).toBe("Alt-Enter");
  });
});
