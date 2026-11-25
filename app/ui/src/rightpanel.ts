// Right panel: outline, properties, tags, links and file information of the active document
// (docs/specs/right-panel.md). Lazy chunk: loaded the first time the panel is shown, after the editor is usable.
import type { ChangeDesc, EditorState } from "@codemirror/state";
import type { App } from "./app";
import { type Body, PanelController, type PanelDoc, type PanelView, parserEnv, type Section, type SectionId, SECTIONS } from "./rightpanelmodel";
import { linksCountHtml, linksHtml, onLinkClick } from "./linkspanel";
import { lpConfig } from "./editor/livepreview";
import { revealLines } from "./editor/editor";
import { escapeHtml } from "./excerpt";
import { iconSvg } from "./icons";
import { formatDate, formatNumber, t, tn, type TextKey } from "./i18n";
import { shortcutText } from "./shortcuts";
import type { Property } from "./noteinfo";

const tx = (key: TextKey, args?: Record<string, string>) => escapeHtml(t(key, args));

const TITLES: Record<SectionId, TextKey> = {
  outline: "right-panel.outline",
  properties: "right-panel.properties",
  tags: "right-panel.tags",
  linksIn: "links.incoming",
  linksOut: "links.outgoing",
  info: "right-panel.info",
};

const msg = (html: string) => `<div class="rp-msg">${html}</div>`;

function propertyHtml(p: Property): string {
  const more = p.truncated ? "…" : "";
  let value: string;
  if (p.kind === "value") value = escapeHtml(p.value) + more;
  else if (p.kind === "list") value = `<ul>${p.items.map((i) => `<li>${escapeHtml(i)}</li>`).join("")}</ul>${more}`;
  else value = `${escapeHtml(p.value)}<pre>${escapeHtml(p.lines.join("\n"))}${more}</pre>`;
  return `<div class="rp-prop"><dt>${escapeHtml(p.key)}</dt><dd>${value}</dd></div>`;
}

const infoRow = (key: TextKey, value: string) => `<div class="rp-prop"><dt>${tx(key)}</dt><dd>${escapeHtml(value)}</dd></div>`;

/** Content of a section. Everything that comes from a file is escaped; indentation uses classes. */
export function bodyHtml(body: Body): string {
  switch (body.t) {
    case "blank":
      return "";
    case "waiting":
      return msg(tx("right-panel.waiting"));
    case "message":
      return msg(tx(body.key, body.args));
    case "outline": {
      let html = body.rows.map((r, i) => `<div class="rp-h rp-l${r.level}" data-h="${i}">${escapeHtml(r.text)}</div>`).join("");
      if (body.omitted) html += msg(escapeHtml(tn("right-panel.moreHeadings", body.omitted)));
      if (!body.complete) html += msg(tx("right-panel.incomplete"));
      else if (!body.rows.length) html += msg(tx("right-panel.noHeading"));
      return html;
    }
    case "properties": {
      const d = body.data;
      if (d.status !== "ok") return msg(tx(d.status === "none" ? "right-panel.noProperties" : "right-panel.unclosed"));
      if (!d.properties.length) return msg(tx("right-panel.emptyFrontmatter"));
      return `<dl class="rp-props">${d.properties.map(propertyHtml).join("")}</dl>${d.omitted ? msg(escapeHtml(tn("right-panel.moreProperties", d.omitted))) : ""}`;
    }
    case "tags": {
      if (!body.rows.length) return msg(tx("right-panel.noTag"));
      const rows = body.rows.map((r) => `<div class="rp-tag" data-tag="${escapeHtml(r.tag)}"><span class="tn"><span class="hash">#</span>${escapeHtml(r.tag)}</span><span class="tc">${formatNumber(r.count)}</span></div>`).join("");
      return rows + (body.omitted ? msg(escapeHtml(tn("right-panel.moreTags", body.omitted))) : "");
    }
    case "linksIn":
    case "linksOut":
      return linksHtml(body);
    case "info": {
      let html = infoRow("right-panel.path", body.path);
      if (body.rel !== null) html += infoRow("right-panel.vaultPath", body.rel);
      if (body.counts) html += infoRow("right-panel.words", formatNumber(body.counts.words)) + infoRow("right-panel.chars", formatNumber(body.counts.chars));
      if (body.mtimeMs !== null) html += infoRow("right-panel.modified", formatDate(body.mtimeMs));
      return `<dl class="rp-props rp-info">${html}</dl>`;
    }
  }
}

interface SectionDom {
  root: HTMLElement;
  head: HTMLElement;
  body: HTMLElement;
  headHtml: string;
  bodyHtml: string;
}

export class RightPanel implements PanelView {
  readonly controller: PanelController;
  private title = document.createElement("div");
  private scroll = document.createElement("div");
  private none = document.createElement("div");
  private titleHtml = "";
  private parts = {} as Record<SectionId, SectionDom>;

  constructor(
    el: HTMLElement,
    private app: App,
  ) {
    const head = document.createElement("div");
    head.className = "rp-head";
    this.title.className = "rp-title";
    const close = document.createElement("button");
    close.className = "rp-close";
    close.title = t("right-panel.close", { keys: shortcutText("view.rightPanel") });
    close.innerHTML = iconSvg("x", 14);
    close.addEventListener("click", () => app.closeRightPanel());
    head.append(this.title, close);

    this.scroll.className = "rp-body";
    this.none.className = "rp-msg rp-none";
    this.none.textContent = t("right-panel.noDocument");
    this.none.hidden = true;
    this.scroll.appendChild(this.none);
    // The two link sections share one container.
    const links = document.createElement("div");
    links.className = "links-content";
    for (const id of SECTIONS) {
      const root = document.createElement("section");
      root.className = "rp-section";
      root.dataset.id = id;
      root.hidden = true;
      const h = document.createElement("div");
      const body = document.createElement("div");
      body.className = "rp-content";
      root.append(h, body);
      this.parts[id] = { root, head: h, body, headHtml: "", bodyHtml: "" };
      if (id === "linksIn") this.scroll.appendChild(links);
      (id === "linksIn" || id === "linksOut" ? links : this.scroll).appendChild(root);
    }

    const resizer = document.createElement("div");
    resizer.className = "rp-resizer";
    resizer.addEventListener("mousedown", (e) => {
      const startX = e.clientX;
      const startW = el.offsetWidth;
      const move = (ev: MouseEvent) => app.setRightPanelWidth(startW + startX - ev.clientX, false);
      const up = (ev: MouseEvent) => {
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", up);
        app.setRightPanelWidth(startW + startX - ev.clientX, true);
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", up);
    });
    el.textContent = "";
    el.append(head, this.scroll, resizer);
    // A press in the panel leaves the focus in the editor (a scrollbar press keeps its default action).
    el.addEventListener("mousedown", (e) => {
      if (e.target !== this.scroll || e.offsetX < this.scroll.clientWidth) e.preventDefault();
    });
    this.scroll.addEventListener("click", (e) => this.onClick(e.target as HTMLElement));

    this.controller = new PanelController(
      {
        vaultRoot: () => app.vaultRoot,
        doc: () => app.activeDoc(),
        state: () => this.state(),
        linksGeneration: () => app.indexInfo?.linksGeneration ?? null,
        backlinks: (path) => app.backend.backlinks(path),
        outgoingLinks: (path) => app.backend.outgoingLinks(path),
        fileTags: (path, text) => app.backend.fileTags(path, text),
        metrics: app.metrics,
      },
      this,
      {
        ...parserEnv,
        setTimeout: (fn, ms) => window.setTimeout(fn, ms),
        clearTimeout: (id) => window.clearTimeout(id),
        afterPaint: (fn) => {
          let timer = 0;
          const frame = requestAnimationFrame(() => (timer = window.setTimeout(fn, 0)));
          return () => {
            cancelAnimationFrame(frame);
            clearTimeout(timer);
          };
        },
      },
    );
  }

  /** The editor state of the active document: the view's, unless the view does not show that document yet. */
  private state(): EditorState | null {
    const d = this.app.activeDoc();
    if (!d || d.kind !== "md" || !d.loaded) return null;
    const live = this.app.stateOf(d);
    return live && live.facet(lpConfig)?.path === d.path ? live : d.state;
  }

  setOpen(open: boolean): void {
    this.controller.setOpen(open);
  }

  update(): void {
    this.controller.update();
  }

  contentChanged(changes: ChangeDesc): void {
    this.controller.contentChanged(changes);
  }

  unfoldLinks(): void {
    this.controller.setFolded("linksIn", false);
    this.controller.setFolded("linksOut", false);
  }

  header(doc: PanelDoc | null): void {
    const icon = !doc ? "" : doc.kind === "image" ? "image" : doc.kind === "canvas" ? "canvas" : "file";
    const html = doc ? `${iconSvg(icon, 14)}<span>${escapeHtml(doc.name)}</span>` : "";
    if (html !== this.titleHtml) {
      this.titleHtml = html;
      this.title.innerHTML = html;
      this.title.title = doc?.path ?? "";
      this.scroll.scrollTop = 0;
    }
    this.none.hidden = !!doc;
  }

  section(id: SectionId, s: Section): void {
    const p = this.parts[id];
    p.root.hidden = !s.present;
    const links = id === "linksIn" || id === "linksOut";
    const head = `<div class="rp-sec${links ? " links-sec" : ""}${s.folded ? "" : " is-open"}" data-sec="${id}"><span class="chev">${iconSvg("chevron", 14)}</span><span>${tx(TITLES[id])}</span>${linksCountHtml(s.body)}</div>`;
    if (head !== p.headHtml) {
      p.headHtml = head;
      p.head.innerHTML = head;
    }
    p.body.hidden = s.folded;
    // A folded section keeps no row: nothing stale can show up when it is unfolded.
    const body = s.folded || !s.present ? "" : bodyHtml(s.body);
    if (body !== p.bodyHtml) {
      p.bodyHtml = body;
      p.body.innerHTML = body;
      const count = id === "linksIn" || id === "linksOut" ? "linksRenders" : "panelRenders";
      if (body) this.app.metrics[count] = (this.app.metrics[count] ?? 0) + 1;
    }
  }

  private onClick(el: HTMLElement): void {
    const sec = el.closest("[data-sec]") as HTMLElement | null;
    if (sec) return this.controller.toggle(sec.dataset.sec as SectionId);
    const id = (el.closest(".rp-section") as HTMLElement | null)?.dataset.id as SectionId | undefined;
    if (!id) return;
    if (id === "outline") {
      const row = el.closest("[data-h]") as HTMLElement | null;
      if (!row) return;
      const line = this.controller.outlineTarget(Number(row.dataset.h));
      const doc = this.app.activeDoc();
      const view = doc && this.app.viewOf(doc);
      if (line === null || !view) return;
      revealLines(view, line, line);
      view.focus();
    } else if (id === "tags") {
      const row = el.closest("[data-tag]") as HTMLElement | null;
      if (row) this.app.openTag(row.dataset.tag!, !!this.app.activeDoc()?.outside);
    } else onLinkClick(this.app, el, this.controller.sections[id].body);
  }
}
