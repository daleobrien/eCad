//! Files: autosave, open and save (also as text), KiCad import, exports
//! (BOM, netlist, SVG, PDF, manufacturing files, STEP), printing, and upgrading
//! library files.

use super::messages::{counted, with_notes};
use super::*;
use crate::file_dialogs::{self, Pick};
use ecad_core::disk;
use ecad_core::footprints::path_for;

impl SheetView {
    pub(crate) fn autosave(&mut self) {
        let Some(path) = self.file.path().map(Path::to_path_buf) else {
            return;
        };
        if self.file.would_lose_changes(&path) {
            return;
        }
        self.file.begin_save();
        self.keep_footprints();
        let drawing = self.drawing_to_save();
        match ecad_core::document::save_drawing_as(&drawing, &path, self.file.as_text()) {
            Ok(mark) => {
                self.file.saved(mark, drawing.view.clone());
                self.message_bar.now_saved();
            }
            Err(error) => self.not_saved(&path, &error),
        }
    }

    /// [`Self::autosave`] without holding up the window: a large board takes
    /// a tenth of a second or more to put in its file's form, which is done
    /// on another thread. The file itself is written on this one, so no two
    /// saves are ever at it at once.
    pub(super) fn autosave_aside(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.path().map(Path::to_path_buf) else {
            return;
        };
        if self.file.would_lose_changes(&path) {
            return;
        }
        let turn = self.file.begin_save();
        self.keep_footprints();
        let (drawing, text) = (self.drawing_to_save(), self.file.as_text());
        let was = self.drawing.clone();
        self.file.autosave_begun();
        let ready = cx.background_executor().spawn(async move {
            let bytes = ecad_core::document::drawing_bytes(&drawing, text);
            (bytes, drawing.view.clone())
        });
        cx.spawn(async move |this, cx| {
            let (bytes, view) = ready.await;
            this.update(cx, |this, cx| {
                this.file.autosave_due();
                // Saved another way, or another drawing shown, meanwhile; or
                // the file was changed outside, which the bar asks about.
                if !this.file.is_turn(turn) || this.file.would_lose_changes(&path) {
                    cx.notify();
                    return;
                }
                let said = this.message_bar.message().cloned();
                let saved = bytes.and_then(|b| ecad_core::document::save_bytes(&b, &path));
                let saved_now = saved.is_ok();
                match saved {
                    Ok(mark) => {
                        // Changed since, or looked at elsewhere: saved again
                        // soon.
                        let now = this.capture_view();
                        let moved = !view.as_ref().is_some_and(|v| v.similar(&now));
                        this.file.saved(mark, view);
                        if moved || !Arc::ptr_eq(&this.drawing, &was) {
                            this.file.mark_dirty();
                        }
                        this.message_bar.now_saved();
                    }
                    Err(error) => this.not_saved(&path, &error),
                }
                // Drawing again is what starts the next autosave. One that
                // fails as before waits for something else to change.
                if this.message_bar.message() != said.as_ref()
                    || (saved_now && this.file.is_dirty())
                {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// [`Self::autosave`], if there's anything to save. In a browser a
    /// drawing with no file gets one, so closing the page loses nothing.
    pub(crate) fn autosave_changes(&mut self, cx: &mut Context<Self>) {
        if !self.file.is_dirty() {
            return;
        }
        #[cfg(target_family = "wasm")]
        if self.file.path().is_none() && self.library_edit.is_none() {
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
        if !self.file.wants_autosave() {
            return;
        }
        self.file.autosave_begun();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.file.autosave_due();
                    // A browser saves when it can: the page may be closed.
                    if cfg!(target_family = "wasm") {
                        let said = view.message_bar.message().cloned();
                        view.autosave_changes(cx);
                        if view.message_bar.message() != said.as_ref() {
                            cx.notify();
                        }
                    } else if view.file.is_dirty() {
                        view.autosave_aside(cx);
                    }
                    if view.file.changed_outside() {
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
        !self.file.would_lose_changes(path) && self.write_over(path)
    }

    /// [`Self::write_to`], whatever is in the file now.
    pub(crate) fn write_over(&mut self, path: &Path) -> bool {
        // Routes still settling after a move go in first.
        self.settle_now();
        self.file.begin_save();
        self.keep_footprints();
        let drawing = self.drawing_to_save();
        match ecad_core::document::save_drawing_as(&drawing, path, self.file.as_text()) {
            Ok(mark) => {
                self.file.saved_at(path, mark, drawing.view.clone());
                self.display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                self.message_bar.now_saved();
                crate::recent::add(path);
                true
            }
            Err(error) => {
                self.not_saved(path, &error);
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
        if let Some(path) = self.file.path().map(Path::to_path_buf) {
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
        self.file.save_as_text(text);
        match self.file.path().map(Path::to_path_buf) {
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
        let place = self.ask_where(cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = place.await else {
                return;
            };
            this.update(cx, |view, cx| view.save_there(&path, cx)).ok();
        })
        .detach();
    }

    /// Before another drawing takes this one's place: an edit made since
    /// [`Self::once_saved`] asked, while a file was picked, is saved too.
    fn put_away(&mut self, cx: &mut Context<Self>) {
        if self.library_edit.is_some() {
            self.end_library_edit(cx);
        }
        if self.file.is_dirty() {
            self.settle_now();
            self.autosave();
        }
    }

    /// Show a new, empty drawing in place of this one.
    pub(crate) fn new_drawing(&mut self, cx: &mut Context<Self>) {
        self.show_unsaved(Drawing::new_drawing(), "Untitled".to_string(), cx);
        self.file.mark_clean();
    }

    /// Whether this is a new drawing nothing's been done to, which a file
    /// can be opened in place of.
    pub(crate) fn is_untouched(&self) -> bool {
        self.file.path().is_none()
            && !self.file.is_dirty()
            && self.display_name == "Untitled"
            && self.library_edit.is_none()
            && !self.typing.is_on()
            && self.history.undo.is_empty()
            && self.history.redo.is_empty()
    }

    /// Whether `path` is open here: the drawing's file, put aside or not, or
    /// the library part being edited.
    pub(crate) fn shows_file(&self, path: &Path) -> bool {
        // Either may be named through a link, or from the current folder.
        let whole = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let path = whole(path);
        let edited = self.library_edit.iter().flat_map(|edit| edit.files());
        let mut here = self.file.path().into_iter().chain(edited);
        here.any(|file| whole(file) == path)
    }

    /// Show a copy of an example in place of this drawing.
    pub(super) fn show_example(&mut self, drawing: Drawing, title: String, cx: &mut Context<Self>) {
        self.show_unsaved(drawing, title, cx);
        // There's nothing of theirs in it to lose yet.
        self.file.mark_clean();
    }

    /// Show `drawing`, which has no file yet, in place of this one.
    pub(super) fn show_unsaved(&mut self, drawing: Drawing, name: String, cx: &mut Context<Self>) {
        self.put_away(cx);
        self.drawing = Arc::new(drawing);
        self.file.opened_unsaved();
        self.display_name = name;
        self.history.clear();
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
            let result = disk::read_to_string(&path)
                .map_err(Into::into)
                .and_then(|text| ecad_core::kicad::import_schematic(&text, &name));
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match result {
                        Ok(imported) => {
                            let said = with_notes(format!("{name} imported"), &imported.notes);
                            view.show_unsaved(imported.drawing, name, cx);
                            view.notice(said);
                        }
                        Err(error) => {
                            view.problem(format!("Could not import {}: {error:#}", path.display()))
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
                            let mut failed = 0usize;
                            match root.as_ref() {
                                Some(root) => {
                                    let folder = format!("Imported/{name}");
                                    let dir = root.join("Footprints").join(&folder);
                                    let _ = disk::create_dir_all(&dir);
                                    for (footprint_name, footprint) in &imported.footprints {
                                        let file = path_for(root, &folder, footprint_name);
                                        let saved =
                                            ecad_core::document::save_footprint(footprint, file);
                                        failed += usize::from(saved.is_err());
                                    }
                                }
                                None => failed = imported.footprints.len(),
                            }
                            let mut said = format!(
                                "{name} imported, with {}",
                                counted(imported.footprints.len(), "footprint")
                            );
                            if failed > 0 {
                                said += &format!(", {failed} not saved in the library");
                            }
                            let said = with_notes(said, &imported.notes);
                            view.library.entries = None;
                            view.footprint_cache.clear();
                            // The board's footprints go in the drawing too,
                            // so it opens whole without the library.
                            let mut drawing = imported.drawing;
                            drawing.footprints = imported.footprints.into_iter().collect();
                            view.show_unsaved(drawing, name, cx);
                            if failed > 0 {
                                view.problem(said);
                            } else {
                                view.notice(said);
                            }
                        }
                        Err(error) => {
                            view.problem(format!("Could not import {}: {error:#}", path.display()))
                        }
                    }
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
            self.problem(format!("Could not write {}: {error}", path.display()));
            cx.notify();
            return;
        }
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(error) = std::process::Command::new(opener).arg(&path).spawn() {
            self.problem(format!("Could not open {}: {error}", path.display()));
            cx.notify();
        }
    }

    /// The board's Gerbers, drill files and the rest, as one zip.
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
        if !output.notes.is_empty() {
            self.notice(with_notes(
                "About the manufacturing files".into(),
                &output.notes,
            ));
            cx.notify();
        }
        let files: Vec<(String, Vec<u8>)> = output
            .files
            .into_iter()
            .map(|(name, text)| (name, text.into_bytes()))
            .collect();
        let folder = file_dialogs::folder_of(self.file.path());
        let name = format!("{} manufacturing.zip", self.display_name);
        file_dialogs::export(&folder, &name, ecad_core::zip::archive(&files), cx);
    }

    /// The bare board as a solid, for a mechanical CAD.
    pub(crate) fn export_step(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints = ecad_core::footprints::found(&self.footprint_cache);
        match ecad_core::step::board(self.drawing.as_ref(), &footprints, &self.display_name) {
            Ok(step) => {
                if !step.notes.is_empty() {
                    self.notice(with_notes("About the STEP file".into(), &step.notes));
                    cx.notify();
                }
                self.export_text("step", step.text, cx);
            }
            Err(error) => {
                self.problem(format!("Could not export the board: {error:#}"));
                cx.notify();
            }
        }
    }

    /// The board as a KiCad one, with its rules in a project file beside it,
    /// to go on with there.
    pub(crate) fn export_kicad_board(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints = ecad_core::footprints::found(&self.footprint_cache);
        match ecad_core::kicad::export_board(self.drawing.as_ref(), &footprints) {
            Ok(made) => {
                if !made.notes.is_empty() {
                    self.notice(with_notes("About the KiCad board".into(), &made.notes));
                    cx.notify();
                }
                let folder = file_dialogs::folder_of(self.file.path());
                let board = (self.display_name.as_str(), made.text.into_bytes());
                file_dialogs::export_kicad_board(&folder, board, made.project.into_bytes(), cx);
            }
            Err(error) => {
                self.problem(format!("Could not export the board: {error:#}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn upgrade_library_files(&mut self, cx: &mut Context<Self>) {
        let mut parts = 0;
        let mut footprints = 0;
        let mut drawings = 0;
        let mut changed = 0;
        let mut problems: Vec<String> = Vec::new();
        if let Some(root) = crate::library_location::library_root() {
            match crate::library_update::upgrade(&root) {
                Ok(report) => {
                    parts = report.parts;
                    footprints = report.footprints;
                    drawings = report.drawings;
                    changed = report.changed;
                    for (path, error) in report.failed {
                        problems.push(format!("{}: {error}", path.display()));
                    }
                    self.library.entries = None;
                    self.footprint_cache.clear();
                }
                Err(error) => problems.push(format!("Could not re-save the library: {error:#}")),
            }
        } else {
            problems.push("There's no library folder".into());
        }

        // The drawing that is open, if its file isn't already current.
        if let Some(path) = self.file.path().map(Path::to_path_buf) {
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

        let said = format!(
            "{}, {} and {} saved again; {changed} changed",
            counted(drawings, "drawing"),
            counted(footprints, "footprint"),
            counted(parts, "part")
        );
        if problems.is_empty() {
            self.notice(said);
        } else {
            self.problem(with_notes(said, &problems));
        }
        cx.notify();
    }

    /// Prompt for a path and write `content` there (used by the exporters).
    pub(crate) fn export_text(&mut self, ext: &str, content: String, cx: &mut Context<Self>) {
        self.export_bytes(ext, content.into_bytes(), cx);
    }

    /// Ask where to save `content`, a file with extension `ext`, and write
    /// it there.
    pub(crate) fn export_bytes(&mut self, ext: &str, content: Vec<u8>, cx: &mut Context<Self>) {
        let folder = file_dialogs::folder_of(self.file.path());
        let name = format!("{}.{}", self.display_name, ext);
        file_dialogs::export(&folder, &name, content, cx);
    }

    pub(crate) fn load_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.put_away(cx);
        // Not in a browser, which would save the part where nothing sees it.
        if super::library_edit::is_part_file(path) && !cfg!(target_family = "wasm") {
            match ecad_core::document::load_part(path) {
                Ok(part) => self.edit_part_file(&part, path.to_path_buf(), cx),
                Err(error) => {
                    self.problem(format!("Could not open {}: {error:#}", path.display()));
                    cx.notify();
                }
            }
            return;
        }
        // Marked before it's read, so a save landing in between shows.
        let mark = ecad_core::file_mark::FileMark::read(path).unwrap_or_default();
        match ecad_core::document::load_drawing_noted(path) {
            Ok((drawing, note)) => {
                self.file.opened(path, mark);
                if let Some(note) = note {
                    self.notice(format!("{}: {note}", path.display()));
                }
                self.drawing = Arc::new(drawing);
                self.display_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                self.history.clear();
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
            Err(error) => self.problem(format!("Could not open {}: {error:#}", path.display())),
        }
        cx.notify();
    }

    /// Forget what belonged to the drawing shown before (the selection,
    /// drags, tools in hand, each sheet's view), for showing another.
    pub(crate) fn clear_for_drawing(&mut self) {
        self.copying.another_drawing();
        self.page_index = 0;
        self.schematic.clear();
        self.typing.drop_edit();
        self.pcb.clear_for_drawing();
        self.hand.put_down();
        self.file.drop_autosave();
        self.viewport.restore_centre = None;
        self.page_views.forget_seen();
        self.page_views.fit_all();
        self.viewport.before_fit = None;
        self.viewport.fitted = None;
        self.compare = None;
        self.timeline = Default::default();
        // Routing for the drawing that was open stops.
        self.routing.clear_for_drawing();
    }

    /// Ask for a file, and open it in a window of its own (`windows.rs`). A
    /// browser's page shows it here, once what's here is saved.
    pub(crate) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cfg!(target_family = "wasm") {
            self.once_saved(window, cx, |view, cx| view.pick_and_open(None, cx));
        } else {
            let from = window.window_handle().downcast::<Self>();
            self.pick_and_open(from, cx);
        }
    }

    fn pick_and_open(&mut self, from: Option<WindowHandle<Self>>, cx: &mut Context<Self>) {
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
                if cfg!(target_family = "wasm") {
                    this.update(app, |view, cx| view.load_path(&path, cx)).ok();
                } else {
                    crate::windows::open_path(&path, from, app).detach();
                }
            });
        })
        .detach();
    }

    /// Open the drawing on GitHub that the page's address names
    /// (`ecad_core::github_file`), as a copy kept in the browser.
    #[cfg(target_family = "wasm")]
    pub(crate) fn open_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let file = match ecad_core::github_file::GithubFile::read(link) {
            Ok(file) => file,
            Err(error) => return self.problem(format!("Could not open {link}: {error}")),
        };
        self.notice(format!("Opening {} from GitHub…", file.name()));
        let link = link.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let background = cx.background_executor().clone();
            let got = crate::examples::fetched(file.address(), background).await;
            let kept = got
                .map_err(|error| {
                    eprintln!("{error}");
                    "GitHub didn't give it. It may have moved, or be in a private repo".to_string()
                })
                .and_then(|bytes| {
                    // Nothing's kept that can't be opened.
                    ecad_core::document::read_drawing(&bytes)
                        .map_err(anyhow::Error::from)
                        .and_then(|_| Ok(keep_drawing(file.name(), bytes)?))
                        .map_err(|error| format!("{error:#}"))
                });
            this.update_in(cx, |view, window, cx| match kept {
                Ok(path) => view.once_saved(window, cx, move |view, cx| view.load_path(&path, cx)),
                Err(error) => {
                    view.problem(format!("Could not open {link}: {error}"));
                    cx.notify();
                }
            })
            .ok();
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
    keep_drawing(
        &path.file_stem().unwrap_or_default().to_string_lossy(),
        bytes,
    )
}

/// Put a drawing with those kept in the browser, beside any other called
/// `name`. Where it is, which is where it was if it's there already.
#[cfg(target_family = "wasm")]
fn keep_drawing(name: &str, bytes: Vec<u8>) -> std::io::Result<PathBuf> {
    let place = crate::web_page::place_for(name, Some(&bytes));
    if !disk::is_file(&place) {
        disk::write(&place, bytes)?;
    }
    Ok(place)
}

/// In a browser, download a drawing just saved, so that the user has a copy
/// of their own. On a desktop the file is theirs already.
pub(super) fn give_copy(path: &Path) {
    #[cfg(target_family = "wasm")]
    if let Ok(bytes) = disk::read(path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        crate::web_page::give(&name, &bytes);
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = path;
}
