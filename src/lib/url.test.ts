import { describe, expect, it } from "vitest";
import { webUrl } from "./url";

describe("webUrl", () => {
  it("adds a scheme to www and known hosts", () => {
    expect(webUrl("www.example.com")).toBe("https://www.example.com");
    expect(webUrl("www.example.com/a?b=1#c")).toBe("https://www.example.com/a?b=1#c");
    expect(webUrl("example.com/docs")).toBe("https://example.com/docs");
  });
  it("keeps real schemes", () => {
    expect(webUrl("https://a.b/c")).toBe("https://a.b/c");
    expect(webUrl("mailto:a@b.ch")).toBe("mailto:a@b.ch");
  });
  it("leaves note names alone", () => {
    for (const t of ["Meeting notes", "notes.md", "folder/a.b", "image.png", "v1.2", "Plan#Goals"])
      expect(webUrl(t)).toBeNull();
  });
});
