// The name rules of the UI must give what the core gives. The cases are shared with the core:
// testdata/name_cases.json is also played by crates/rocksy-core/src/fsops/names.rs.
import raw from "../../testdata/name_cases.json?raw";
import { describe, expect, it } from "vitest";
import { extensionOf, validateName, type EntryKind, type NameReason } from "../src/names";

type Case = { name: string; kind: EntryKind; ok: boolean; reason?: NameReason };
const cases: Case[] = JSON.parse(raw);

describe("name rules: cases shared with the core", () => {
  it("has the cases the core test plays", () => {
    expect(cases.length).toBeGreaterThanOrEqual(60);
  });

  for (const [i, c] of cases.entries()) {
    it(`${i} ${c.kind} ${JSON.stringify(c.name.slice(0, 40))}`, () => {
      const got = validateName(c.name, c.kind);
      expect(got).toBe(c.reason ?? null);
      expect(got === null).toBe(c.ok);
    });
  }

  it("reserved names are compared with ASCII case only", () => {
    expect(validateName("conın$", "file")).toBeNull();
    expect(validateName("coNiN$", "file")).toBe("reserved");
  });

  it("splits the extension like the core", () => {
    expect(extensionOf("a.tar.gz")).toBe(".gz");
    expect(extensionOf("README")).toBe("");
    expect(extensionOf(".hidden")).toBe("");
    expect(extensionOf("a.")).toBe(".");
  });
});
