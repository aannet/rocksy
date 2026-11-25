// `create_note`, `create_folder`, `reveal_path` and `copy_path` against the mock backend, which must refuse what
// the core refuses, with the same codes (docs/specs/tree-operations.md, E2). The cases of
// testdata/file_command_cases.json are also played by crates/rocksy-core/tests/file_commands.rs.
import raw from "../../testdata/file_command_cases.json?raw";
import { describe, expect, it } from "vitest";
import type { Backend } from "../src/backend";
import { createMock, type MockControl } from "../src/mock/mock";
import type { ApiError, BackendEvents, Tree } from "../src/types";

type Case = { command: string; at: string; name?: string; relative?: boolean; expect: string };
const shared: { files: string[]; cases: Case[] } = JSON.parse(raw);

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Resolves with the next `event`. */
function next<K extends keyof BackendEvents>(backend: Backend, event: K): Promise<BackendEvents[K]> {
  return new Promise((resolve) => {
    const off = backend.on(event, (payload) => {
      off();
      resolve(payload);
    });
  });
}

/** The second demo vault, registered, open and listed. */
async function open(): Promise<{ backend: Backend; control: MockControl; tree: Tree; abs: (rel: string) => string }> {
  const { backend, control } = createMock(new URLSearchParams("tree=40&delay=0&searchdelay=0"));
  const root = (await backend.pickFolder())!;
  await backend.addVault(root);
  const listing = next(backend, "tree-updated");
  await backend.openVault(root);
  const tree = await listing;
  return { backend, control, tree, abs: (rel) => (rel ? `${root}\\${rel.replace(/\//g, "\\")}` : root) };
}

function run(backend: Backend, c: Case, at: string): Promise<unknown> {
  if (c.command === "create_note") return backend.createNote(at, c.name!);
  if (c.command === "create_folder") return backend.createFolder(at, c.name!);
  if (c.command === "reveal_path") return backend.revealPath(at);
  if (c.command === "copy_path") return backend.copyPath(at, c.relative!);
  throw new Error("unknown command " + c.command);
}

const outcome = (p: Promise<unknown>) =>
  p.then(
    () => "ok",
    (e: ApiError) => e.code ?? e.kind,
  );

describe("file commands: cases shared with the core", () => {
  it("plays them on the files of the case file", async () => {
    const { tree } = await open();
    expect(tree.entries.filter((e) => !e.isDir).map((e) => e.path).sort()).toEqual([...shared.files].sort());
    expect(shared.cases.length).toBeGreaterThan(60);
  });

  for (const c of shared.cases) {
    it(`${c.command} ${JSON.stringify(c.at)} ${JSON.stringify(c.name?.slice(0, 20) ?? c.relative ?? "")}: ${c.expect}`, async () => {
      const { backend, control, abs } = await open();
      const seen: Tree[] = [];
      backend.on("tree-updated", (t) => seen.push(t));
      const at = abs(c.at);
      expect(await outcome(run(backend, c, at))).toBe(c.expect);
      await sleep(5);
      const created = c.expect === "ok" && c.command.startsWith("create_");
      expect(seen.length).toBe(created ? 1 : 0);
      expect(control.revealed).toEqual(c.expect === "ok" && c.command === "reveal_path" ? [at] : []);
      expect(control.copied).toEqual(c.expect === "ok" && c.command === "copy_path" ? [c.relative ? c.at : at] : []);
      if (created) {
        const leaf = c.command === "create_note" ? `${c.name}.md` : c.name!;
        const rel = c.at ? `${c.at}/${leaf}` : leaf;
        expect(seen[0].entries).toContainEqual({ path: rel, isDir: c.command === "create_folder" });
        expect(seen[0].fromSnapshot).toBe(false);
      }
    });
  }
});

describe("file commands: state of the backend", () => {
  it("creates an empty note that can be read and saved, and is indexed", async () => {
    const { backend, abs } = await open();
    const built = next(backend, "tags-ready");
    await backend.buildTags(abs(""));
    await built;
    const reread = next(backend, "tags-ready");
    const { path } = await backend.createNote(abs("Notes"), "Neuve");
    expect(path).toBe(abs("Notes/Neuve.md"));
    expect((await reread).reread).toBe(1);
    const file = await backend.readFile(path);
    expect([file.text, file.size, file.readOnly]).toEqual(["", 0, false]);
    await backend.saveFile(path, "écrit\n", file.mtimeMs);
    expect((await backend.readFile(path)).text).toBe("écrit\n");
  });

  it("makes a new folder a destination once it is listed", async () => {
    const { backend, abs } = await open();
    const listing = next(backend, "tree-updated");
    const { path } = await backend.createFolder(abs(""), "Neuf");
    // As the backend: the name is taken at once, the entry is known after the listing.
    expect(await outcome(backend.createNote(path, "Trop tôt"))).toBe("protected");
    await listing;
    expect((await backend.createNote(path, "Dedans")).path).toBe(abs("Neuf/Dedans.md"));
    expect(await outcome(backend.createFolder(abs(""), "NEUF"))).toBe("exists");
  });

  it("answers busy while a creation runs, and not for reveal and copy", async () => {
    const { backend, control, abs } = await open();
    control.opDelayMs = 20;
    const first = backend.createNote(abs(""), "Un");
    expect(await outcome(backend.createFolder(abs(""), "Deux"))).toBe("busy");
    expect(await outcome(backend.createNote(abs(".obsidian"), ""))).toBe("busy");
    expect(await outcome(backend.revealPath(abs("")))).toBe("ok");
    expect(await outcome(backend.copyPath(abs(""), false))).toBe("ok");
    await first;
    control.opDelayMs = 0;
    // A refused operation releases the lock too.
    expect(await outcome(backend.createNote(abs("Absent"), "x"))).toBe("protected");
    expect(await outcome(backend.createFolder(abs(""), "Deux"))).toBe("ok");
  });

  const every = (backend: Backend, at: string) =>
    Promise.all([
      outcome(backend.createNote(at, "x")),
      outcome(backend.createFolder(at, "y")),
      outcome(backend.revealPath(at)),
      outcome(backend.copyPath(at, false)),
    ]);

  it("refuses everything while the tree is not listed", async () => {
    const { backend, control, abs } = await open();
    control.indexReady = false;
    for (const at of [abs("Notes"), abs("")]) {
      expect(await outcome(backend.createNote(at, "x"))).toBe("index_not_ready");
      expect(await outcome(backend.revealPath(at))).toBe("index_not_ready");
      expect(await outcome(backend.copyPath(at, false))).toBe("index_not_ready");
    }
    // Opening a vault answers from a snapshot first.
    await backend.openVault(abs(""));
    expect(control.indexReady).toBe(false);
  });

  it("only reaches the vault open in the tree", async () => {
    const { backend, control, abs } = await open();
    // Another registered vault, an opened file outside any vault.
    for (const at of [control.root, control.outside, abs("") + "2", ""]) {
      for (const got of await every(backend, at)) expect(["protected", "busy"], at).toContain(got);
      expect(await outcome(backend.createNote(at, "x"))).toBe("protected");
    }
    await backend.closeVault(abs(""));
    expect(await outcome(backend.createNote(abs("Notes"), "x"))).toBe("protected");
    expect(await outcome(backend.revealPath(abs("Notes")))).toBe("protected");
  });

  it("says not found for an entry gone since the listing", async () => {
    const { backend, control, abs } = await open();
    control.remove(abs("Notes"));
    expect(await outcome(backend.createNote(abs("Notes"), "x"))).toBe("not_found");
    expect(await outcome(backend.revealPath(abs("Notes/Lecture.md")))).toBe("not_found");
  });
});
