// The web version's files: kept in the browser's IndexedDB, picked from the
// user's computer, and downloaded to it. `web_page.rs` calls what's in
// `ecadPage`.

const DRAWINGS = "/Drawings/";
let store; // the database, or nothing if the browser won't give one
let kept = []; // [path, bytes] of every file, until eCad takes them
let pack; // the starter library
let early = []; // what other tabs said before eCad was listening
let arrived;
let flush = () => {};
let waiting = 0; // files being stored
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
  if (!store) return;
  const when = Date.now();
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
  bytes ? changed.set(path, when) : changed.delete(path);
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

globalThis.ecadPage = {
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
    if (path.startsWith(DRAWINGS)) askToKeep();
  },
  pick: pickFiles,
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
