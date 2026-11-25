// The two link sections of the right panel: incoming links grouped by source note, outgoing links in text order.
// When they are asked for is decided by `PanelController` (rightpanelmodel.ts).
import type { App } from "./app";
import type { Body } from "./rightpanelmodel";
import { basename, dirname, toRel } from "./paths";
import { escapeHtml, groupByPath, segmentsHtml } from "./excerpt";
import { iconSvg } from "./icons";
import { formatNumber, t, tn, type TextKey } from "./i18n";

const tx = (key: TextKey) => escapeHtml(t(key));

export type LinksBody = Extract<Body, { t: "linksIn" | "linksOut" }>;

/** The counts shown in the section header, also while the section is folded. */
export function linksCountHtml(body: Body): string {
  if (body.t === "linksIn") return `<span class="tc">${formatNumber(body.items.length)}</span>`;
  if (body.t !== "linksOut") return "";
  const unresolved = body.items.filter((o) => !o.resolved).length;
  return `${unresolved ? `<span class="lk-missing">${escapeHtml(tn("links.unresolvedCount", unresolved))}</span>` : ""}<span class="tc">${formatNumber(body.items.length)}</span>`;
}

export function linksHtml(body: LinksBody): string {
  const rel = (p: string) => toRel(body.root, p) ?? p;
  if (!body.items.length) return `<div class="links-empty">${tx(body.preparing ? "links.preparing" : body.t === "linksIn" ? "links.noIncoming" : "links.noOutgoing")}</div>`;
  let html = "";
  if (body.t === "linksIn") {
    // `groupByPath` keeps the order of the backend (sorted by path then line): `data-b` indexes `items`.
    let i = 0;
    for (const g of groupByPath(body.items)) {
      const r = rel(g.path);
      const dir = dirname(r);
      html += `<div class="sr-file" data-b="${i}" title="${escapeHtml(r)}"><span class="sr-name">${escapeHtml(basename(r).replace(/\.md$/i, ""))}</span><span class="sr-count">${formatNumber(g.items.length)}</span>${dir ? `<div class="sr-dir">${escapeHtml(dir)}</div>` : ""}</div>`;
      for (const ref of g.items) {
        html += `<div class="sr-match" data-b="${i}"><span class="sr-line">${formatNumber(ref.line + 1)}</span><span class="sr-text">${segmentsHtml(ref.excerpt, ref.ranges)}${ref.kind === "embed" ? ` <span class="lk-kind">${tx("links.embed")}</span>` : ""}</span></div>`;
        i++;
      }
    }
    return html;
  }
  body.items.forEach((o, i) => {
    const label = o.target + (o.heading ? " > " + o.heading : "");
    const where = o.resolved ? dirname(rel(o.resolved)) : t("links.unresolved");
    html += `<div class="lk-out${o.resolved ? "" : " is-missing"}" data-o="${i}" title="${escapeHtml(o.resolved ? rel(o.resolved) : t("links.targetMissing"))}"><span class="lk-ico">${iconSvg(o.kind === "embed" ? "image" : o.resolved ? "link" : "unlink", 13)}</span><span class="lk-label">${escapeHtml(label)}${o.alias ? `<span class="lk-alias"> · ${escapeHtml(o.alias)}</span>` : ""}</span><span class="lk-where">${escapeHtml(where)}</span></div>`;
  });
  return html;
}

/** An incoming link opens its source at the link; an outgoing one opens its target, or says it was not found. */
export function onLinkClick(app: App, el: HTMLElement, body: Body): void {
  if (body.t === "linksIn") {
    const row = el.closest("[data-b]") as HTMLElement | null;
    const ref = row && body.items[Number(row.dataset.b)];
    if (ref) void app.openAt(ref.path, ref.line, ref.col);
  } else if (body.t === "linksOut") {
    const row = el.closest("[data-o]") as HTMLElement | null;
    const link = row && body.items[Number(row.dataset.o)];
    if (!link) return;
    if (link.resolved) void app.openPath(link.resolved, { heading: link.heading });
    else app.toast(t("links.noteNotFound", { target: link.target }));
  }
}
