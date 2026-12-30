const send = (m) => window.ipc.postMessage(m);
const root = document.documentElement;
const dark = matchMedia("(prefers-color-scheme: dark)");
const select = document.getElementById("theme");

function apply(theme) {
  root.dataset.theme = theme === "auto" ? (dark.matches ? "github-dark" : "github-light") : theme;
  drawDiagrams();
}

for (const el of document.querySelectorAll("article [data-math-style]")) {
  if (!window.katex) break;
  const display = el.dataset.mathStyle === "display";
  const out = document.createElement(display ? "div" : "span");
  katex.render(el.textContent, out, { displayMode: display, throwOnError: false });
  // A ```math block is a <code> inside <pre>; replace the whole block.
  (el.closest("pre") || el).replaceWith(out);
}

const diagrams = [...document.querySelectorAll("article code.language-mermaid")].map((code) => {
  const box = document.createElement("div");
  box.className = "diagram";
  const source = code.textContent;
  box.textContent = source;
  code.closest("pre").replaceWith(box);
  return { box, source };
});

let drawing = Promise.resolve();
function drawDiagrams() {
  if (!window.mermaid || !diagrams.length) return;
  // One at a time: Mermaid keeps global state, and a theme change may arrive mid-draw.
  drawing = drawing.then(async () => {
    const night = getComputedStyle(root).colorScheme === "dark";
    mermaid.initialize({ startOnLoad: false, securityLevel: "strict", theme: night ? "dark" : "default" });
    for (const [i, { box, source }] of diagrams.entries()) {
      try {
        box.innerHTML = (await mermaid.render("diagram-" + i, source)).svg;
      } catch (error) {
        box.textContent = "Mermaid: " + error.message + "\n\n" + source;
      }
    }
  });
}
dark.addEventListener("change", () => apply(select.value));
select.addEventListener("change", () => {
  apply(select.value);
  send("theme:" + select.value);
  select.blur();
});

apply(select.value);

const width = document.getElementById("width");
function toggleWidth() {
  const full = root.classList.toggle("wide");
  width.setAttribute("aria-pressed", full);
  send("width:" + (full ? "full" : "normal"));
}
width.onclick = toggleWidth;

const files = document.getElementById("files");
function toggleFiles() {
  const shown = !root.classList.toggle("noside");
  files.setAttribute("aria-pressed", shown);
  send("sidebar:" + (shown ? "show" : "hide"));
}
files.onclick = toggleFiles;
document.getElementById("folder").onclick = () => send("folder");
root.style.setProperty("--navh", document.querySelector("body > nav").offsetHeight + "px");
document.querySelector("#side [aria-current]")?.scrollIntoView({ block: "nearest" });

const grip = document.getElementById("grip");
grip.onpointerdown = (down) => {
  down.preventDefault();
  grip.setPointerCapture(down.pointerId);
  let width = grip.parentElement.offsetWidth;
  grip.onpointermove = (move) => {
    width = Math.round(Math.max(160, Math.min(move.clientX, innerWidth - 320)));
    root.style.setProperty("--side", width + "px");
  };
  grip.onlostpointercapture = () => {
    grip.onpointermove = null;
    send("sidebar-width:" + width);
  };
};

document.getElementById("open").onclick = () => send("open");
document.getElementById("back").onclick = () => history.back();

for (const pre of document.querySelectorAll("article pre")) {
  const text = pre.innerText;
  const button = document.createElement("button");
  button.textContent = "Copy";
  button.onclick = () => {
    send("copy:" + text);
    button.textContent = "Copied";
    setTimeout(() => (button.textContent = "Copy"), 1200);
  };
  pre.append(button);
}

addEventListener("keydown", (e) => {
  const ctrl = e.ctrlKey || e.metaKey;
  let message = null;
  if (ctrl && e.shiftKey && e.key.toLowerCase() === "o") message = "folder";
  else if (ctrl && e.key === "o") message = "open";
  else if (ctrl && e.key === "b") toggleFiles();
  else if (ctrl && e.shiftKey && e.key.toLowerCase() === "f") toggleWidth();
  else if (ctrl && e.key === "q") message = "quit";
  else if (ctrl && (e.key === "+" || e.key === "=")) message = "zoom:in";
  else if (ctrl && e.key === "-") message = "zoom:out";
  else if (ctrl && e.key === "0") message = "zoom:reset";
  else if (e.altKey && e.key === "ArrowLeft") history.back();
  else if (e.altKey && e.key === "ArrowRight") history.forward();
  else return;
  e.preventDefault();
  if (message) send(message);
});
