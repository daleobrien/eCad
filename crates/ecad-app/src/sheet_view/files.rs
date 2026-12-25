//! Files: autosave, open and save (also as text), KiCad import, exports
//! (BOM, netlist, SVG, PDF, manufacturing files), printing, and upgrading
//! library files.

use super::*;
use crate::file_dialogs::{self, Pick};
use ecad_core::disk;

impl SheetView {
    pub(crate) fn autosave(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.would_lose_changes(&path) {
            return;
        }
        self.keep_footprints();
        let drawing = self.drawing_to_save();
        match ecad_core::document::save_drawing_as(&drawing, &path, self.save_text) {
            Ok(mark) => {
                self.file_mark = Some(mark);
                self.view_saved = drawing.view.clone();
                self.dirty = false;
            }
            Err(error) => eprintln!("autosave failed: {error:#}"),
        }
    }

    /// [`Self::autosave`], if there's anything to save. In a browser a
    /// drawing with no file gets one, so closing the page loses nothing.
    pub(crate) fn autosave_changes(&mut self, cx: &mut Context<Self>) {
        if !self.dirty {
            return;
        }
        #[cfg(target_family = "wasm")]
        if self.path.is_none() && self.library_edit.is_none() {
            let path = crate::web_page::place_for(&self.display_name, None);
            self.write_over(&path);
            crate::refresh_menus(cx);
        }
        #[cfg(not(target_family = "wasm"))]
        let _ = cx;
        self.autosave();
    }

    /// Save the drawing a moment after it changes.
    pub(crate) fn maybe_schedule_autosave(&mut self, cx: &mut Context<Self>) {
        // Changed outside, it waits until it's said which to keep.
        let waits = self.file_changed || self.autosave_scheduled;
        // In a browser a new drawing is given a file when it's saved.
        let has_place = self.path.is_some() || cfg!(target_family = "wasm");
        if !has_place || !self.dirty || waits {
            return;
        }
        self.autosave_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.autosave_scheduled = false;
                    view.autosave_changes(cx);
                    if view.file_changed {
                        cx.notify();
                    }
                })
                .ok();
            });
        })
        .detach();
    }

    // MARK: - Editing

    /// Write the drawing to `path`; true when it was saved. Not when that's
    /// its own file and something else changed it: the bar then asks.
    pub(crate) fn write_to(&mut self, path: &Path) -> bool {
        !self.would_lose_changes(path) && self.write_over(path)
    }

    /// [`Self::write_to`], whatever is in the file now.
    pub(crate) fn write_over(&mut self, path: &Path) -> bool {
        // Routes still settling after a move go in first.
        self.settle_now();
        self.keep_footprints();
        let drawing = self.drawing_to_save();
        match ecad_core::document::save_drawing_as(&drawing, path, self.save_text) {
            Ok(mark) => {
                self.file_mark = Some(mark);
                self.view_saved = drawing.view.clone();
                self.file_changed = false;
                self.path = Some(path.to_path_buf());
                self.display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                self.dirty = false;
                self.autosave_scheduled = false;
                crate::recent::add(path);
                true
            }
            Err(error) => {
                eprintln!("could not save {}: {error:#}", path.display());
                false
            }
        }
    }

    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // ⌘S while editing a library part or footprint saves that.
        if self.library_edit.is_some() {
            self.save_library_edit(cx);
            return;
        }
        if let Some(path) = self.path.clone() {
            if self.write_to(&path) {
                give_copy(&path);
                crate::refresh_menus(cx);
            }
            window.set_window_title(&format!("eCad — {}", self.display_name));
            cx.notify();
        } else {
            self.save_as(cx);
        }
    }

    /// Save in the text form (for version control), or compressed, from
    /// now on: straight away if the drawing has a file, else asking where.
    pub(crate) fn save_in_form(&mut self, text: bool, cx: &mut Context<Self>) {
        self.save_text = text;
        match self.path.clone() {
            Some(path) => {
                if self.write_to(&path) {
                    give_copy(&path);
                }
                cx.notify();
            }
            None => self.save_as(cx),
        }
    }

    pub(crate) fn save_as(&mut self, cx: &mut Context<Self>) {
        let folder = file_dialogs::folder_of(self.path.as_deref());
        let suggested = format!("{}.ecad", self.display_name);
        let receiver = file_dialogs::save_as(&folder, &suggested, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = receiver.await else {
                return;
            };
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // The dialog has asked about replacing a file.
                    if view.write_over(&path) {
                        give_copy(&path);
                        crate::refresh_menus(cx);
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Do `next`, which shows another drawing here. In a browser this one is
    /// saved first, and if it can't be, the user is asked. Elsewhere `next`
    /// is all there is to it.
    pub(crate) fn once_saved(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        if !cfg!(target_family = "wasm") {
            return next(self, cx);
        }
        self.commit_edit(cx);
        if self.library_edit.is_none() {
            self.autosave_changes(cx);
        }
        if !self.dirty {
            return next(self, cx);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Leave these changes behind?",
            Some("What you've changed here isn't saved."),
            &["Leave Them", "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, next).ok();
            }
        })
        .detach();
    }

    /// Show a new, empty drawing in place of this one.
    pub(crate) fn new_drawing(&mut self, cx: &mut Context<Self>) {
        if self.library_edit.is_some() {
            self.end_library_edit(cx);
        }
        self.drawing = Arc::new(Drawing::new_drawing());
        self.path = None;
        self.file_mark = None;
        self.file_changed = false;
        self.save_text = false;
        self.display_name = "Untitled".to_string();
        self.history.clear();
        self.dirty = false;
        self.clear_for_drawing();
        self.viewport.fits = true;
        self.fold_library_categories();
        crate::refresh_menus(cx);
        cx.notify();
    }

    pub(crate) fn import_kicad_schematic(&mut self, cx: &mut Context<Self>) {
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import a KiCad schematic (.kicad_sch)",
                kinds: ".kicad_sch",
                many: false,
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let Some(path) = picked.await.into_iter().next() else {
                return;
            };
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let Ok(text) = disk::read_to_string(&path) else {
                return;
            };
            let result = ecad_core::kicad::import_schematic(&text, &name);
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match result {
                        Ok(imported) => {
                            for note in &imported.notes {
                                eprintln!("{note}");
                            }
                            view.drawing = Arc::new(imported.drawing);
                            view.path = None;
                            view.display_name = name;
                            view.page_index = 0;
                            view.selection.clear();
                            view.board_selection.clear();
                            view.board_hover = None;
                            view.board_drag = BoardDrag::Idle;
                            view.editing = None;
                            view.drag = Drag::Idle;
                            view.history.clear();
                            view.dirty = true;
                            view.autosave_scheduled = false;
                            view.viewport.fits = true;
                            view.viewport.fitted = None;
                            view.viewport.restore_centre = None;
                            view.page_views.clear();
                            view.view_synced = None;
                            view.view_saved = None;
                            view.fold_library_categories();
                        }
                        Err(error) => {
                            eprintln!("could not import {}: {error:#}", path.display())
                        }
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Open a KiCad board (`.kicad_pcb`) as a new drawing. Its project
    /// file's rules come in if one sits beside it, and its footprints go
    /// into the library's `Footprints`, named after the board.
    pub(crate) fn import_kicad_board(&mut self, cx: &mut Context<Self>) {
        let root = crate::library_location::library_root();
        // A browser gives only the files picked: the project's rules come
        // from its file if that's picked too.
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import a KiCad board (.kicad_pcb)",
                kinds: ".kicad_pcb,.kicad_pro",
                many: cfg!(target_family = "wasm"),
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let mut paths = picked.await;
            paths.sort_by_key(|path| path.extension().is_some_and(|e| e == "kicad_pro"));
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let result = ecad_core::kicad::import_board_file(&path);
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match result {
                        Ok(imported) => {
                            let (mut written, mut failed) = (0usize, 0usize);
                            match root.as_ref() {
                                Some(root) => {
                                    let dir = root.join("Footprints");
                                    let _ = disk::create_dir_all(&dir);
                                    for (footprint_name, footprint) in &imported.footprints {
                                        let saved = ecad_core::document::write_footprint(footprint)
                                            .ok()
                                            .and_then(|bytes| {
                                                disk::write(
                                                    dir.join(format!("{footprint_name}.ecadfoot")),
                                                    bytes,
                                                )
                                                .ok()
                                            });
                                        if saved.is_some() {
                                            written += 1;
                                        } else {
                                            failed += 1;
                                        }
                                    }
                                }
                                None => eprintln!("no library folder found"),
                            }
                            eprintln!(
                                "KiCad board {name}: {written} footprints saved, {failed} failed"
                            );
                            for note in &imported.notes {
                                eprintln!("{note}");
                            }
                            view.library.entries = None;
                            view.footprint_cache.clear();
                            // The board's footprints go in the drawing too,
                            // so it opens whole without the library.
                            let mut drawing = imported.drawing;
                            drawing.footprints = imported.footprints.into_iter().collect();
                            view.drawing = Arc::new(drawing);
                            view.path = None;
                            view.display_name = name;
                            view.history.clear();
                            view.dirty = true;
                            view.clear_for_drawing();
                            view.viewport.fits = true;
                            view.fold_library_categories();
                        }
                        Err(error) => {
                            eprintln!("could not import {}: {error:#}", path.display())
                        }
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    pub(crate) fn import_kicad_symbols(&mut self, cx: &mut Context<Self>) {
        let Some(root) = crate::library_location::library_root() else {
            eprintln!("no library folder found");
            return;
        };
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import KiCad symbol libraries (.kicad_sym)",
                kinds: ".kicad_sym",
                many: true,
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let paths = picked.await;
            if paths.is_empty() {
                return;
            }
            let dir = root.join("Imported");
            let _ = disk::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            for path in paths {
                let Ok(text) = disk::read_to_string(&path) else {
                    failed += 1;
                    continue;
                };
                match ecad_core::kicad::import_symbols(&text) {
                    Ok(parts) => {
                        for imported in parts {
                            let safe = imported.filename.replace(['/', '\\'], "-");
                            let out = dir.join(format!("{safe}.ecadpart"));
                            let saved = ecad_core::document::write_part(&imported.part)
                                .ok()
                                .and_then(|bytes| disk::write(&out, bytes).ok());
                            if saved.is_some() {
                                written += 1;
                            } else {
                                failed += 1;
                            }
                        }
                    }
                    Err(error) => {
                        eprintln!("{}: {error:#}", path.display());
                        failed += 1;
                    }
                }
            }
            eprintln!("KiCad symbols: {written} imported, {failed} failed");
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.library.entries = None;
                    view.footprint_cache.clear();
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    pub(crate) fn import_kicad_footprint(&mut self, cx: &mut Context<Self>) {
        let Some(root) = crate::library_location::library_root() else {
            eprintln!("no library folder found");
            return;
        };
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import KiCad footprints (.kicad_mod)",
                kinds: ".kicad_mod",
                many: true,
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let paths = picked.await;
            if paths.is_empty() {
                return;
            }
            let dir = root.join("Footprints");
            let _ = disk::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            let mut imported = Vec::new();
            for path in paths {
                let Ok(text) = disk::read_to_string(&path) else {
                    failed += 1;
                    continue;
                };
                match ecad_core::kicad::import_footprint(&text) {
                    Ok(footprint) => {
                        let safe = footprint.name.replace(['/', ':'], "-");
                        let saved = ecad_core::document::write_footprint(&footprint)
                            .ok()
                            .and_then(|bytes| {
                                disk::write(dir.join(format!("{safe}.ecadfoot")), bytes).ok()
                            });
                        if saved.is_some() {
                            written += 1;
                            imported.push(footprint);
                        } else {
                            failed += 1;
                        }
                    }
                    Err(error) => {
                        eprintln!("{}: {error:#}", path.display());
                        failed += 1;
                    }
                }
            }
            eprintln!("KiCad footprints: {written} imported, {failed} failed");
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // What was imported takes the place of the drawing's
                    // own copies of it.
                    for footprint in &imported {
                        if ecad_core::footprints::keeps(&view.drawing, &footprint.name) {
                            ecad_core::footprints::replace(
                                Arc::make_mut(&mut view.drawing),
                                footprint,
                            );
                        }
                    }
                    view.footprint_cache.clear();
                    view.library.entries = None;
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    pub(crate) fn export_bom(&mut self, cx: &mut Context<Self>) {
        let csv = ecad_core::Bom::csv(self.drawing.as_ref());
        self.export_text("csv", csv, cx);
    }

    pub(crate) fn export_netlist(&mut self, cx: &mut Context<Self>) {
        let netlist = Netlist::new(self.drawing.as_ref());
        let text = netlist.kicad_netlist(self.drawing.as_ref(), &self.display_name);
        self.export_text("net", text, cx);
    }

    pub(crate) fn export_svg(&mut self, cx: &mut Context<Self>) {
        let Some(svg) = ecad_core::Svg::drawing_page(&self.drawing, self.page_index) else {
            return;
        };
        self.export_text("svg", svg, cx);
    }

    /// Every sheet of the drawing as a PDF, one sheet to a page.
    pub(crate) fn export_pdf(&mut self, cx: &mut Context<Self>) {
        let pdf = ecad_core::Pdf::drawing(self.drawing.as_ref());
        self.export_bytes("pdf", pdf, cx);
    }

    /// Print the drawing: write it as a PDF beside the system's temporary
    /// files and open it in the PDF viewer (Preview on macOS), whose Print
    /// command takes it from there. A browser downloads it.
    pub(crate) fn print(&mut self, cx: &mut Context<Self>) {
        if cfg!(target_family = "wasm") {
            self.export_pdf(cx);
            return;
        }
        let pdf = ecad_core::Pdf::drawing(self.drawing.as_ref());
        let path = std::env::temp_dir().join(format!("{} (print).pdf", self.display_name));
        if let Err(error) = std::fs::write(&path, pdf) {
            eprintln!("could not write {}: {error:#}", path.display());
            return;
        }
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(error) = std::process::Command::new(opener).arg(&path).spawn() {
            eprintln!("could not open {}: {error:#}", path.display());
        }
    }

    pub(crate) fn export_manufacturing(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints = ecad_core::footprints::found(&self.footprint_cache);
        let Some(output) = ecad_core::gerber::manufacturing(
            self.drawing.as_ref(),
            &footprints,
            &self.display_name,
        ) else {
            return;
        };
        for note in &output.notes {
            eprintln!("{note}");
        }
        let files = output.files.into_iter();
        file_dialogs::export_all(
            "Choose a folder for the manufacturing files",
            &format!("{} manufacturing", self.display_name),
            files
                .map(|(name, text)| (name, text.into_bytes()))
                .collect(),
            cx,
        );
    }

    pub(crate) fn upgrade_library_files(&mut self, cx: &mut Context<Self>) {
        let mut parts = 0;
        let mut footprints = 0;
        let mut drawings = 0;
        let mut changed = 0;
        let mut failed = 0;
        if let Some(root) = crate::library_location::library_root() {
            match ecad_core::document::upgrade_library(&root) {
                Ok(report) => {
                    parts = report.parts;
                    footprints = report.footprints;
                    drawings = report.drawings;
                    changed = report.changed;
                    failed = report.failed.len();
                    for (path, error) in &report.failed {
                        eprintln!("  {}: {error}", path.display());
                    }
                    self.library.entries = None;
                    self.footprint_cache.clear();
                }
                Err(error) => eprintln!("could not re-save the library: {error:#}"),
            }
        } else {
            eprintln!("no library folder found");
        }

        // The drawing that is open, if its file isn't already current.
        if let Some(path) = self.path.clone() {
            let needs_upgrade = match disk::read(&path) {
                Ok(bytes) => match ecad_core::document::inspect(&bytes) {
                    Ok(info) => {
                        info.format.as_deref() != Some(ecad_core::document::FORMAT_DRAWING)
                            || info.version != ecad_core::document::DRAWING_VERSION
                    }
                    Err(_) => true,
                },
                Err(_) => false,
            };
            if needs_upgrade {
                self.write_to(&path);
                drawings += 1;
            }
        }

        eprintln!(
            "upgrade: {drawings} drawings, {footprints} footprints, {parts} parts re-saved; \
             {changed} bytes changed; {failed} failed"
        );
        cx.notify();
    }

    /// Prompt for a path and write `content` there (used by the exporters).
    pub(crate) fn export_text(&mut self, ext: &str, content: String, cx: &mut Context<Self>) {
        self.export_bytes(ext, content.into_bytes(), cx);
    }

    /// Ask where to save `content`, a file with extension `ext`, and write
    /// it there.
    pub(crate) fn export_bytes(&mut self, ext: &str, content: Vec<u8>, cx: &mut Context<Self>) {
        let folder = file_dialogs::folder_of(self.path.as_deref());
        let name = format!("{}.{}", self.display_name, ext);
        file_dialogs::export(&folder, &name, content, cx);
    }

    pub(crate) fn load_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        // Opening a drawing mid-edit leaves the edit, unsaved, first.
        if self.library_edit.is_some() {
            self.end_library_edit(cx);
            if self.dirty {
                self.autosave();
            }
        }
        // Marked before it's read, so a save landing in between shows.
        let mark = ecad_core::file_mark::FileMark::read(path).unwrap_or_default();
        match ecad_core::document::load_drawing_noted(path) {
            Ok((drawing, note)) => {
                self.file_mark = mark;
                self.file_changed = false;
                if let Some(note) = note {
                    eprintln!("{}: {note}", path.display());
                }
                self.drawing = Arc::new(drawing);
                // Saved again the way it was.
                self.save_text = ecad_core::document::is_text_file(path);
                self.path = Some(path.to_path_buf());
                self.display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                self.history.clear();
                self.dirty = false;
                self.clear_for_drawing();
                match self.drawing.view.clone() {
                    Some(state) => self.open_view_state(&state),
                    None => {
                        self.viewport.fits = true;
                        self.fold_library_categories();
                    }
                }
                crate::recent::add(path);
                crate::refresh_menus(cx);
            }
            Err(error) => eprintln!("could not open {}: {error:#}", path.display()),
        }
        cx.notify();
    }

    /// Forget what belonged to the drawing shown before (the selection,
    /// drags, tools in hand, each sheet's view), for showing another.
    pub(crate) fn clear_for_drawing(&mut self) {
        self.page_index = 0;
        self.selection.clear();
        self.hover = None;
        self.drag = Drag::Idle;
        self.editing = None;
        self.board_selection.clear();
        self.board_hover = None;
        self.board_pad = None;
        self.net_pick = None;
        self.outline_selected = false;
        self.board_drag = BoardDrag::Idle;
        self.tool = Tool::Select;
        self.autosave_scheduled = false;
        self.viewport.restore_centre = None;
        self.view_synced = None;
        self.view_saved = None;
        self.page_views.clear();
        self.viewport.before_fit = None;
        self.viewport.fitted = None;
        self.compare = None;
        self.timeline = Default::default();
        self.branches = Default::default();
        // Routing for the drawing that was open stops.
        self.dismiss_suggestions();
        self.stop_routing();
        self.reflow = Default::default();
        self.nudge = Default::default();
    }

    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        let picked = file_dialogs::pick_drawing("Open an eCad drawing", cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = picked.await else {
                return;
            };
            #[cfg(target_family = "wasm")]
            let Ok(path) = kept_here(path) else {
                return;
            };
            cx.update(|app| {
                this.update(app, |view, cx| view.load_path(&path, cx)).ok();
            });
        })
        .detach();
    }

    // MARK: - Event handlers

    // MARK: - PCB
}

/// A picked file put with the drawings kept in the browser, so that it's
/// saved there; one of those stays as it is.
#[cfg(target_family = "wasm")]
fn kept_here(path: PathBuf) -> std::io::Result<PathBuf> {
    if path.starts_with(crate::web_page::DRAWINGS) {
        return Ok(path);
    }
    let bytes = disk::read(&path)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let place = crate::web_page::place_for(&name, Some(&bytes));
    if !disk::is_file(&place) {
        disk::write(&place, bytes)?;
    }
    Ok(place)
}

/// In a browser, download a drawing just saved, so that the user has a copy
/// of their own. On a desktop the file is theirs already.
fn give_copy(path: &Path) {
    #[cfg(target_family = "wasm")]
    if let Ok(bytes) = disk::read(path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        crate::web_page::give(&name, &bytes);
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = path;
}
