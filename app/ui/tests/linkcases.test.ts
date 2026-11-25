// Link resolution of the UI must give what the core gives. The cases are shared with the core:
// testdata/link_resolution_cases.json is also played by crates/rocksy-core/tests/link_resolution_cases.rs
// against LinkResolver and against the real index.
import raw from "../../testdata/link_resolution_cases.json?raw";
import { describe, expect, it } from "vitest";
import { FileIndex, parseWikilink, percentDecode, resolveLink } from "../src/resolve";

type Case = { why: string; from: string; syntax: "wiki" | "markdown"; target: string; expected: string | null };
type Cases = { files: string[]; cases: Case[]; decode: { raw: string; decoded: string }[] };
const shared: Cases = JSON.parse(raw);

/** The target as the UI hands it to the resolver: a wikilink as written, a Markdown destination decoded. */
const stored = (c: Case): string => (c.syntax === "wiki" ? c.target : percentDecode(c.target).trim());

describe("link resolution: cases shared with the core", () => {
  const index = FileIndex.fromPaths(shared.files);

  it("has the cases the core test plays", () => {
    expect(shared.cases.length).toBeGreaterThanOrEqual(40);
    expect(shared.decode.length).toBeGreaterThanOrEqual(10);
  });

  for (const c of shared.cases) {
    it(`resolution cases shared with the core: ${c.why}`, () => {
      expect(resolveLink(stored(c), c.from, index)).toBe(c.expected);
    });
  }

  for (const d of shared.decode) {
    it(`percent decoding ${JSON.stringify(d.raw)}`, () => {
      expect(percentDecode(d.raw)).toBe(d.decoded);
    });
  }
});

describe("link resolver construction", () => {
  it("builds from a plain list of paths", () => {
    const before = FileIndex.fromPaths(["Accueil.md", "Notes/Plan.md", "Projets/Plan.md"]);
    const after = FileIndex.fromPaths(["Accueil.md", "Archives/Plan.md", "Projets/Plan.md"]);
    expect(before.files).toEqual(["Accueil.md", "Notes/Plan.md", "Projets/Plan.md"]);
    expect(resolveLink("Plan", "Accueil.md", before)).toBe("Notes/Plan.md");
    expect(resolveLink("Plan", "Accueil.md", after)).toBe("Projets/Plan.md");
    expect(resolveLink("Notes/Plan", "Accueil.md", after)).toBeNull();
    // Same answers whatever the order of the list.
    const reversed = FileIndex.fromPaths([...shared.files].reverse());
    const forward = FileIndex.fromPaths(shared.files);
    for (const c of shared.cases) expect(resolveLink(stored(c), c.from, reversed), c.why).toBe(resolveLink(stored(c), c.from, forward));
  });

  it("orders ambiguous names like the core (bytes, then code points)", () => {
    const index = FileIndex.fromPaths(["zz/N.md", "é/N.md", "ab/N.md", "😀/N.md", "\uffffa/N.md", "x/N.md"]);
    // "é" is two bytes: "é/N.md" is as long as "zz/N.md"; "😀" is four bytes like "\uffffa".
    expect(index.named("n.md")).toEqual(["x/N.md", "ab/N.md", "zz/N.md", "é/N.md", "\uffffa/N.md", "😀/N.md"]);
    expect(resolveLink("N", "", index)).toBe("x/N.md");
  });

  it("reads a pipe escaped in a table like the core", () => {
    expect(parseWikilink("Note\\|alias")).toEqual({ target: "Note", heading: null, alias: "alias" });
    expect(parseWikilink("Note#Titre\\|a")).toEqual({ target: "Note", heading: "Titre", alias: "a" });
  });
});
