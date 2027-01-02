//! The page's side of the web version's files, which is JavaScript
//! (`web/files.js`): the browser's store, its file picker, the dialogs that
//! ask for a name, and downloads.
//!
//! Files are read from the store before the window opens ([`start`]) and
//! live in memory ([`ecad_core::disk`]). What changes is handed to the page
//! a few times a second, which stores it and tells any other tab.
//!
//! A panic is told to the page too ([`tell_of_crashes`]), which says so and
//! offers to load again.

use std::path::{Path, PathBuf};

use ecad_core::disk::{self, memory::TEMPORARY};
use ecad_core::starter_library;
use ecad_core::threads;
use gpui::App;
use wasm_bindgen::prelude::*;

/// Where drawings are kept.
pub(crate) const DRAWINGS: &str = "/Drawings";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn files() -> js_sys::Array;
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn library() -> Option<js_sys::Uint8Array>;
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn listen(arrived: &JsValue, flush: &JsValue);
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn keep(path: &str, bytes: Option<js_sys::Uint8Array>);
    #[wasm_bindgen(js_namespace = ecadPage, catch)]
    async fn pick(accept: &str, many: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ecadPage, js_name = pickDrawing, catch)]
    async fn pick_drawing(title: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ecadPage, js_name = askName, catch)]
    async fn ask_name(
        title: &str,
        note: &str,
        suggested: &str,
        taken: &JsValue,
    ) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ecadPage, js_name = fetched, catch)]
    async fn fetch_file(address: &str, seconds: u32, most: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn download(name: &str, bytes: js_sys::Uint8Array);
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn crashed(message: &str);
    #[wasm_bindgen(js_namespace = ecadPage, js_name = startNew)]
    fn start_new() -> bool;
    #[wasm_bindgen(js_namespace = ecadPage)]
    fn link() -> Option<String>;
    /// In a worker, to the page that started it.
    #[wasm_bindgen(js_name = postMessage)]
    fn post_message(message: &JsValue);
}

/// Put the browser's files on the disk, and the starter library with them.
/// Before anything reads a file.
pub(crate) fn start() {
    for file in files() {
        let file = js_sys::Array::from(&file);
        if let Some(path) = file.get(0).as_string() {
            arrived(path, file.get(1));
        }
    }
    if let Err(error) = bring_library() {
        crate::problems::tell(format!("Could not bring in the starter library: {error:#}"));
    }
}

/// Have the page say so when anything panics, on its thread or a worker's.
/// Nothing unwinds in wasm, so the thread is gone, and any job it was in
/// never ends.
pub(crate) fn tell_of_crashes() {
    let logs = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        logs(info);
        let message = info.to_string();
        if threads::on_page() {
            crashed(&message);
        } else {
            threads::worker_lost();
            // `files.js` listens for this on every worker.
            let told = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&told, &"crashed".into(), &message.into());
            post_message(&told);
        }
    }));
}

/// Whether to start with a new drawing, not the last: asked for after a crash,
/// in case it's the drawing that crashes.
pub(crate) fn wants_new() -> bool {
    start_new()
}

/// The drawing the page's address asks for (`?open=`), the first time it's
/// asked: loading the page again goes on with what's kept.
pub(crate) fn linked() -> Option<String> {
    link()
}

fn arrived(path: String, bytes: JsValue) {
    let bytes = bytes.dyn_into::<js_sys::Uint8Array>().ok();
    disk::arrived(path.into(), bytes.map(|bytes| bytes.to_vec()));
}

fn bring_library() -> anyhow::Result<()> {
    let root = crate::library_update::own_library().unwrap_or_default();
    match library().map(|pack| pack.to_vec()) {
        Some(pack) => {
            crate::library_update::bring_up_to_date(&starter_library::unpack(&pack)?, &root)
        }
        None => disk::create_dir_all(&root)?,
    }
    Ok(())
}

/// Store what changes from now on, and save when the page is being left.
pub(crate) fn keep_files(cx: &App) {
    let cx = cx.to_async();
    let flush = Closure::<dyn FnMut(bool)>::new(move |leaving: bool| {
        if leaving {
            cx.update(crate::autosave_all);
        }
        for (path, bytes) in disk::take_changes() {
            let bytes = bytes.map(|bytes| js_sys::Uint8Array::from(&*bytes));
            keep(&path.to_string_lossy(), bytes);
        }
    });
    let arrived = Closure::<dyn FnMut(String, JsValue)>::new(arrived);
    listen(&arrived.into_js_value(), &flush.into_js_value());
}

/// Get the file at `address`, from another site too if it lets pages ask.
pub(crate) async fn fetched(address: &str, seconds: u32, most: usize) -> Result<Vec<u8>, String> {
    let most = u32::try_from(most).unwrap_or(u32::MAX);
    match fetch_file(address, seconds, most).await {
        Ok(bytes) => Ok(js_sys::Uint8Array::new(&bytes).to_vec()),
        Err(error) => Err(format!("{error:?}")),
    }
}

/// Ask for files of the kinds in `accept` (".kicad_mod,.kicad_sym"). They
/// are put on the disk, side by side, until the page closes.
pub(crate) async fn picked(accept: String, many: bool) -> Vec<PathBuf> {
    let Ok(files) = pick(&accept, many).await else {
        return Vec::new();
    };
    put_aside(files)
}

/// Ask for a drawing: one of those kept here, or a file.
pub(crate) async fn picked_drawing(title: String) -> Option<PathBuf> {
    let answer = pick_drawing(&title).await.ok()?;
    match answer.as_string() {
        Some(path) => Some(path.into()),
        None => put_aside(answer).into_iter().next(),
    }
}

/// Write files the page was given, as pairs of a name and bytes, in a
/// temporary folder of their own.
fn put_aside(files: JsValue) -> Vec<PathBuf> {
    let folder = Path::new(TEMPORARY).join(uuid::Uuid::new_v4().to_string());
    let Ok(files) = files.dyn_into::<js_sys::Array>() else {
        return Vec::new();
    };
    let put = |file: JsValue| {
        let file = js_sys::Array::from(&file);
        let path = folder.join(file.get(0).as_string()?);
        let bytes = file.get(1).dyn_into::<js_sys::Uint8Array>().ok()?;
        disk::write(&path, bytes.to_vec()).ok()?;
        Some(path)
    };
    files.iter().filter_map(put).collect()
}

/// Ask for a name for a file in `folder`, warning if it's taken.
pub(crate) async fn named(folder: PathBuf, suggested: String) -> Option<PathBuf> {
    let (stem, extension) = match suggested.rsplit_once('.') {
        Some((stem, extension)) => (stem.to_string(), extension.to_string()),
        None => (suggested, String::new()),
    };
    let (title, note) = if folder.starts_with(DRAWINGS) {
        (
            "Save the drawing",
            "It's kept in this browser, and downloaded so that you have a copy of your own. \
             Clearing this site's data clears what's kept here, not your copy.",
        )
    } else {
        (
            "Save to your library",
            "Your library is kept in this browser.",
        )
    };
    let path = move |name: &str| folder.join(format!("{}.{extension}", file_name(name)));
    let of = path.clone();
    let taken =
        Closure::<dyn Fn(String) -> bool>::new(move |name: String| disk::is_file(of(&name)));
    let name = ask_name(title, note, &stem, taken.as_ref()).await.ok()?;
    let name = name.as_string()?;
    (!file_name(&name).is_empty()).then(|| path(&name))
}

/// `name` as one file's name: nothing in it that reads as a folder.
fn file_name(name: &str) -> String {
    let name = name.trim().trim_start_matches('.');
    name.replace(['/', '\\'], "-")
}

/// Give the user a copy of a file.
pub(crate) fn give(name: &str, bytes: &[u8]) {
    download(name, js_sys::Uint8Array::from(bytes));
}

/// Where a drawing called `name` can be kept without writing over another.
/// One that already holds just these `bytes` will do.
pub(crate) fn place_for(name: &str, bytes: Option<&[u8]>) -> PathBuf {
    let name = match file_name(name) {
        name if name.is_empty() => "Untitled".to_string(),
        name => name,
    };
    let mut path = Path::new(DRAWINGS).join(format!("{name}.ecad"));
    let mut number = 2;
    loop {
        match disk::read(&path) {
            Ok(held) if Some(&*held) != bytes => {}
            _ => return path,
        }
        path = Path::new(DRAWINGS).join(format!("{name} {number}.ecad"));
        number += 1;
    }
}
