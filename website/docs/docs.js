import "../script.js";

const nav = document.querySelector(".docs-nav");
const links = new Map([...nav.querySelectorAll('a[href^="#"]')].map((a) => [a.hash.slice(1), a]));

// The section list is a closed menu on narrow screens and always open beside the text.
const narrow = matchMedia("(max-width: 860px)");
const fold = () => (nav.open = !narrow.matches);
narrow.addEventListener("change", fold);
fold();
nav.addEventListener("click", (e) => {
  if (narrow.matches && e.target.closest("a")) nav.open = false;
});

// Marks the section being read: the last one whose heading passed the top of the window.
const headings = [...links.keys()].map((id) => document.getElementById(id));
let current = null;
function mark() {
  const atEnd = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
  const passed = headings.filter((h) => h.getBoundingClientRect().top < 120);
  const id = (atEnd ? headings.at(-1) : (passed.at(-1) ?? headings[0])).id;
  if (id === current) return;
  links.get(current)?.removeAttribute("aria-current");
  current = id;
  const a = links.get(id);
  a.setAttribute("aria-current", "true");
  // Keeps the marked link in sight in a long list, without moving the page.
  if (!narrow.matches) {
    const box = nav.getBoundingClientRect();
    const r = a.getBoundingClientRect();
    if (r.top < box.top + 40 || r.bottom > box.bottom - 40) nav.scrollTop += r.top - box.top - box.height / 2;
  }
}
let queued = false;
addEventListener("scroll", () => {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    mark();
  });
}, { passive: true });
mark();

// ---- search ----

// One entry per heading (with the text up to the next one) and per row of a reference table.
// `base` is the page's address and `page` its name, both empty for the page that is open.
function index(main, base = "", page = "") {
  const entries = [];
  const add = (id, title, where, text = "") => {
    const entry = { href: `${base}#${id}`, title, where: [page, where].filter(Boolean).join(" · "), text };
    entries.push(entry);
    return entry;
  };
  let chapter = "";
  let title = "";
  let section = null;
  for (const node of main.children) {
    if (node.matches("h2, h3")) {
      title = node.firstChild.textContent.trim();
      if (node.matches("h2")) chapter = title;
      section = add(node.id, title, node.matches("h3") ? chapter : "");
    } else if (node.matches(".d-ref")) {
      for (const row of node.querySelectorAll("tbody tr")) {
        // Key and what it does, with the default between them in the settings.
        const cells = [...row.cells].map((c) => c.textContent.trim());
        const value = cells.length > 2 ? ` · Default: ${cells[1]}` : "";
        add(row.id, cells[0], title, cells.at(-1) + value);
      }
    } else if (section && !node.matches(".d-edit")) {
      // Cells and list items have no space between them in textContent.
      const parts = node.querySelectorAll("li, th, td");
      const text = parts.length ? [...parts].map((x) => x.textContent).join(" · ") : node.textContent;
      section.text += ` ${text.replace(/\s+/g, " ").trim()}`;
    }
  }
  return entries;
}

const entries = index(document.querySelector(".docs-main"));

// The other docs pages are fetched when the field is first used; without them the search still
// covers this page.
let fetched = false;
function fetchOthers() {
  if (fetched) return;
  fetched = true;
  for (const a of nav.querySelectorAll(".d-pages a:not([aria-current])")) {
    fetch(a.href)
      .then((r) => (r.ok ? r.text() : Promise.reject(new Error(r.statusText))))
      .then((text) => {
        const main = new DOMParser().parseFromString(text, "text/html").querySelector(".docs-main");
        if (!main) return;
        entries.push(...index(main, a.getAttribute("href"), a.textContent));
        // Adds its results to a search already typed, unless one of them is being picked.
        if (!results.contains(document.activeElement)) show();
      })
      .catch(() => {});
  }
}

/** The entries that have every word: those with the words in the title first. */
function find(words) {
  const score = ({ title, where, text }) => {
    const t = title.toLowerCase();
    const all = `${t} ${where} ${text}`.toLowerCase();
    if (!words.every((w) => all.includes(w))) return 0;
    if (t.startsWith(words[0])) return 3;
    return words.some((w) => t.includes(w)) ? 2 : 1;
  };
  return entries
    .map((entry) => ({ entry, score: score(entry) }))
    .filter((x) => x.score)
    .sort((a, b) => b.score - a.score)
    .map((x) => x.entry);
}

/** `text` as nodes, with the words in <mark>. */
function marked(text, words) {
  const pattern = words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|");
  return text.split(new RegExp(`(${pattern})`, "gi")).map((part, i) => {
    if (i % 2 === 0) return part;
    const m = document.createElement("mark");
    m.textContent = part;
    return m;
  });
}

/** The part of `text` around the first word found in it. */
function snippet(text, words) {
  const t = text.trim();
  const hits = words.map((w) => t.toLowerCase().indexOf(w)).filter((i) => i >= 0);
  const at = hits.length ? Math.min(...hits) : 0;
  const from = at < 40 ? 0 : t.indexOf(" ", at - 30) + 1;
  // Cut at a word's end.
  const end = t.length > from + 90 ? t.lastIndexOf(" ", from + 90) : t.length;
  const part = t.slice(from, end > from ? end : from + 90).replace(/^[·→\s]+|[·→\s]+$/g, "");
  return (from ? "…" : "") + part + (end < t.length ? "…" : "");
}

const search = document.querySelector(".d-search");
const input = search.querySelector("input");
const results = document.querySelector(".d-results");
search.hidden = false;

function show() {
  const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
  results.hidden = !words.length;
  nav.hidden = words.length > 0;
  results.replaceChildren();
  results.scrollTop = 0;
  if (!words.length) return;
  const found = find(words);
  if (!found.length) {
    const p = document.createElement("p");
    p.textContent = `Nothing found for “${input.value.trim()}”`;
    results.append(p);
  }
  for (const { href, title, where, text } of found) {
    const a = document.createElement("a");
    a.href = href;
    const b = document.createElement("b");
    b.append(...marked(title, words));
    const span = document.createElement("span");
    span.append(where ? `${where} · ` : "", ...marked(snippet(text, words), words));
    a.append(b, span);
    results.append(a);
  }
}

function clear() {
  input.value = "";
  show();
}

input.addEventListener("focus", fetchOthers);
input.addEventListener("input", show);
results.addEventListener("click", (e) => {
  // On narrow screens the results are above the text: closed before the jump, or they'd move it.
  const a = e.target.closest("a");
  if (narrow.matches && a?.getAttribute("href").startsWith("#")) {
    e.preventDefault();
    const { hash } = a;
    clear();
    if (location.hash === hash) document.getElementById(hash.slice(1)).scrollIntoView();
    else location.hash = hash;
  }
});

// `/` goes to the field, the arrows through the results, Return opens the first, Esc clears.
document.addEventListener("keydown", (e) => {
  if (e.key === "/" && !e.metaKey && !e.ctrlKey && !e.altKey && e.target !== input) {
    e.preventDefault();
    input.focus();
    input.select();
  }
});
document.querySelector(".docs-side").addEventListener("keydown", (e) => {
  if (e.isComposing || results.hidden) return;
  const items = [...results.querySelectorAll("a")];
  const at = items.indexOf(document.activeElement);
  if (e.key === "Escape") {
    clear();
    input.focus();
  } else if (e.key === "ArrowDown") items[Math.min(at + 1, items.length - 1)]?.focus();
  else if (e.key === "ArrowUp") (at > 0 ? items[at - 1] : input).focus();
  else if (e.key === "Enter" && document.activeElement === input) items[0]?.click();
  else return;
  e.preventDefault();
});

// A link to each heading, shown on hover.
for (const h of document.querySelectorAll(".docs-main :is(h2, h3)[id]")) {
  const a = document.createElement("a");
  a.className = "d-anchor";
  a.href = `#${h.id}`;
  a.textContent = "#";
  a.ariaLabel = "Link to this section";
  h.append(a);
}

for (const pre of document.querySelectorAll(".docs-main pre")) {
  const box = document.createElement("div");
  box.className = "d-code";
  pre.replaceWith(box);
  const b = document.createElement("button");
  b.className = "d-copy";
  b.type = "button";
  b.textContent = "Copy";
  b.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.textContent);
      b.textContent = "Copied";
    } catch {
      b.textContent = "Failed";
    }
    setTimeout(() => (b.textContent = "Copy"), 1500);
  });
  box.append(pre, b);
}
