// In-memory backend used in an ordinary browser and by the headless tests.
// It simulates a vault (tree, a ~320 KB note, tags, images) with realistic delays.
// It follows the contract, including what the backend refuses: paths outside the registered vaults and the files
// opened explicitly (`invalid`), saving anything but `.md` / `.markdown`, files over 50 MiB, `limit` capped at 1000.
// URL parameters: tree=<entries> start=session|arg|fresh|novault open=<vault-relative path> delay=<factor> bigkb=<KB>
// firstfile=0 (no `StartupInfo.firstFile`)
import type { Backend } from "../backend";
import type { ApiError, ApplyResult, BackendEvents, CopyResult, CreatedEntry, FileContent, FileOpJournal, Fragment, MovePlan, MoveWarning, Session, SkippedFile, TagCount, Tree, TreeEntry, VaultRef } from "../types";
import { storeLang } from "../i18n";
import { OPEN_KEY, writeStorage } from "../rightpanelprefs";
import { basename, dirname, extname, isImagePath, isMarkdownPath, isNetworkPath, joinAbs, samePath, toRel } from "../paths";
import { DEMO_BLOCKS, DEMO_CALLOUTS, DEMO_CANVAS, DEMO_LIVE_PREVIEW, DEMO_OUTSIDE, bigNote, hash, smallNote, svgImage, treeFiles } from "./gen";
import { scanTags } from "./tagscan";
import { MockIndex, parseLinks } from "./index";
import { FileIndex } from "../resolve";
import { type EntryKind, extensionOf, validateName } from "../names";

const ROOT = "C:\\Vaults\\Demo";
const ROOT2 = "D:\\Vaults\\Second";
const OUTSIDE = "C:\\Temp\\Notes\\hors-vault.md";
/** Next to OUTSIDE: readable through a link (folder of an opened file), never writable. */
const NEIGHBOUR = "C:\\Temp\\Notes\\voisin.md";
const NEIGHBOUR_TXT = "C:\\Temp\\Notes\\memo.txt";
/** Exists but lies outside every vault and every opened folder: `invalid`. */
const FORBIDDEN = "C:\\Prive\\secret.md";
const MAX_READ_BYTES = 50 * 1024 * 1024;
const MAX_RESULTS = 1000;
/** Longest absolute path a file operation may create, in UTF-16 units. */
const MAX_PATH_UNITS = 259;
const BIG_REL = "01__WORK/__DAILY NOTES DEMO.md";

interface MockFile {
  text: string;
  mtimeMs: number;
  /** Size reported instead of the text length (to simulate a huge file without allocating it). */
  size?: number;
}

export interface MockControl {
  root: string;
  outside: string;
  bigPath: string;
  timings: { name: string; ms: number }[];
  saves: { path: string; size: number; expectedMtimeMs?: number }[];
  sessions: Session[];
  calls: string[];
  genMs: Record<string, number>;
  /** Simulates an external modification of a file (other machine, Drive sync). */
  touch(path: string, text?: string): void;
  /** Simulates the deletion (or move) of a file by another tool: `file-changed` with `deleted: true`. */
  remove(path: string): void;
  /** Creates or replaces a file; `size` overrides the reported size (limit tests). */
  setFile(path: string, text: string, size?: number): void;
  /** Content as "on disk" (what `save_file` received last), or null. */
  textOf(path: string): string | null;
  /** Records a path as opened explicitly by the user (command line, dialog, drop). */
  allowOpened(path: string): void;
  emit<K extends keyof BackendEvents>(event: K, payload: BackendEvents[K]): void;
  tagsReady: boolean;
  searchReady: boolean;
  /** The next saves fail with these errors, in order (then saves work again). */
  failSaves: ApiError[];
  /** Extra delay of `save_file` / `read_file`, in ms (a locked file is retried for about 2 s by the real backend). */
  saveDelayMs: number;
  readDelayMs: number;
  closeAcks: number;
  quits: number;
  closedVaults: string[];
  /** False while the tree of the open vault is not a listing (just opened): file operations answer `index_not_ready`. */
  indexReady: boolean;
  /** How long `create_note` / `create_folder` run, in ms: meanwhile another one is `busy`. */
  opDelayMs: number;
  /** The next copy stops with an `io` error once it created this many entries (0: nothing, an error). */
  failCopyAfter: number | null;
  /** Paths `reveal_path` was asked to show (no file explorer is started). */
  revealed: string[];
  /** Texts `copy_path` would have put in the clipboard (the real clipboard is never touched). */
  copied: string[];
  /** Saves that were in flight or done when `quit` was called: [done, started]. */
  savesAtQuit: [number, number] | null;
  /** Warnings added to every plan (`plan_move`), to show the preview. */
  moveWarnings: MoveWarning[];
  /** How long a plan stays applicable, in ms (120 s in the app). */
  planTtlMs: number;
  /** The next apply stops right after the move, as a crash would: the journal stays interrupted. */
  failApplyAfterMove: boolean;
  /** Plans made and applied, undos run (tests). */
  moveCalls: { plans: number; applies: number; undos: number };
}

declare global {
  interface Window {
    rocksyMock?: MockControl;
  }
}

/** `localStorage` may be missing or refuse writes. */
function removeStorage(key: string): void {
  try {
    localStorage.removeItem(key);
  } catch {
    /* storage unavailable */
  }
}

export function createMockBackend(params: URLSearchParams): Backend {
  return createMock(params).backend;
}

/** The mock backend with its control handle (tests under Node have no `window.rocksyMock`). */
export function createMock(params: URLSearchParams): { backend: Backend; control: MockControl } {
  // `lang=fr|en` stores the interface language before the first translated string is used (browser scenarios).
  const uiLang = params.get("lang");
  if (uiLang === "fr" || uiLang === "en") storeLang(uiLang);
  // `panel=0|1` resets the right panel (closed or open, default width and folding), before the application reads it.
  const panel = params.get("panel");
  if (panel === "0" || panel === "1") {
    for (const k of ["rightPanelWidth", "outlineFold", "propertiesFold", "tagsFold", "fileInfoFold", "linksIn", "linksOut"]) removeStorage("rocksy." + k);
    writeStorage(OPEN_KEY, panel);
  }
  const treeCount = Number(params.get("tree") ?? 1200);
  const start = params.get("start") ?? "session";
  const delayFactor = Number(params.get("delay") ?? 1);
  const bigBytes = Number(params.get("bigkb") ?? 320) * 1000;
  const t0 = Date.now() - Math.round(performance.now());

  const sleep = (ms: number) => new Promise<void>((r) => (ms * delayFactor > 0 ? setTimeout(r, ms * delayFactor) : r()));
  /** Same `kind`, wording and `code` as the core. */
  const fail = (kind: ApiError["kind"], message: string, code?: ApiError["code"]): never => {
    throw (code ? { kind, message, code } : { kind, message }) satisfies ApiError;
  };

  const files = new Map<string, MockFile>();
  const key = (abs: string) => abs.replace(/\//g, "\\").toLowerCase();
  const images = new Map<string, string>();
  const listeners = new Map<string, Set<(p: unknown) => void>>();
  /** Files opened explicitly by the user: kept by the backend, never supplied by the page. */
  const opened = new Set<string>();
  const deleted = new Set<string>();
  /** Entries made by `create_note`: kept as they are, never generated again. */
  const createdNotes = new Set<string>();
  /** Root of the vault open in the tree. */
  let openRoot: string | null = null;
  let operationRunning = false;
  /** Entries created but not yet in a listing: on "disk", not yet in the tree the guards know. */
  const unlisted = new Set<string>();
  /** Folders returned by `pick_folder` during this session: the only ones `add_vault` accepts. */
  const pickedFolders = new Set<string>();
  const emit = <K extends keyof BackendEvents>(event: K, payload: BackendEvents[K]) => {
    // `open-files` comes from the OS (second launch, drop): those paths become opened files.
    if (event === "open-files") for (const p of (payload as BackendEvents["open-files"]).paths) opened.add(key(p));
    listeners.get(event)?.forEach((cb) => cb(payload));
  };
  let savesStarted = 0;
  const baseMtime = Date.UTC(2026, 10, 20, 8, 0, 0);

  const fixed: Record<string, () => string> = {
    "00__DEMO/Live Preview.md": () => DEMO_LIVE_PREVIEW,
    "00__DEMO/Tableaux et code.md": () => DEMO_BLOCKS,
    "00__DEMO/Callouts.md": () => DEMO_CALLOUTS,
    "00__DEMO/Carte.canvas": () => DEMO_CANVAS,
    "00__DEMO/Journal.md": () => "# Journal\n\nNote courte liée depuis la démonstration. #demo\n",
    [BIG_REL]: () => {
      const t = performance.now();
      const s = bigNote(bigBytes);
      control.genMs.bigNote = Math.round((performance.now() - t) * 10) / 10;
      return s;
    },
  };
  images.set(key(joinAbs(ROOT, "_ASSETS/schema.png")), svgImage("schema.png (image fabriquée)", 640, 300, 215));
  images.set(key(joinAbs(ROOT, "_ASSETS/photo.png")), svgImage("photo.png (image fabriquée)", 480, 300, 160));
  images.set(key("C:\\Temp\\Notes\\img\\local.png"), svgImage("img/local.png, relative au fichier", 420, 220, 280));
  files.set(key(OUTSIDE), { text: DEMO_OUTSIDE, mtimeMs: baseMtime });
  files.set(key(NEIGHBOUR), { text: "# Voisin\n\nNote atteinte par un lien depuis un fichier hors vault : lecture seule.\n", mtimeMs: baseMtime });
  files.set(key(NEIGHBOUR_TXT), { text: "Fichier texte : Rocksy n'enregistre que le Markdown.\n", mtimeMs: baseMtime });
  files.set(key(FORBIDDEN), { text: "# Hors périmètre\n", mtimeMs: baseMtime });
  opened.add(key(OUTSIDE));

  let vaults: VaultRef[] = start === "fresh" ? [] : [{ path: ROOT, name: "Demo" }];
  interface MockTree {
    rels: string[];
    entries: TreeEntry[];
    byRel: Map<string, TreeEntry>;
  }
  const trees = new Map<string, MockTree>();

  // Contract order: directories first, case-insensitive alphabetical.
  const sortEntries = (entries: TreeEntry[]) =>
    entries.sort((a, b) => (a.isDir === b.isDir ? a.path.toLowerCase().localeCompare(b.path.toLowerCase()) : a.isDir ? -1 : 1));

  function buildTree(root: string): MockTree {
    const cached = trees.get(key(root));
    if (cached) return cached;
    const t = performance.now();
    let rels: string[];
    if (samePath(root, ROOT)) {
      rels = [...Object.keys(fixed), "_ASSETS/schema.png", "_ASSETS/photo.png", ...treeFiles(Math.max(0, treeCount - 12))];
    } else {
      rels = ["Accueil.md", "Notes/Idées en vrac.md", "Notes/Lecture.md", "Projets/Plan.md", "Projets/Budget.md", "Images/croquis.png"];
    }
    const dirs = new Set<string>();
    for (const r of rels) {
      let i = r.indexOf("/");
      while (i >= 0) {
        dirs.add(r.slice(0, i));
        i = r.indexOf("/", i + 1);
      }
    }
    const entries: TreeEntry[] = [];
    for (const d of dirs) entries.push({ path: d, isDir: true });
    for (const r of rels) entries.push({ path: r, isDir: false });
    sortEntries(entries);
    const byRel = new Map<string, TreeEntry>();
    for (const e of entries) if (!e.isDir) byRel.set(e.path.toLowerCase(), e);
    const built = { rels, entries, byRel };
    trees.set(key(root), built);
    control.genMs["tree:" + basename(root)] = Math.round((performance.now() - t) * 10) / 10;
    return built;
  }

  /** Registered vault containing `abs`, if any. */
  function vaultOf(abs: string): { root: string; rel: string } | null {
    for (const v of vaults) {
      const rel = toRel(v.path, abs);
      if (rel != null) return { root: v.path, rel };
    }
    return null;
  }

  const isVault = (path: string) => vaults.some((v) => samePath(v.path, path));

  /** Contract, "Accès aux fichiers": may the page read this path? */
  function canRead(abs: string): boolean {
    const k = key(abs);
    if (vaultOf(abs) || opened.has(k)) return true;
    if (isNetworkPath(abs)) return false;
    const ext = extname(abs);
    if (!(isMarkdownPath(abs) || ext === "txt" || ext === "canvas" || isImagePath(abs))) return false;
    for (const o of opened) if (k.startsWith(key(dirname(o)) + "\\")) return true;
    return false;
  }

  /** Contract: writing is allowed under a registered vault or in a file opened explicitly, `.md` / `.markdown` only. */
  const canWrite = (abs: string) => !!vaultOf(abs) || opened.has(key(abs));
  /** Contract (SV-2): no save into a dot entry of a registered vault (a component below the vault root starts with a dot). */
  const dotEntryInVault = (abs: string) => !!vaultOf(abs)?.rel.split(/[\\/]/).some((c) => c.startsWith("."));
  const writable = (abs: string) => canWrite(abs) && isMarkdownPath(abs) && !/[\\/]\.obsidian[\\/]/i.test(abs) && !dotEntryInVault(abs);

  function load(abs: string): MockFile | null {
    const k = key(abs);
    if (deleted.has(k)) return null;
    const hit = files.get(k);
    if (hit) return hit;
    const v = vaultOf(abs);
    if (!v) return null;
    const tree = buildTree(v.root);
    const entry = tree.byRel.get(v.rel.toLowerCase());
    if (!entry) return null;
    const text = samePath(v.root, ROOT) && fixed[entry.path] ? fixed[entry.path]() : /\.(md|canvas)$/i.test(entry.path) ? (entry.path.endsWith(".canvas") ? DEMO_CANVAS : smallNote(entry.path)) : "";
    const f = { text, mtimeMs: baseMtime - (hash(entry.path) % 9_000_000) * 100 };
    files.set(k, f);
    return f;
  }

  // ---- tags (in-memory library)
  const fragsByFile = new Map<string, Fragment[]>();
  let tagCounts: TagCount[] | null = null;
  let tagRun = 0;
  // Search and links: fed by the same pass as the tags (one read per note), search usable a little later.
  const index = new MockIndex();
  const searchDelay = Number(params.get("searchdelay") ?? 900);
  let indexRoot = "";
  // Changes when a link changes or when the set of files changes (contract: `IndexReady.linksGeneration`).
  let linksGeneration = 0;
  const linkSigs = new Map<string, string>();
  const noteLinks = (rel: string, text: string) => {
    const sig = JSON.stringify(parseLinks(text));
    const k = rel.toLowerCase();
    if (linkSigs.get(k) !== sig) {
      linkSigs.set(k, sig);
      linksGeneration++;
    }
  };
  const indexInfo = (ms: number, extra: Record<string, number> = {}) => {
    let occurrences = 0;
    for (const list of fragsByFile.values()) occurrences += list.length;
    return { fromCache: false, files: index.size, tags: counts().length, occurrences, ...index.stats(), searchReady: index.searchReady, searchDocs: index.searchReady ? index.size : 0, ms, ...extra, linksGeneration, vault: indexRoot };
  };

  function counts(): TagCount[] {
    if (tagCounts) return tagCounts;
    const m = new Map<string, TagCount>();
    for (const list of fragsByFile.values()) {
      for (const f of list) {
        const parts = f.tag.split("/");
        for (let i = 1; i <= parts.length; i++) {
          const full = parts.slice(0, i).join("/");
          const k = full.toLowerCase();
          const c = m.get(k);
          if (c) c.count++;
          else m.set(k, { tag: full, count: 1 });
        }
      }
    }
    tagCounts = [...m.values()];
    return tagCounts;
  }

  async function runTagBuild(root: string) {
    const run = ++tagRun;
    const started = performance.now();
    fragsByFile.clear();
    tagCounts = null;
    control.tagsReady = false;
    control.searchReady = false;
    const tree = buildTree(root);
    const notes = tree.rels.filter((r) => /\.md$/i.test(r));
    indexRoot = root;
    index.reset(root, new FileIndex(tree.entries));
    linkSigs.clear();
    linksGeneration++;
    let done = 0;
    let occurrences = 0;
    while (done < notes.length) {
      const sliceEnd = performance.now() + 6;
      while (done < notes.length && performance.now() < sliceEnd) {
        const abs = joinAbs(root, notes[done]);
        const f = load(abs);
        if (f) {
          const fr = scanTags(abs, f.text);
          if (fr.length) fragsByFile.set(key(abs), fr);
          occurrences += fr.length;
          index.add(notes[done], f.text, fr.map((x) => x.tag));
          noteLinks(notes[done], f.text);
          // Generated notes are not kept in memory once scanned (10k notes would cost ~20 MB).
          if (!fixed[notes[done]] && !createdNotes.has(key(abs)) && samePath(root, ROOT)) files.delete(key(abs));
        }
        done++;
      }
      tagCounts = null;
      emit("tags-progress", { done, total: notes.length, vault: root });
      await new Promise((r) => setTimeout(r, 4));
      if (run !== tagRun) return;
    }
    control.tagsReady = true;
    const ms = Math.round(performance.now() - started);
    emit("tags-ready", { files: notes.length, tags: counts().length, occurrences, ms, fromCache: false, vault: root });
    emit("index-ready", indexInfo(ms));
    // The full-text index becomes available after tags and links.
    setTimeout(() => {
      if (run !== tagRun) return;
      index.searchReady = true;
      control.searchReady = true;
      emit("index-ready", indexInfo(Math.round(performance.now() - started)));
    }, searchDelay * delayFactor);
  }

  const control: MockControl = {
    root: ROOT,
    outside: OUTSIDE,
    bigPath: joinAbs(ROOT, BIG_REL),
    timings: [],
    saves: [],
    sessions: [],
    calls: [],
    genMs: {},
    tagsReady: false,
    searchReady: false,
    failSaves: [],
    saveDelayMs: 0,
    readDelayMs: 0,
    closeAcks: 0,
    quits: 0,
    closedVaults: [],
    savesAtQuit: null,
    indexReady: true,
    opDelayMs: 0,
    failCopyAfter: null,
    revealed: [],
    copied: [],
    moveWarnings: [],
    planTtlMs: 120_000,
    failApplyAfterMove: false,
    moveCalls: { plans: 0, applies: 0, undos: 0 },
    touch(path, text) {
      const back = deleted.delete(key(path));
      const f = load(path);
      if (!f) return;
      if (text != null) f.text = text;
      if (!back) f.mtimeMs = Math.max(Date.now(), f.mtimeMs + 1);
      emit("file-changed", { path, mtimeMs: f.mtimeMs });
    },
    remove(path) {
      const f = load(path);
      deleted.add(key(path));
      emit("file-changed", { path, mtimeMs: f?.mtimeMs ?? 0, deleted: true });
    },
    setFile(path, text, size) {
      deleted.delete(key(path));
      files.set(key(path), { text, mtimeMs: Math.max(Date.now(), baseMtime), size });
    },
    textOf(path) {
      return load(path)?.text ?? null;
    },
    allowOpened(path) {
      opened.add(key(path));
    },
    emit,
  };
  if (typeof window !== "undefined") window.rocksyMock = control;

  const defaultSession: Session = {
    activeVault: ROOT,
    tabs: [joinAbs(ROOT, BIG_REL), joinAbs(ROOT, "00__DEMO/Live Preview.md")],
    activeTab: joinAbs(ROOT, BIG_REL),
  };
  const open = params.get("open");
  if (open) {
    const abs = /^[a-zA-Z]:/.test(open) ? open : joinAbs(ROOT, open);
    defaultSession.tabs = [abs];
    defaultSession.activeTab = abs;
  }
  // Tabs of the restored session that had been opened explicitly stay so (kept by the backend across restarts).
  if (start !== "fresh" && start !== "novault") for (const t of defaultSession.tabs) if (!vaultOf(t)) opened.add(key(t));

  const fileContent = (path: string, f: MockFile): FileContent => ({ path, text: f.text, mtimeMs: f.mtimeMs, size: f.size ?? f.text.length, readOnly: !writable(path) });
  /** Same checks and errors as `read_file` (messages in the core's wording). */
  function readChecked(path: string): FileContent {
    if (isNetworkPath(path) && !canRead(path)) return fail("invalid", `network path refused: ${path}`, "network_path");
    if (!canRead(path)) return fail("invalid", `path not allowed (outside the registered vaults and the files opened by the user): ${path}`, "not_allowed");
    const f = load(path);
    if (!f) return fail("not_found", `${path} does not exist`);
    const size = f.size ?? f.text.length;
    if (size > MAX_READ_BYTES) return fail("invalid", `${path} is too large to open (${(size / 1048576).toFixed(1)} MiB, limit 50.0 MiB)`, "too_large");
    return fileContent(path, f);
  }

  // ---- file operations (docs/specs/tree-operations.md): same refusals, same order as the core

  /** A path the page sent, as the core accepts it: the vault root or a visible entry of the open vault. */
  function listed(path: string, writes: boolean): { root: string; rel: string; isDir: boolean; abs: string } {
    const refuse = (what: string) => fail("invalid", `${what}: ${path}`, "protected");
    const root = openRoot;
    if (root == null) return refuse("no vault is open");
    // The access policy: unlike `vaultOf`, it takes a vault root itself.
    if (!isVault(path) && !(writes ? canWrite(path) : canRead(path))) return refuse("path not allowed");
    if (!control.indexReady) return fail("conflict", `the files of ${root} are not listed yet`, "index_not_ready");
    const slashed = path.replace(/\\/g, "/");
    const base = root.replace(/\\/g, "/");
    if (slashed.slice(0, base.length).toLowerCase() !== base.toLowerCase()) return refuse("outside the open vault");
    const rest = slashed.slice(base.length);
    if (rest === "") return { root, rel: "", isDir: true, abs: root };
    if (!rest.startsWith("/") || rest === "/") return refuse("outside the open vault");
    const rel = rest.slice(1);
    for (const part of rel.split("/")) {
      const short = part.replace(/[. ]+$/, "");
      if (!short || short.startsWith(".") || short !== part || part.includes(":")) return refuse("hidden entry or malformed path");
    }
    const entry = buildTree(root).entries.find((e) => e.path === rel);
    if (!entry || unlisted.has(key(joinAbs(root, rel)))) return refuse("not an entry of the vault tree");
    const abs = joinAbs(root, rel);
    const parts = rel.split("/");
    for (let i = 1; i <= parts.length; i++)
      if (deleted.has(key(joinAbs(root, parts.slice(0, i).join("/"))))) return fail("not_found", `no longer there: ${abs}`);
    return { root, rel, isDir: entry.isDir, abs };
  }

  async function create(parent: string, name: string, kind: EntryKind): Promise<CreatedEntry> {
    if (operationRunning) return fail("conflict", "another file operation is running", "busy");
    operationRunning = true;
    try {
      await sleep(5);
      if (control.opDelayMs) await new Promise((r) => setTimeout(r, control.opDelayMs));
      const dir = listed(parent, true);
      if (journal && samePath(journal.root, dir.root) && journal.info.state === "interrupted") return fail("conflict", "the last rename or move was interrupted", "busy");
      if (!dir.isDir) return fail("invalid", `not a folder: ${parent}`, "invalid_target");
      const reason = validateName(name, kind);
      if (reason) return fail("invalid", `invalid name (${reason}): ${name}`, "invalid_name");
      const leaf = kind === "file" ? `${name}.md` : name;
      const rel = dir.rel ? `${dir.rel}/${leaf}` : leaf;
      const abs = joinAbs(dir.root, rel);
      if (abs.length > MAX_PATH_UNITS) return fail("invalid", `invalid name (path_too_long): ${abs}`, "invalid_name");
      const tree = buildTree(dir.root);
      const wanted = rel.toLowerCase();
      if (tree.entries.some((e) => e.path.toLowerCase() === wanted && !deleted.has(key(joinAbs(dir.root, e.path)))))
        return fail("conflict", `an entry already exists: ${abs}`, "exists");
      addEntry(dir.root, tree, { path: rel, isDir: kind === "folder" });
      return { path: abs };
    } finally {
      operationRunning = false;
    }
  }

  /** The new entry on "disk", then what the listing that follows tells the page. */
  function addEntry(root: string, tree: MockTree, entry: TreeEntry) {
    addEntries(root, tree, [{ entry, file: entry.isDir ? undefined : { text: "", mtimeMs: Math.max(Date.now(), baseMtime) } }]);
  }

  /** As `addEntry` for several entries, served by one listing; `file` is the content of a file. */
  function addEntries(root: string, tree: MockTree, added: { entry: TreeEntry; file?: MockFile }[]) {
    const notes: { rel: string; text: string; tags: string[] }[] = [];
    const fresh: string[] = [];
    for (const { entry, file } of added) {
      const abs = joinAbs(root, entry.path);
      const gone = deleted.delete(key(abs));
      const others = gone ? tree.entries.filter((e) => e.path.toLowerCase() !== entry.path.toLowerCase()) : tree.entries;
      tree.entries = sortEntries([...others, entry]);
      if (file) {
        tree.rels.push(entry.path);
        tree.byRel.set(entry.path.toLowerCase(), entry);
        createdNotes.add(key(abs));
        files.set(key(abs), file);
        if (/\.(md|markdown)$/i.test(entry.path)) {
          const found = scanTags(abs, file.text);
          if (found.length) fragsByFile.set(key(abs), found);
          notes.push({ rel: entry.path, text: file.text, tags: found.map((x) => x.tag) });
        }
      }
      unlisted.add(key(abs));
      fresh.push(key(abs));
    }
    setTimeout(() => {
      for (const k of fresh) unlisted.delete(k);
      emit("tree-updated", { root, fromSnapshot: false, entries: tree.entries });
      if (!notes.length || !samePath(root, indexRoot)) return;
      index.setFiles(new FileIndex(tree.entries));
      for (const n of notes) {
        index.add(n.rel, n.text, n.tags);
        if (n.text) noteLinks(n.rel, n.text);
      }
      tagCounts = null;
      linksGeneration++;
      if (control.tagsReady) {
        let occurrences = 0;
        for (const list of fragsByFile.values()) occurrences += list.length;
        emit("tags-ready", { files: index.size, tags: counts().length, occurrences, ms: 0, fromCache: false, reread: notes.length, removed: 0, vault: root });
        emit("index-ready", indexInfo(0, { reread: notes.length, removed: 0 }));
      }
    }, 20 * delayFactor);
  }

  // ---- copy and duplicate (docs/specs/tree-operations.md, I): same refusals, same order as the core

  async function copyEntry(source: string, destParent: string, name: string): Promise<CopyResult> {
    if (operationRunning) return fail("conflict", "another file operation is running", "busy");
    operationRunning = true;
    try {
      await sleep(5);
      if (control.opDelayMs) await new Promise((r) => setTimeout(r, control.opDelayMs));
      if (journal && openRoot != null && samePath(journal.root, openRoot) && journal.info.state === "interrupted") return fail("conflict", "the last rename or move was interrupted", "busy");
      const dir = listed(destParent, true);
      const src = listed(source, false);
      if (!src.rel) return fail("invalid", `the vault root cannot be copied: ${source}`, "protected");
      if (!dir.isDir) return fail("invalid", `not a folder: ${destParent}`, "invalid_target");
      const from = src.rel.toLowerCase();
      const into = dir.rel.toLowerCase();
      if (into === from || into.startsWith(from + "/")) return fail("invalid", `the destination is the source or inside it: ${destParent}`, "invalid_target");
      const extension = src.isDir ? "" : extensionOf(basename(src.rel));
      if (!src.isDir && extensionOf(name) !== extension) return fail("invalid", `the extension would change: ${name}`, "invalid_name");
      // The stem follows the rules, and so does the whole name.
      const stem = name.slice(0, name.length - (src.isDir ? 0 : extensionOf(name).length));
      const reason = validateName(stem, "folder") ?? validateName(name, "folder");
      if (reason) return fail("invalid", `invalid name (${reason}): ${name}`, "invalid_name");
      const top = dir.rel ? `${dir.rel}/${name}` : name;
      const tree = buildTree(dir.root);
      const present = tree.entries.filter((e) => !deleted.has(key(joinAbs(dir.root, e.path))));
      // A folder comes before what it holds (shorter path first).
      const content = present
        .filter((e) => e.path === src.rel || e.path.startsWith(src.rel + "/"))
        .sort((a, b) => a.path.length - b.path.length);
      const copies = content.map((e) => ({ from: joinAbs(dir.root, e.path), entry: { path: top + e.path.slice(src.rel.length), isDir: e.isDir } }));
      if (copies.some((c) => joinAbs(dir.root, c.entry.path).length > MAX_PATH_UNITS)) return fail("invalid", `invalid name (path_too_long): ${name}`, "invalid_name");
      if (present.some((e) => e.path.toLowerCase() === top.toLowerCase())) return fail("conflict", `an entry already exists: ${joinAbs(dir.root, top)}`, "exists");
      if (copies.length > 10_000) return fail("invalid", "too much to copy", "too_many");
      let count = copies.length;
      let error: ApiError | undefined;
      if (control.failCopyAfter != null && control.failCopyAfter < copies.length) {
        count = control.failCopyAfter;
        error = { kind: "io", message: "cannot copy a file (injected)" };
        control.failCopyAfter = null;
        if (!count) return fail(error.kind, error.message);
      }
      const made = copies.slice(0, count);
      addEntries(
        dir.root,
        tree,
        made.map(({ from, entry }) => {
          if (entry.isDir) return { entry };
          const original = load(from);
          const image = images.get(key(from));
          if (image) images.set(key(joinAbs(dir.root, entry.path)), image);
          return { entry, file: { text: original?.text ?? "", size: original?.size, mtimeMs: Math.max(Date.now(), baseMtime) } };
        }),
      );
      const folders = made.filter((c) => c.entry.isDir).length;
      return { path: joinAbs(dir.root, top), files: made.length - folders, folders, skipped: 0, complete: !error, ...(error ? { error } : {}) };
    } finally {
      operationRunning = false;
    }
  }

  // ---- rename and move (docs/specs/link-update.md, G): same refusals as the core, wikilinks rewritten by name or path

  interface MockEdit {
    /** Absolute path of the note before the move. */
    abs: string;
    before: string;
    after: string;
  }
  interface MockPlan {
    info: MovePlan;
    root: string;
    fromRel: string;
    toRel: string;
    created: number;
    edits: MockEdit[];
  }
  interface MockJournal {
    info: FileOpJournal;
    root: string;
    fromRel: string;
    toRel: string;
    /** Notes rewritten, at their path after the move. */
    edits: MockEdit[];
  }
  let kept: MockPlan | null = null;
  let journal: MockJournal | null = null;
  let planSeq = 0;
  /** Paths moved away in the last 60 s: `save_file` refuses them while they do not exist. */
  const tombstones = new Map<string, number>();
  /** False between a move and the listing that follows: the index is not reconciled (the synced mark of the app). */
  let movesSynced = true;

  const moveRel = (p: string, fromRel: string, toRel: string): string | null =>
    p === fromRel ? toRel : p.startsWith(fromRel + "/") ? toRel + p.slice(fromRel.length) : null;
  const relOf = (root: string, abs: string) => toRel(root, abs) ?? "";
  const stemOf = (rel: string) => basename(rel).replace(/\.md$/i, "");

  /** The new text of `abs` with the targets of the wikilinks at `refs` replaced; markdown links are counted, not rewritten. */
  function rewriteNote(text: string, refs: { line: number; col: number; target: (old: string) => string | null }[]): { text: string; links: number } {
    const parts = text.split(/(\r?\n)/);
    let links = 0;
    const byLine = new Map<number, typeof refs>();
    for (const r of refs) byLine.set(r.line, [...(byLine.get(r.line) ?? []), r]);
    for (const [line, list] of byLine) {
      let lineText = parts[2 * line] ?? "";
      for (const r of list.sort((a, b) => b.col - a.col)) {
        const m = /^!?\[\[([^\]|#\n]+)/.exec(lineText.slice(r.col));
        if (!m) continue;
        const old = m[1];
        const next = r.target(old);
        if (next == null || next === old) continue;
        const start = r.col + m[0].length - old.length;
        lineText = lineText.slice(0, start) + next + lineText.slice(start + old.length);
        links++;
      }
      parts[2 * line] = lineText;
    }
    return { text: parts.join(""), links };
  }

  /** Moves the entries of the tree (and their content) from `fromRel` to `toRel`; returns the moved files [old, new]. */
  function moveEntries(root: string, tree: MockTree, fromRel: string, toRel: string): [string, string][] {
    const pairs: [string, string][] = [];
    tree.entries = sortEntries(
      tree.entries.map((e) => {
        const next = moveRel(e.path, fromRel, toRel);
        if (next == null) return e;
        if (!e.isDir) {
          const from = joinAbs(root, e.path);
          const to = joinAbs(root, next);
          const f = load(from);
          if (f) files.set(key(to), f);
          files.delete(key(from));
          createdNotes.add(key(to));
          deleted.delete(key(to));
          const img = images.get(key(from));
          if (img) images.set(key(to), img);
          const frags = fragsByFile.get(key(from));
          fragsByFile.delete(key(from));
          if (frags) fragsByFile.set(key(to), scanTags(to, f?.text ?? ""));
          pairs.push([from, to]);
        }
        return { path: next, isDir: e.isDir };
      }),
    );
    tree.rels = tree.rels.map((r) => moveRel(r, fromRel, toRel) ?? r);
    tree.byRel = new Map();
    for (const e of tree.entries) if (!e.isDir) tree.byRel.set(e.path.toLowerCase(), e);
    const now = Date.now();
    for (const [from] of pairs) tombstones.set(key(from), now);
    tagCounts = null;
    return pairs;
  }

  /** What the listing that follows a move tells the page: until then the new paths are unknown to the guards and plans wait. */
  function afterMove(root: string, tree: MockTree, pairs: [string, string][]) {
    movesSynced = false;
    const fresh = pairs.map(([, to]) => key(to));
    for (const k of fresh) unlisted.add(k);
    setTimeout(() => {
      for (const k of fresh) unlisted.delete(k);
      emit("tree-updated", { root, fromSnapshot: false, entries: tree.entries });
      if (samePath(root, indexRoot)) {
        index.setFiles(new FileIndex(tree.entries));
        for (const [from, to] of pairs) {
          if (!/\.md$/i.test(to)) continue;
          index.remove(relOf(root, from));
          const f = load(to);
          if (f) index.add(relOf(root, to), f.text, scanTags(to, f.text).map((x) => x.tag));
        }
        linksGeneration++;
        emit("index-ready", indexInfo(0, { reread: pairs.length, removed: 0 }));
      }
      movesSynced = true;
    }, 20 * delayFactor);
  }

  async function planMove(source: string, destParent: string, name: string): Promise<MovePlan> {
    kept = null;
    if (operationRunning) return fail("conflict", "another file operation is running", "busy");
    operationRunning = true;
    try {
      await sleep(5);
      if (control.opDelayMs) await new Promise((r) => setTimeout(r, control.opDelayMs));
      const src = listed(source, true);
      const dir = listed(destParent, true);
      if (journal && samePath(journal.root, src.root) && journal.info.state === "interrupted") return fail("conflict", "the last rename or move was interrupted", "busy");
      if (!src.rel) return fail("invalid", `the vault root cannot be moved: ${source}`, "protected");
      if (!dir.isDir) return fail("invalid", `not a folder: ${destParent}`, "invalid_target");
      if (!movesSynced) return fail("conflict", "the index is not reconciled with the files of the vault yet", "index_not_ready");
      if (dir.rel === src.rel || dir.rel.startsWith(src.rel + "/")) return fail("invalid", `the destination is inside the source: ${destParent}`, "invalid_target");
      const oldName = basename(src.rel);
      if (!src.isDir && extensionOf(name) !== extensionOf(oldName)) return fail("invalid", `the extension would change: ${name}`, "invalid_name");
      const typed = src.isDir ? name : name.slice(0, name.length - extensionOf(name).length);
      const reason = validateName(typed, src.isDir ? "folder" : "file");
      if (reason) return fail("invalid", `invalid name (${reason}): ${name}`, "invalid_name");
      const toRelPath = dir.rel ? `${dir.rel}/${name}` : name;
      if (toRelPath === src.rel) return fail("invalid", "nothing would change", "invalid_target");
      const caseOnly = toRelPath.toLowerCase() === src.rel.toLowerCase();
      const tree = buildTree(src.root);
      if (!caseOnly && tree.entries.some((e) => e.path.toLowerCase() === toRelPath.toLowerCase())) return fail("conflict", `an entry already exists: ${joinAbs(src.root, toRelPath)}`, "exists");
      const moved = tree.entries.filter((e) => moveRel(e.path, src.rel, toRelPath) != null);
      let longest = 0;
      for (const e of moved) longest = Math.max(longest, joinAbs(src.root, moveRel(e.path, src.rel, toRelPath)!).length);
      if (longest > MAX_PATH_UNITS) return fail("invalid", `invalid name (path_too_long): ${name}`, "invalid_name");
      const movedFiles = moved.filter((e) => !e.isDir);
      if (movedFiles.length > 10_000) return fail("invalid", "too many files", "too_many");
      // Links to the moved notes, by source note.
      const bySource = new Map<string, { line: number; col: number; target: (old: string) => string | null }[]>();
      const warnings: MoveWarning[] = [];
      const markdown = new Map<string, number>();
      if (!caseOnly && samePath(src.root, indexRoot)) {
        for (const e of movedFiles) {
          const next = moveRel(e.path, src.rel, toRelPath)!;
          for (const ref of index.backlinks(e.path)) {
            const line = (control.textOf(ref.path) ?? "").split(/\r?\n/)[ref.line] ?? "";
            if (!/^!?\[\[/.test(line.slice(ref.col))) {
              markdown.set(ref.path, (markdown.get(ref.path) ?? 0) + 1);
              continue;
            }
            const target = (old: string) => {
              const ext = /\.md$/i.test(old) ? old.slice(-3) : "";
              const bare = stemOf(next) + ext;
              const full = next.replace(/\.md$/i, "") + ext;
              return old.includes("/") ? full : bare;
            };
            bySource.set(ref.path, [...(bySource.get(ref.path) ?? []), { line: ref.line, col: ref.col, target }]);
          }
        }
      }
      for (const [path, count] of markdown) warnings.push({ kind: "not_rewritable", path, count });
      const edits: MockEdit[] = [];
      let rewritten = 0;
      for (const [abs, refs] of bySource) {
        const before = control.textOf(abs) ?? "";
        const r = rewriteNote(before, refs);
        if (!r.links) continue;
        edits.push({ abs, before, after: r.text });
        rewritten += r.links;
      }
      warnings.push(...control.moveWarnings);
      const touched = movedFiles.map((e) => joinAbs(src.root, e.path));
      for (const e of edits) if (!touched.some((t) => samePath(t, e.abs))) touched.push(e.abs);
      const info: MovePlan = {
        planId: `mock-plan-${++planSeq}`,
        source: src.abs,
        dest: joinAbs(src.root, toRelPath),
        isDir: src.isDir,
        movedFiles: movedFiles.length,
        editedNotes: edits.length,
        rewrittenLinks: rewritten,
        touched,
        warnings: warnings.slice(0, 200),
      };
      control.moveCalls.plans++;
      kept = { info, root: src.root, fromRel: src.rel, toRel: toRelPath, created: Date.now(), edits };
      return { ...info, touched: [...touched], warnings: [...info.warnings] };
    } finally {
      operationRunning = false;
    }
  }

  async function applyPlan(planId: string): Promise<ApplyResult> {
    const plan = kept;
    kept = null;
    if (operationRunning) return fail("conflict", "another file operation is running", "busy");
    if (!plan || plan.info.planId !== planId || Date.now() - plan.created >= control.planTtlMs) return fail("conflict", "no such plan: it expired, was replaced or was already applied", "plan_stale");
    operationRunning = true;
    try {
      await sleep(5);
      if (control.opDelayMs) await new Promise((r) => setTimeout(r, control.opDelayMs));
      const root = plan.root;
      if (openRoot == null || !samePath(openRoot, root)) return fail("conflict", "the plan is for another vault", "plan_stale");
      if (journal && samePath(journal.root, root) && journal.info.state === "interrupted") return fail("conflict", "the last rename or move was interrupted", "busy");
      if (!movesSynced) return fail("conflict", "the index is not reconciled with the files of the vault yet", "index_not_ready");
      const tree = buildTree(root);
      const caseOnly = plan.toRel.toLowerCase() === plan.fromRel.toLowerCase();
      if (!tree.entries.some((e) => e.path === plan.fromRel)) return fail("conflict", "the source changed since the plan", "plan_stale");
      if (!caseOnly && tree.entries.some((e) => e.path.toLowerCase() === plan.toRel.toLowerCase())) return fail("conflict", `an entry already exists: ${plan.info.dest}`, "exists");
      const ready = plan.edits.filter((e) => control.textOf(e.abs) === e.before);
      journal = {
        info: { id: plan.info.planId, state: "interrupted", phase: "apply", source: plan.info.source, dest: plan.info.dest, createdMs: plan.created, edits: ready.length, canUndo: true },
        root,
        fromRel: plan.fromRel,
        toRel: plan.toRel,
        edits: [],
      };
      const pairs = moveEntries(root, tree, plan.fromRel, plan.toRel);
      control.moveCalls.applies++;
      if (control.failApplyAfterMove) {
        control.failApplyAfterMove = false;
        afterMove(root, tree, pairs);
        return fail("io", "injected failure right after the move");
      }
      const edited: string[] = [];
      const skipped: SkippedFile[] = [];
      const after = (abs: string) => {
        const next = moveRel(relOf(root, abs), plan.fromRel, plan.toRel);
        return next == null ? abs : joinAbs(root, next);
      };
      for (const e of plan.edits) {
        const path = after(e.abs);
        const f = load(path);
        if (!ready.includes(e) || !f || f.text !== e.before) {
          skipped.push({ path, reason: "changed" });
          continue;
        }
        f.text = e.after;
        f.size = undefined;
        f.mtimeMs = Math.max(Date.now(), f.mtimeMs + 1);
        const rel = relOf(root, path);
        if (samePath(root, indexRoot)) {
          index.add(rel, e.after, scanTags(path, e.after).map((x) => x.tag));
          noteLinks(rel, e.after);
        }
        journal.edits.push({ abs: path, before: e.before, after: e.after });
        edited.push(path);
      }
      journal.info.state = skipped.length ? "done_with_issues" : "done";
      afterMove(root, tree, pairs);
      return { moved: true, source: plan.info.source, dest: plan.info.dest, edited, skipped };
    } finally {
      operationRunning = false;
    }
  }

  async function undoFileOp(vault: string): Promise<ApplyResult> {
    if (operationRunning) return fail("conflict", "another file operation is running", "busy");
    operationRunning = true;
    try {
      await sleep(5);
      if (control.opDelayMs) await new Promise((r) => setTimeout(r, control.opDelayMs));
      if (openRoot == null || !samePath(vault, openRoot)) return fail("invalid", `not the open vault: ${vault}`, "protected");
      const j = journal && samePath(journal.root, vault) ? journal : null;
      if (!j) return fail("not_found", "no rename or move to undo");
      if (j.info.state === "undone") return fail("not_found", "the last rename or move is already undone");
      const root = j.root;
      const tree = buildTree(root);
      const caseOnly = j.toRel.toLowerCase() === j.fromRel.toLowerCase();
      const atDest = tree.entries.some((e) => e.path === j.toRel);
      const atSource = tree.entries.some((e) => e.path === j.fromRel);
      if (atDest && !caseOnly && tree.entries.some((e) => e.path.toLowerCase() === j.fromRel.toLowerCase())) return fail("conflict", `the way back is taken: ${j.info.source}`, "exists");
      if (!atDest && !atSource) return fail("io", `cannot tell where the item is: ${j.info.source} or ${j.info.dest}`);
      const back = (abs: string) => {
        const next = moveRel(relOf(root, abs), j.toRel, j.fromRel);
        return next == null ? abs : joinAbs(root, next);
      };
      const edited: string[] = [];
      const skipped: SkippedFile[] = [];
      for (const e of [...j.edits].reverse()) {
        const f = load(e.abs);
        if (f && f.text === e.after) {
          f.text = e.before;
          f.size = undefined;
          f.mtimeMs = Math.max(Date.now(), f.mtimeMs + 1);
          edited.push(back(e.abs));
        } else if (!f || f.text !== e.before) skipped.push({ path: back(e.abs), reason: "changed" });
      }
      let pairs: [string, string][] = [];
      if (atDest) pairs = moveEntries(root, tree, j.toRel, j.fromRel);
      for (const path of edited) {
        const f = load(path);
        const rel = relOf(root, path);
        if (f && samePath(root, indexRoot)) {
          index.add(rel, f.text, scanTags(path, f.text).map((x) => x.tag));
          noteLinks(rel, f.text);
        }
      }
      j.info = { ...j.info, state: "undone", phase: "undo", canUndo: false };
      control.moveCalls.undos++;
      afterMove(root, tree, pairs);
      return { moved: atDest, source: j.info.dest, dest: j.info.source, edited, skipped };
    } finally {
      operationRunning = false;
    }
  }

  const backend: Backend = {
    kind: "mock",
    async startupInfo() {
      control.calls.push("startup_info");
      await sleep(2);
      const session = start === "fresh" || start === "novault" ? null : defaultSession;
      const argFiles = start === "arg" ? [OUTSIDE] : [];
      // The note the UI will open first, read while the WebView starts (null when it cannot be read).
      const firstPath = argFiles[0] ?? session?.activeTab ?? null;
      let firstFile: FileContent | null = null;
      if (firstPath && params.get("firstfile") !== "0") {
        try {
          firstFile = readChecked(firstPath);
        } catch {
          firstFile = null;
        }
      }
      return {
        argFiles,
        vaults,
        session,
        dataDir: "C:\\Users\\demo\\AppData\\Roaming\\Rocksy",
        version: "0.3.0-mock",
        processStartMs: t0,
        firstFile,
      };
    },
    async readFile(path): Promise<FileContent> {
      control.calls.push("read_file");
      const fc = readChecked(path);
      await sleep(3 + fc.text.length / 60_000);
      if (control.readDelayMs) await new Promise((r) => setTimeout(r, control.readDelayMs));
      // The content is read at the end of the delay, as a slow disk would return it.
      return readChecked(path);
    },
    async saveFile(path, text, expectedMtimeMs) {
      control.calls.push("save_file");
      savesStarted++;
      await sleep(12);
      if (control.saveDelayMs) await new Promise((r) => setTimeout(r, control.saveDelayMs));
      if (isNetworkPath(path) && !canWrite(path)) return fail("invalid", `network path refused: ${path}`, "network_path");
      if (!canWrite(path)) return fail("invalid", `writing not allowed (outside the registered vaults and the files opened by the user): ${path}`, "not_allowed");
      if (/[\\/]\.obsidian[\\/]/i.test(path)) return fail("invalid", `writing inside .obsidian is not allowed: ${path}`, "read_only");
      if (dotEntryInVault(path)) return fail("invalid", `writing inside a dot entry of a vault is not allowed: ${path}`, "read_only");
      if (!isMarkdownPath(path)) return fail("invalid", `only .md and .markdown files can be saved, other files are read-only: ${path}`, "read_only");
      // A path moved away by a rename or move less than 60 s ago is not recreated, forced save or not.
      const moved = tombstones.get(key(path));
      if (moved != null && Date.now() - moved < 60_000 && !load(path)) return fail("conflict", `${path} was moved away or trashed by Rocksy`, "gone");
      const injected = control.failSaves.shift();
      if (injected) return fail(injected.kind, injected.message, injected.code);
      let f = load(path);
      if (!f && expectedMtimeMs != null) return fail("conflict", `${path} no longer exists on disk`, "gone");
      if (f && expectedMtimeMs != null && f.mtimeMs !== expectedMtimeMs) return fail("conflict", `${path} changed on disk (expected mtime ${expectedMtimeMs}, found ${f.mtimeMs})`);
      if (!f) {
        f = { text, mtimeMs: 0 };
        deleted.delete(key(path));
        files.set(key(path), f);
      }
      f.text = text;
      f.size = undefined;
      f.mtimeMs = Math.max(Date.now(), f.mtimeMs + 1);
      control.saves.push({ path, size: text.length, expectedMtimeMs });
      if (fragsByFile.size && vaultOf(path)) {
        const fr = scanTags(path, text);
        const rel = indexRoot ? toRel(indexRoot, path) : null;
        if (rel != null) {
          index.add(rel, text, fr.map((x) => x.tag));
          const before = linksGeneration;
          noteLinks(rel, text);
          // As the app: an `index-ready` follows a save only when it changed the links of the vault.
          if (linksGeneration !== before) setTimeout(() => emit("index-ready", indexInfo(0)), 30);
        }
        fragsByFile.set(key(path), fr);
        tagCounts = null;
      }
      return { mtimeMs: f.mtimeMs, size: text.length };
    },
    async createNote(parent, name) {
      control.calls.push("create_note");
      return create(parent, name, "file");
    },
    async createFolder(parent, name) {
      control.calls.push("create_folder");
      return create(parent, name, "folder");
    },
    async revealPath(path) {
      control.calls.push("reveal_path");
      await sleep(2);
      control.revealed.push(listed(path, false).abs);
    },
    async copyPath(path, relative) {
      control.calls.push("copy_path");
      await sleep(2);
      const entry = listed(path, false);
      if (relative && !entry.rel) return fail("invalid", "the vault root has no relative path", "invalid_target");
      control.copied.push(relative ? entry.rel : entry.abs);
    },
    async copyEntry(source, destParent, name) {
      control.calls.push("copy_entry");
      return copyEntry(source, destParent, name);
    },
    async planMove(source, destParent, name) {
      control.calls.push("plan_move");
      return planMove(source, destParent, name);
    },
    async applyPlan(planId) {
      control.calls.push("apply_plan");
      return applyPlan(planId);
    },
    async fileOpJournal(vault) {
      control.calls.push("file_op_journal");
      await sleep(2);
      if (openRoot == null || !samePath(vault, openRoot)) return fail("invalid", `not the open vault: ${vault}`, "not_allowed");
      return journal && samePath(journal.root, vault) ? { ...journal.info } : null;
    },
    async undoFileOp(vault) {
      control.calls.push("undo_file_op");
      return undoFileOp(vault);
    },
    async dismissFileOp(vault) {
      control.calls.push("dismiss_file_op");
      if (operationRunning) return fail("conflict", "another file operation is running", "busy");
      await sleep(2);
      if (openRoot == null || !samePath(vault, openRoot)) return fail("invalid", `not the open vault: ${vault}`, "protected");
      if (journal && samePath(journal.root, vault)) journal = null;
    },
    async listVaults() {
      return vaults;
    },
    async addVault(path) {
      control.calls.push("add_vault");
      await sleep(5);
      // As the app: only a folder returned by the folder dialog during this session (or an already registered vault).
      if (!pickedFolders.has(key(path)) && !vaults.some((v) => samePath(v.path, path)))
        return fail("invalid", `not a folder chosen in the folder dialog during this session: ${path}`, "not_allowed");
      if (!vaults.some((v) => samePath(v.path, path))) vaults = [...vaults, { path, name: basename(path) }];
      return vaults;
    },
    async removeVault(path) {
      control.calls.push("remove_vault");
      vaults = vaults.filter((v) => !samePath(v.path, path));
      if (openRoot != null && samePath(path, openRoot)) openRoot = null;
      return vaults;
    },
    async closeVault(path) {
      control.calls.push("close_vault");
      control.closedVaults.push(path);
      if (openRoot != null && samePath(path, openRoot)) {
        openRoot = null;
        kept = null;
      }
      if (samePath(path, indexRoot)) {
        // Stops the index pass of that vault: no more events about it.
        tagRun++;
        indexRoot = "";
      }
    },
    async closeAck() {
      control.calls.push("close_ack");
      control.closeAcks++;
    },
    async quit() {
      control.calls.push("quit");
      control.quits++;
      control.savesAtQuit = [control.saves.length, savesStarted];
    },
    async openVault(path): Promise<Tree> {
      control.calls.push("open_vault");
      if (!isVault(path)) return fail("invalid", `not a registered vault: ${path}`);
      const tree = buildTree(path);
      await sleep(25 + tree.entries.length / 1500);
      // The answer comes from a snapshot: nothing to operate on until the listing below.
      openRoot = path;
      kept = null;
      control.indexReady = false;
      setTimeout(() => {
        // Background reconciliation: one file appeared since the snapshot.
        const extra: TreeEntry = { path: "00__DEMO/Ajoutée par la réconciliation.md", isDir: false };
        const entries = samePath(path, ROOT) ? [...tree.entries, extra] : tree.entries;
        if (samePath(path, ROOT) && !tree.rels.includes(extra.path)) {
          tree.rels.push(extra.path);
          tree.entries = entries;
          tree.byRel.set(extra.path.toLowerCase(), extra);
        }
        if (openRoot === path) control.indexReady = true;
        emit("tree-updated", { root: path, fromSnapshot: false, entries });
        if (samePath(path, indexRoot)) {
          index.setFiles(new FileIndex(entries));
          linksGeneration++;
        }
      }, 700 * delayFactor);
      return { root: path, fromSnapshot: true, entries: tree.entries };
    },
    async buildTags(vaultPath) {
      control.calls.push("build_tags");
      if (!isVault(vaultPath)) return fail("invalid", `not a registered vault: ${vaultPath}`);
      void runTagBuild(vaultPath);
    },
    async tagsList(query) {
      control.calls.push("tags_list");
      // Same rule as the core: case-insensitive substring; tags starting with the query, then tags with a level
      // starting with it, then the other matches; inside each group by decreasing count, then alphabetically.
      const q = query.trim().replace(/^#+/, "").toLowerCase();
      const ranked: { rank: number; key: string; t: TagCount }[] = [];
      for (const t of counts()) {
        const k = t.tag.toLowerCase();
        let rank = 0;
        if (q && !k.startsWith(q)) {
          const first = k.indexOf(q);
          if (first < 0) continue;
          rank = 2;
          for (let p = first; p >= 0; p = k.indexOf(q, p + q.length)) if (k[p - 1] === "/") rank = 1;
        }
        ranked.push({ rank, key: k, t });
      }
      ranked.sort((a, b) => a.rank - b.rank || b.t.count - a.t.count || (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
      return ranked.map((r) => ({ tag: r.t.tag, count: r.t.count }));
    },
    async tagFragments(tag, limit = 200) {
      limit = Math.min(limit, MAX_RESULTS);
      const t = tag.toLowerCase();
      const out: Fragment[] = [];
      for (const list of fragsByFile.values()) {
        for (const f of list) {
          const ft = f.tag.toLowerCase();
          if (ft === t || ft.startsWith(t + "/")) {
            out.push(f);
            if (out.length >= limit) return out;
          }
        }
      }
      return out;
    },
    async search(query, limit) {
      control.calls.push("search");
      await sleep(2);
      return index.search(query, limit == null ? undefined : Math.min(limit, MAX_RESULTS));
    },
    async backlinks(path) {
      control.calls.push("backlinks");
      await sleep(2);
      const rel = indexRoot ? toRel(indexRoot, path) : null;
      return rel == null ? [] : index.backlinks(rel);
    },
    async outgoingLinks(path) {
      control.calls.push("outgoing_links");
      await sleep(2);
      const rel = indexRoot ? toRel(indexRoot, path) : null;
      return rel == null ? [] : index.outgoing(rel);
    },
    async unresolvedLinks(limit) {
      control.calls.push("unresolved_links");
      await sleep(2);
      return index.unresolved(limit == null ? undefined : Math.min(limit, MAX_RESULTS));
    },
    async fileTags(path, text) {
      control.calls.push("file_tags");
      return scanTags(path, text);
    },
    async setSession(session) {
      // Tabs the page may not read and an unregistered vault are dropped silently.
      const tabs = session.tabs.filter((t) => canRead(t));
      control.sessions.push({
        activeVault: session.activeVault && isVault(session.activeVault) ? session.activeVault : null,
        tabs,
        activeTab: session.activeTab && tabs.includes(session.activeTab) ? session.activeTab : null,
      });
    },
    async pickFolder() {
      control.calls.push("pick_folder");
      await sleep(20);
      pickedFolders.add(key(ROOT2));
      return ROOT2;
    },
    async pickFile() {
      control.calls.push("pick_file");
      await sleep(20);
      opened.add(key(OUTSIDE));
      return OUTSIDE;
    },
    async logTiming(name, ms) {
      control.timings.push({ name, ms });
    },
    async openExternal(url) {
      control.calls.push("open_external");
      if (!/^(https?:|mailto:)/i.test(url)) return fail("invalid", `Lien refusé : ${url}`);
      // Browser mode: let the browser open it.
      window.open(url, "_blank", "noopener");
    },
    on(event, cb) {
      let set = listeners.get(event);
      if (!set) listeners.set(event, (set = new Set()));
      set.add(cb as (p: unknown) => void);
      return () => set!.delete(cb as (p: unknown) => void);
    },
    assetUrl(absPath) {
      return images.get(key(absPath)) ?? (/croquis|capture|schema|photo|export/i.test(absPath) ? svgImage(basename(absPath), 520, 260, hash(absPath) % 360) : "data:image/png;base64,AAAA");
    },
    onFileDrop(cb) {
      const over = (e: DragEvent) => e.preventDefault();
      const drop = (e: DragEvent) => {
        e.preventDefault();
        const list = [...(e.dataTransfer?.files ?? [])].filter((f) => /\.(md|markdown|txt)$/i.test(f.name));
        Promise.all(
          list.map(async (f) => {
            const abs = "C:\\Depot\\" + f.name;
            files.set(key(abs), { text: await f.text(), mtimeMs: f.lastModified || Date.now() });
            opened.add(key(abs));
            return abs;
          }),
        ).then((paths) => paths.length && cb(paths));
      };
      window.addEventListener("dragover", over);
      window.addEventListener("drop", drop);
      return () => {
        window.removeEventListener("dragover", over);
        window.removeEventListener("drop", drop);
      };
    },
  };
  return { backend, control };
}
