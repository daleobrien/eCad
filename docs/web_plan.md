# Web plan (W1–W6)

eCad in a browser, compiled to WebAssembly and published as
[maze.do.id.au](https://maze.do.id.au) is: static files on Cloudflare, no
server. It's the same app, not a second front end: GPUI 0.3 has a web
backend, and a trial on 2026-12-25 ran eCad on it.

## What the trial showed

A throwaway copy, opened in the desktop app's built-in browser (WebGPU):

| Question | Answer |
|---|---|
| Does it compile? | Yes, core and app, on stable Rust, after two feature flags: `uuid`'s `js`, and `gpui_platform` without its default `multithreaded` |
| Does it run? | Yes, once given fonts and a clock. A KiCad board (52 × 29 mm, 33 nets) was imported, drawn, selected, and its Route panel worked |
| Does Route work? | It routed 66 of 74 connections, but on the page's only thread: **the page froze for 27 s** (built without LTO, so a release may be a little quicker) |
| How big is it? | 21.6 MB, 5.4 MB with brotli, before fonts and the library. Cloudflare takes files up to 25 MiB |

The trial didn't try Safari, Firefox, WebGL2 (GPUI's fallback), threads,
touch, text entry, or the speed of a large board. W1 did the first and text
entry.

## What a browser lacks

| Missing | What eCad does about it | Step |
|---|---|---|
| Fonts: GPUI panics with none | Bundle Inter and JetBrains Mono ([`adding-fonts.md`](adding-fonts.md)) | W1 |
| `std::time::Instant`: panics | `web-time`, which is `std`'s own elsewhere | W1 |
| `std::thread`: can't spawn; the page's thread can't wait on a lock | One thread first, then web workers | W1, W4 |
| Files and folders | A disk in memory, kept in the browser's IndexedDB | W2 |
| Open and Save dialogs: GPUI's return an error | The browser's file picker, and a download | W2 |
| The menu bar: `set_menus` does nothing | A menu button in the window | W3 |
| Reading the clipboard at once: returns nothing | GPUI's `read_from_clipboard_async`, in two places | W3 |
| A second window | New and Open replace the drawing, asking first | W3 |

## Shape

- **One app, few `cfg`s.** What differs sits behind three small modules, and
  the rest of eCad doesn't know where it's running:
  - `ecad-core/src/disk.rs`: `read`, `write`, `read_dir`, `is_file` and the
    rest of what we use of `std::fs`. It *is* `std::fs` on a desktop. On the
    web it's a map from path to bytes. About 25 files call `std::fs` or ask
    a `Path` whether it exists; they call this instead, and so the library,
    footprints, imports, history, recent files and the `*.txt` choices all
    work as they are.
  - `ecad-app/src/file_dialogs.rs`: the open and save dialogs. On the web,
    open puts the picked file on the disk and gives back its path; save
    writes to the disk and downloads the file.
  - `ecad-core/src/threads.rs`: `Team`, helpers that share a piece of work,
    and `lock`, for a lock the page's thread takes too.
- **Autosave goes to the browser**, so closing the tab loses nothing. The
  user's own copy is what they download; the page must say so plainly, as
  clearing site data clears the drawings.
- **The library and fonts are files beside the wasm**, not in it. They're
  cached apart, and the wasm stays under Cloudflare's limit.
- **`web/` in this repository**, not a website repository as maze has. Maze
  joins three projects on one page; this is one app, and one checkout keeps
  the site and app in step.

## Steps

| Step | What | Carry on if | Model, effort |
|---|---|---|---|
| W1 | It runs: `make web`, `make serve-web` | A sample drawing opens and edits in Chrome, Safari and Firefox | Opus, medium |
| W2 | Files: the disk, open, save, autosave | A drawing survives a reload, and a download opens in the Mac app | Opus, medium |
| W3 | Menus, keys, clipboard, one window | Every menu action can be reached or is hidden | Sonnet, medium |
| W4 | Routing off the page's thread | The page stays live while Route runs | Opus, high |
| W5 | Size, loading, crashes | Under 20 MB, first load under 10 s at 20 Mbit/s | Sonnet, medium |
| W6 | Publishing | The live site passes its check | Sonnet, medium |

W4 is the risky one. It needs only W1, so it can come second if knowing early
matters more than having files early.

### W1: it runs

- [x] The two feature flags; `web-time` for `std::time` in core and app.
- [x] Inter and JetBrains Mono built in, on every platform
  ([`adding-fonts.md`](adding-fonts.md)). Turned text asks GPUI's SVG renderer
  for fonts by its own names, which `fonts.rs` answers.
- [x] `topo/mod.rs` works on one thread on the web. That took one `cfg!`, so
  `threads.rs` waits for W4, which knows what it has to do.
- [x] `main.rs`: `web_init`, no file watching, and a small sample drawing (an
  LED flasher, `assets/sample.ecad`) to open, until W2 has files.
- [x] `prompt.rs`: GPUI's own stand-in for a system dialog uses the system's
  font, so a browser stopped at the first question. Linux gets it too.
- [x] `web/index.html`; `make web` and `make serve-web`. `wasm-bindgen` must
  match `Cargo.lock`, and the Makefile says so if it doesn't.
- [x] CI builds the wasm on every pull request, on Linux (written, not run yet).
- **Gate**, 2026-12-25, on a Mac:

| Browser | Opens and draws | Edits |
|---|---|---|
| Desktop app's built-in one (Chromium, WebGPU) | Yes | Yes: moved parts, undid it, typed, routed all 16 connections and laid them, Cmd-K, the Delete All question |
| Chrome | Yes | **Not tried by hand** |
| Safari | Yes | **Not tried by hand** |
| Firefox | **Not tried**, not installed | |
| LibreWolf (Firefox's engine) | **No**: it has WebGPU and WebGL off as it comes, and the page says so | |

  Routing the sample held the page for 0.2 s. The wasm is 23.3 MB (5.9 MB with brotli) with the fonts;
  the library isn't in it.
- Left for W3: text that arrives with no key press, as from an emoji picker,
  isn't put in our text fields.

### W2: files

- [x] `disk.rs`, and everything that touches files moved to it; the desktop
  is `std::fs` as before.
- [x] The web's disk (`disk/memory.rs`), loaded from IndexedDB before the
  window opens and written back three times a second as it changes
  (`web_page.rs`, and `web/files.js` on the page's side). A new drawing gets
  a file in the browser at its first autosave, and the drawing is saved when
  the page is hidden or closed.
- [x] `file_dialogs.rs`. Open lists the drawings kept in the browser, with
  **Open a File…** beside them; Save keeps the drawing and downloads a copy;
  exports download, the manufacturing files as a zip (`zip.rs`). The dialogs
  are the page's own, and say that clearing the site's data clears them.
- [x] The starter library as one file (`ecad-package library`, 49 KB), brought
  up to date by `starter_library.rs`.
- [x] Two tabs on one drawing: a save in one shows in the other as a change
  made outside it, with the Mac's Reload and Keep Mine bar.
- **Gate**, 2026-12-25, in the built-in browser: passed. A moved part, its
  view and the open panel survived a reload, and the bytes Save gives to
  download opened with the Mac build. **Chrome, Safari and Firefox: not
  tried**, nor a real download or file picker, which were stood in for.

### W3: menus, keys, clipboard

- [x] A menu button at the left of the toolbar (`sheet_view/menu_button.rs`),
  drawn from the same list as the Mac's menus (`menus.rs`). Linux and Windows
  get it too, where GPUI draws no menu bar.
- [x] Cmd-N, W and Q are left to the browser; Cmd-S, O, P, F and K are ours.
  Print downloads the PDF. Shortcuts say Ctrl where there's no ⌘. Keys the app
  uses are kept from the browser, for which Tab leaves the page.
- [x] Text comes from the browser as text, not key presses
  (`text_input.rs`), so pasting, accents, an emoji picker and composed
  Chinese or Japanese reach our text fields, with nothing asked. The pin table
  reads the clipboard async, which may ask.
- [x] Hidden, in the menus and Cmd-K: New Window, Quit, Library Folder and Show
  Library Folder. **New Drawing** is there instead. New, Open and the KiCad
  imports save the drawing first, so they ask only if it couldn't be saved.
- **Gate**, 2026-12-25, in the built-in browser: passed. Every menu item is
  shown or hidden on purpose (tested in `menus.rs`), and New, Open Recent,
  Export, Import and Print were used from the page. That browser can't
  press a real Cmd-V, so a paste was sent as an event. **Chrome, Safari and
  Firefox: not tried**, nor composing Chinese or Japanese.

### W4: routing off the page's thread

Two ways. Try the first for no more than a day or two, then judge.

1. **Shared-memory threads**, GPUI's own `multithreaded` feature. Its
   background work, and so ours, moves to web workers, with live progress and
   Stop as now. Every core gets used. It costs a nightly build of `std`
   (`-Zbuild-std`, atomics on) and two headers on the site (COOP and COEP).
   The trap: the page's thread may not wait on a lock, so a contended
   `Mutex::lock` there panics. `routing_job.rs` and `Progress` need
   `try_lock` or atomics on the page's side.
2. **One worker with messages.** A second copy of the wasm takes the drawing
   as bytes and runs `ecad-api`'s route jobs, which already need no window.
   Stable Rust, no headers, and it can't hang the page, but it's one core
   (unless several workers each take a way), and live progress has to be sent
   across.

- [x] Way 1 on Route, then Improve, Combine, re-flow, nudges and pours. Way 2
  wasn't needed.
  - GPUI runs our jobs on its workers. The work inside a job is shared out to
    up to 12 more, started with the page (`workers.rs`), which a `Team`
    claims: starting one takes too long, and a thread that waits for one
    never gets it.
  - The page's thread takes a lock with `threads::lock`, which tries until it
    gets it. Such a lock is only ever held for a moment.
  - `allocator.rs`: `std`'s has one lock for every thread, and they queued for
    it. Each thread now has its own stock.
  - `hypot.rs`: `std`'s rounds perfectly, with multiply-adds done in software,
    and took three quarters of the time.
- [x] Four KiCad boards with the Route button's quick search, on an M-series
  Mac with 12 cores, in the built-in browser. Each left as many connections
  open as the Mac's did.

| Board | Connections | Mac | Browser | Browser, before the last two |
|---|---|---|---|---|
| pi5 | 53 | 1.2 s | 1.5 s | |
| iot | 133 | 2.6 s | 3.3 s | |
| trellis | 122 | 5.4 s | 7.0 s | 22 s |
| keys | 182 | 10.3 s | 13.8 s | |

- [x] The site must send `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`, as `ecad-package serve` does. Without
  them the page says so. In a browser without `Atomics.waitAsync` GPUI has one
  thread, so the page warns that a run will hold it (pi5 took 5.9 s).
- **Gate:** 20 minutes of use and ten Route runs in each browser with no
  panic and no frozen page. If way 1 fails, do way 2; if a browser lacks
  threads, it falls back to one, with a warning before a long run.
  - Built-in browser: passed, 2026-12-25. Twenty runs of trellis in 20 minutes,
    most of them Route, Improve and Combine (about 93 s each, from 128 open to
    1), with five pauses over 50 ms, the longest 138 ms.
  - **Chrome, Safari and Firefox: not tried.**

### W5: size, loading, crashes

- [x] `opt-level = "s"` for everything but `ecad-core` and its geometry crates
  (the `web` profile in `Cargo.toml`): 23.8 MB to 19.5, and with brotli 4.8 MB
  to 4.3. Routing in the browser, old build and new by turns: trellis 6.9 s and
  7.0, iot 3.3 and 3.3.
- [x] `wasm-opt` (Binaryen 134): tried 2026-12-25 and not used. It makes the file
  smaller but what's sent larger, and routing little faster. The build would
  also take up to 1 min 45 s longer, and need Binaryen here and on GitHub.

  | | file | brotli 11 | zstd 3 |
  | --- | --- | --- | --- |
  | as built | 19.5 MB | 4.30 MB | 5.90 MB |
  | `-Os` | 18.0 MB | 4.41 MB | 6.03 MB |
  | `-O2` | 18.5 MB | 4.41 MB | 6.05 MB |
  | `-O3` | 18.0 MB | 4.41 MB | 6.03 MB |

  Fastest routing in the browser, as built and with `-Os`: iot 3.29 s and 3.20,
  trellis 6.98 and 6.66. The same build varied by more than that between runs.
- [x] A progress bar while it loads. It counts the wasm as it's unpacked, against
  the length `make web` writes in the page, as a site that packs it gives none.
  The plain message with no WebGPU or WebGL 2 came with W1.
- [x] A crash is said so, with Reload, Start a New Drawing (in case it's the
  drawing that crashes) and a download of the drawing last changed. Panics are
  told to the page by `web_page::tell_of_crashes`, from workers too; no stack or
  memory left is caught by `files.js` on the page's thread, but not in a worker.
  After a worker's crash the drawing is saved first; after the page's own, what
  was last autosaved is kept, up to about a second and a half old. The page
  doesn't wait for ever for a lock a lost worker held (`threads::worker_lost`).
- [x] A phone gets a page saying eCad needs a larger screen, before the wasm is
  sent, with a button to open it anyway.
- **Gate**, under 20 MB and a first load under 10 s at 20 Mbit/s, 2026-12-25 in
  the built-in browser on this Mac: passed, 19.5 MB and 2.8 s. The line was a
  local server that sends brotli at 2.5 MB/s. Crashes were set off on purpose in
  a test copy: on the page, in a background job, in a routing helper and by
  running out of stack; each said so, and the drawing was there after Reload.
  Not tried on a real phone.

### W6: publishing

Maze's way, with its scripts copied:

- [x] `ecad-package site` makes `build/site` from `build/web`: everything but
  the page goes in `assets/`, named by its contents. `web/_headers` caches those
  for a year, and sets COOP and COEP, which W4 needs.
- [x] `web/wrangler.jsonc`: a Worker that only serves `build/site`, at
  `ecad.do.id.au`. No `www` or `workers.dev` address, as maze has: a browser
  would keep separate drawings for each.
- [x] `make deploy-web` publishes from this computer, then `web/check_site.sh`
  asks the live site for its page, script and wasm and checks their headers.
  Each push to main publishes too, by `publish-web` in
  `.github/workflows/build.yml`, once the web build and the app's tests pass.
- [x] Tried on this computer with `wrangler dev`: the sample opens, with shared
  memory and its workers.
- [x] The first publish, by hand on 2026-12-25, of a build made while W2 was
  under way. The live site passes `web/check_site.sh`.
- [x] By you: the secret `CLOUDFLARE_API_TOKEN` and the variable
  `CLOUDFLARE_ACCOUNT_ID` in this repository, as in maze's.
- [ ] A section in `using.md`: what the web version does and doesn't do, and
  where drawings are kept.

The repository can stay private: the site serves only what's built. But the
wasm, starter library and fonts become public.

## Conventions for every step

- `make check` passes with no warnings, and from W1 `make web` builds.
- The Mac app doesn't change unless the step says so.
- Don't commit unless asked. Never push. Nothing is deployed before W6.
- At the end of a step: tick it here with its numbers, add an entry to the
  progress log, and keep `CLAUDE.md`'s map right.

## Not in this plan

Accounts, drawings kept on a server, sharing by link, working together on a
drawing, and phones. The server's HTTP API (A7) isn't needed for any of W1–W6.
