// Optional extras: theme, copying, search. Without JavaScript every page still reads and links the same.
const root = document.documentElement;
const tools = document.querySelector(".tools");

const theme = tools.querySelector(".theme");
theme.hidden = false;
theme.addEventListener("click", () => {
  const dark = root.dataset.theme ? root.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  root.dataset.theme = dark ? "light" : "dark";
  try { localStorage.setItem("theme", root.dataset.theme); } catch {}
});

if (matchMedia("(max-width: 60rem)").matches) document.querySelector(".sidebar")?.removeAttribute("open");

if (navigator.clipboard) {
  for (const block of document.querySelectorAll("pre:not(.report)")) {
    const button = Object.assign(document.createElement("button"), { type: "button", className: "copy", textContent: "Copy" });
    button.addEventListener("click", async () => {
      await navigator.clipboard.writeText(block.querySelector("code").innerText.trimEnd());
      button.textContent = "Copied";
      setTimeout(() => (button.textContent = "Copy"), 1500);
    });
    const box = document.createElement("div");
    box.className = "code";
    block.replaceWith(box);
    box.append(block, button);
  }
}

const dialog = document.createElement("dialog");
dialog.className = "search";
dialog.setAttribute("aria-label", "Search the documentation");
dialog.innerHTML = `<input type="search" placeholder="Search the documentation" aria-label="Search" autocomplete="off" spellcheck="false">
<ul></ul><p role="status"></p>`;
document.body.append(dialog);
const [input, list, status] = dialog.children;
let sections;

const plain = (html) => new DOMParser().parseFromString(html, "text/html").body.textContent.replace(/\s+/g, " ");

async function open() {
  if (dialog.open) return;
  dialog.showModal();
  input.select();
  try {
    sections ??= (await (await fetch(tools.dataset.search)).json()).map(({ text, title, ...rest }) => ({
      ...rest, title: plain(title), text: plain(text),
    }));
    search();
  } catch {
    status.textContent = "The search index could not be loaded.";
  }
}

function search() {
  const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
  if (!sections || !words.length) {
    list.replaceChildren();
    status.textContent = "";
    return;
  }
  const hits = [];
  for (const section of sections) {
    const [title, text] = [(section.title || section.page).toLowerCase(), section.text.toLowerCase()];
    if (!words.every((word) => title.includes(word) || text.includes(word))) continue;
    const score = words.reduce((sum, word) => sum + (title.startsWith(word) ? 4 : title.includes(word) ? 3 : 1), 0);
    hits.push({ section, score, at: Math.max(0, text.indexOf(words[0]) - 40) });
  }
  hits.sort((a, b) => b.score - a.score);
  list.replaceChildren(...hits.slice(0, 8).map(({ section, at }) => {
    const [item, link, title, text] = ["li", "a", "strong", "span"].map((tag) => document.createElement(tag));
    link.href = section.url;
    title.textContent = section.title ? `${section.page}: ${section.title}` : section.page;
    text.textContent = (at ? "…" : "") + section.text.slice(at, at + 130);
    link.append(title, text);
    item.append(link);
    return item;
  }));
  status.textContent = hits.length ? "" : "Nothing found.";
}

input.addEventListener("input", search);
dialog.addEventListener("click", (event) => {
  // A click beside the dialog, or on a hit that is on this page.
  if (event.target === dialog || event.target.closest("a")) dialog.close();
});
dialog.addEventListener("keydown", (event) => {
  const links = [...list.querySelectorAll("a")];
  if (event.key === "Enter" && event.target === input) links[0]?.click();
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  const next = links.indexOf(document.activeElement) + (event.key === "ArrowDown" ? 1 : -1);
  (links[next] ?? (next < 0 ? input : links.at(-1)))?.focus();
});
const button = tools.querySelector(".search-open");
button.hidden = false;
button.addEventListener("click", open);
addEventListener("keydown", (event) => {
  const typing = event.target.closest?.("input, textarea");
  if ((event.key === "/" && !typing && !event.metaKey && !event.ctrlKey) || (event.key === "k" && (event.metaKey || event.ctrlKey))) {
    event.preventDefault();
    open();
  }
});
