// The web version's files: kept in the browser's IndexedDB, picked from the
// user's computer, and downloaded to it; and what the page says when eCad
// crashes. `web_page.rs` calls what's in `ecadPage`.

const DRAWINGS = "/Drawings/";
let store; // the database, or nothing if the browser won't give one
let kept = []; // [path, bytes] of every file, until eCad takes them
let pack; // the starter library
let early = []; // what other tabs said before eCad was listening
let arrived;
let flush = () => {};
let waiting = 0; // files being stored
let latest; // [path, bytes] of the drawing last changed
const changed = new Map(); // when each drawing was last stored, by path

const others = new BroadcastChannel("ecad files");
others.onmessage = ({ data: [path, bytes, when] }) => {
  bytes ? changed.set(path, when) : changed.delete(path);
  arrived ? arrived(path, bytes) : early.push([path, bytes]);
};

const done = (request) => new Promise((resolve, reject) => {
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

async function readStore() {
  const opening = indexedDB.open("ecad", 1);
  opening.onupgradeneeded = () => opening.result.createObjectStore("files");
  store = await done(opening);
  const files = store.transaction("files").objectStore("files");
  const [paths, values] = await Promise.all([done(files.getAllKeys()), done(files.getAll())]);
  kept = paths.map((path, i) => [path, values[i].bytes]);
  paths.forEach((path, i) => changed.set(path, values[i].when));
  const drawings = kept.filter(([path]) => path.startsWith(DRAWINGS));
  latest = drawings.sort((a, b) => changed.get(b[0]) - changed.get(a[0]))[0];
}

async function readLibrary() {
  const answer = await fetch("./library.pack");
  if (!answer.ok) throw new Error(`library.pack: ${answer.status}`);
  pack = new Uint8Array(await answer.arrayBuffer());
}

function warn(error) {
  console.error(error);
  document.getElementById("unkept").hidden = false;
}

function put(path, bytes) {
  const when = Date.now();
  bytes ? changed.set(path, when) : changed.delete(path);
  if (!store) return;
  waiting += 1;
  const settle = (error) => {
    waiting -= 1;
    if (error) return warn(error);
    others.postMessage([path, bytes, when]);
  };
  try {
    const change = store.transaction("files", "readwrite");
    const files = change.objectStore("files");
    bytes ? files.put({ bytes, when }, path) : files.delete(path);
    change.oncomplete = () => settle();
    change.onabort = () => settle(change.error ?? new Error("not stored"));
  } catch (error) {
    settle(error);
  }
}

// Ask the browser not to clear the drawings by itself, once there's one.
let asked = false;
function askToKeep() {
  if (asked) return;
  asked = true;
  navigator.storage?.persist?.().catch(() => {});
}

function pickFiles(accept, many) {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.multiple = many;
    input.hidden = true;
    const end = async () => {
      const files = [...input.files];
      input.remove();
      const read = async (file) => [file.name, new Uint8Array(await file.arrayBuffer())];
      resolve(await Promise.all(files.map(read)));
    };
    input.onchange = end;
    input.oncancel = end;
    document.body.append(input);
    input.click();
  });
}

function make(tag, text, more = {}) {
  const node = document.createElement(tag);
  node.textContent = text;
  return Object.assign(node, more);
}

// A dialog over the drawing. `fill(form, close)` puts things in it; the
// answer is what `close` is given, or nothing if it's cancelled.
function ask(title, fill) {
  return new Promise((resolve) => {
    // The drawing gets its keys back when the dialog goes.
    const before = document.activeElement;
    const dialog = document.createElement("dialog");
    const form = make("form", "", { method: "dialog" });
    let answer;
    const close = (value) => { answer = value; dialog.close(); };
    form.append(make("h1", title));
    fill(form, close);
    // Keys are for the dialog, not the drawing under it.
    for (const kind of ["keydown", "keyup"]) dialog.addEventListener(kind, (e) => e.stopPropagation());
    dialog.append(form);
    dialog.onclose = () => { dialog.remove(); before?.focus?.(); resolve(answer); };
    document.body.append(dialog);
    dialog.showModal();
  });
}

function buttons(...nodes) {
  const row = make("p", "", { className: "buttons" });
  row.append(...nodes);
  return row;
}

// eCad has crashed, in the page or in a worker: what it was doing never ends.
// Save what can be saved, say so, and offer to load again.
let over = false;
function crashed(message, inWorker = false) {
  if (over) return;
  over = true;
  // Once the crash has left eCad, which can't be called from inside it.
  setTimeout(() => {
    // With a worker lost, eCad can still save the drawing. With the page's own
    // thread lost the drawing may be half changed, so only what was already
    // saved is stored. Either way that's the last that's asked of it.
    try { flush(inWorker); } catch (error) { console.error(error); }
    flush = () => {};
    ask("eCad has crashed", (form, close) => {
      form.append(make("p", store
        ? "Sorry. Your drawing is kept as it was a moment ago: reload the page to go on with it."
        : "Sorry. This browser isn't keeping your drawings: download a copy before you reload the page."));
      form.append(make("pre", message));
      const nodes = [];
      if (latest) {
        const [path, bytes] = latest;
        const name = path.slice(DRAWINGS.length);
        nodes.push(make("button", `Download ${name}`, { type: "button", onclick: () => ecadPage.download(name, bytes) }));
      }
      const fresh = make("button", "Start a New Drawing", { type: "button" });
      fresh.onclick = () => { sessionStorage.setItem("ecad new", "1"); reload(); };
      nodes.push(fresh, make("button", "Reload", { type: "button", onclick: reload, autofocus: true }));
      form.append(buttons(...nodes));
      // There's nothing to go back to.
      queueMicrotask(() => { form.parentNode.oncancel = (event) => event.preventDefault(); });
    });
  }, 0);
}

async function reload() {
  // Give what's being stored its moment.
  for (let i = 0; waiting && i < 20; i++) await new Promise((next) => setTimeout(next, 100));
  location.reload();
}

// Some crashes are the browser's to report: no memory left, or no stack.
function crashOf(error) {
  if (error instanceof WebAssembly.RuntimeError) return true;
  return error instanceof RangeError && /wasm/.test(error.stack);
}
addEventListener("error", (event) => { if (crashOf(event.error)) crashed(String(event.error)); });
addEventListener("unhandledrejection", (event) => { if (crashOf(event.reason)) crashed(String(event.reason)); });

// Every worker's crash is heard here, before whoever started it hears it.
globalThis.Worker = class extends Worker {
  constructor(...how) {
    super(...how);
    this.addEventListener("message", (event) => {
      if (event.data?.crashed === undefined) return;
      event.stopImmediatePropagation();
      crashed(event.data.crashed, true);
    });
    this.addEventListener("error", (event) => crashed(event.message ?? "A worker stopped", true));
  }
};

globalThis.ecadPage = {
  crashed: (message) => crashed(message),
  // Whether a new drawing was asked for after a crash, this once.
  startNew() {
    const asked = sessionStorage.getItem("ecad new") !== null;
    sessionStorage.removeItem("ecad new");
    return asked;
  },
  // What the address asks to open (`?open=`), this once: it's taken off, so that
  // loading again goes on with the copy kept here, and can't bring back a crash.
  link() {
    const address = new URL(location.href);
    const link = address.searchParams.get("open");
    if (link === null) return undefined;
    address.searchParams.delete("open");
    history.replaceState(null, "", address);
    return link;
  },
  // Everything eCad needs before it starts.
  async load() {
    const [store] = await Promise.allSettled([readStore(), readLibrary()]);
    if (store.status === "rejected") warn(store.reason);
  },
  files() {
    const files = kept;
    kept = [];
    return files;
  },
  library: () => pack,
  listen(arrive, save) {
    arrived = arrive;
    flush = save;
    early.forEach(([path, bytes]) => arrived(path, bytes));
    early = [];
    setInterval(() => flush(false), 300);
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "hidden") flush(true);
    });
    addEventListener("pagehide", () => flush(true));
    addEventListener("beforeunload", (event) => {
      flush(true);
      // Only while something is still being stored, which takes a moment.
      if (waiting) event.preventDefault();
    });
  },
  keep(path, bytes) {
    put(path, bytes);
    if (!path.startsWith(DRAWINGS)) return;
    if (bytes) latest = [path, bytes];
    askToKeep();
  },
  pick: pickFiles,
  // A file from the web, with nothing sent that says who's asking.
  async fetched(address, seconds, most) {
    const signal = AbortSignal.timeout(seconds * 1000);
    const answer = await fetch(address, { signal, credentials: "omit", referrerPolicy: "no-referrer" });
    if (!answer.ok) throw new Error(`${answer.status}`);
    const bytes = new Uint8Array(await answer.arrayBuffer());
    if (bytes.length > most) throw new Error("too big");
    return bytes;
  },
  pickDrawing(title) {
    return ask(title, (form, close) => {
      const drawings = [...changed].filter(([path]) => path.startsWith(DRAWINGS));
      drawings.sort((a, b) => b[1] - a[1]);
      const list = make("ul", "");
      for (const [path, when] of drawings) {
        const name = path.slice(DRAWINGS.length).replace(/\.ecad$/, "");
        const open = make("button", "", { type: "button", className: "drawing" });
        open.append(make("span", name), make("small", new Date(when).toLocaleString()));
        open.onclick = () => close(path);
        const remove = make("button", "Delete", { type: "button", ariaLabel: `Delete ${name}` });
        let sure = false;
        remove.onclick = () => {
          if (!sure) {
            sure = true;
            remove.textContent = "Delete for good";
            return;
          }
          put(path);
          arrived(path);
          row.remove();
        };
        remove.onblur = () => { sure = false; remove.textContent = "Delete"; };
        const row = make("li", "");
        row.append(open, remove);
        list.append(row);
      }
      form.append(make("p", drawings.length
        ? "Kept in this browser. Clearing this site's data clears them: save a drawing to download a copy of your own."
        : "Nothing is kept in this browser yet."));
      if (drawings.length) form.append(list);
      const file = make("button", "Open a File…", { type: "button" });
      file.onclick = async () => {
        const files = await pickFiles(".ecad", false);
        if (files.length) close(files);
      };
      const cancel = make("button", "Cancel", { type: "button", onclick: () => close() });
      form.append(buttons(cancel, file));
    });
  },
  askName(title, note, suggested, taken) {
    return ask(title, (form, close) => {
      const name = make("input", "", { value: suggested, ariaLabel: "Name", autofocus: true });
      const says = make("p", note);
      const save = make("button", "Save", { type: "submit" });
      let replacing;
      name.oninput = () => { replacing = undefined; save.textContent = "Save"; says.textContent = note; };
      form.onsubmit = (event) => {
        event.preventDefault();
        if (!name.value.trim()) return;
        if (taken(name.value) && replacing !== name.value) {
          replacing = name.value;
          says.textContent = `There's already one called “${name.value}”.`;
          save.textContent = "Replace It";
          return;
        }
        close(name.value);
      };
      const cancel = make("button", "Cancel", { type: "button", onclick: () => close() });
      form.append(name, says, buttons(cancel, save));
      queueMicrotask(() => name.select());
    });
  },
  download(name, bytes) {
    const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
    const link = make("a", "", { href: url, download: name });
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  },
};
