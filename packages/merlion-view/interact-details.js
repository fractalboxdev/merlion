// Authored Mermaid click tooltips form a hidden detail layer (specs/interaction.md).
// This module loads only for drawings carrying data-merlion-description.

// A field label: a short run without sentence punctuation, then ": ", at the start of a line or
// after a " · " separator (specs/interaction.md#authored-details). "https://" never matches.
const FIELD = /(^| · )([^\s:.·][^:.·]{0,31}): /g;

/** One explanation line as `[text, isLabel]` runs, each field label with its colon a run. */
export const runs = (line) => {
  const out = [];
  let at = 0;
  for (const m of line.matchAll(FIELD)) {
    const start = m.index + m[1].length;
    out.push([line.slice(at, start), false], [`${m[2]}:`, true]);
    at = start + m[2].length + 1;
  }
  out.push([line.slice(at), false]);
  return out.filter(([t]) => t);
};

export const fillDetails = (pop, node, name, description, closeDetails) => {
  pop.ariaHidden = "false";
  pop.setAttribute("role", "region");
  pop.setAttribute("aria-label", `${name} details`);
  pop.style.pointerEvents = "auto";
  const body = pop.appendChild(document.createElement("div"));
  body.style.cssText = "margin:8px 0;white-space:normal";
  // One paragraph per line, its field labels bold. Text nodes only, so authored HTML stays inert;
  // margins are inline because in fullscreen the panel sits in light DOM under the page's rules.
  // A "\n" between paragraphs, which `white-space: normal` never draws between blocks, keeps
  // the body's text the explanation exactly.
  description.split("\n").forEach((line, i) => {
    if (i) body.append("\n");
    const p = body.appendChild(document.createElement("p"));
    p.style.cssText = "margin:0 0 6px;line-height:1.5";
    for (const [text, isLabel] of runs(line)) {
      if (!isLabel) p.append(text);
      else Object.assign(p.appendChild(document.createElement("span")), { textContent: text }).style.fontWeight = "600";
    }
  });
  const source = node.closest("a");
  const href = source?.getAttribute("href");
  if (href) {
    let url;
    try { url = new URL(href, document.baseURI); } catch {}
    if (url && ["http:", "https:", "mailto:"].includes(url.protocol)) {
      const link = pop.appendChild(document.createElement("a"));
      link.textContent = "Read more";
      link.href = url.href;
      link.style.cssText = "color:var(--merlion-accent,#0969da);display:inline-block;margin-right:16px";
      if (source.getAttribute("target") === "_blank") link.target = "_blank", link.rel = "noopener noreferrer";
    }
  }
  const close = pop.appendChild(document.createElement("button"));
  close.type = "button";
  close.textContent = "Close details";
  close.style.cssText = "display:inline-block;width:auto;height:auto;white-space:nowrap;font:inherit;line-height:1.4;color:inherit;background:none;border:1px solid #8886;border-radius:4px;padding:2px 6px;cursor:pointer";
  close.addEventListener("click", closeDetails);
};
