//! Files: autosave, open and save (also as text), KiCad import, exports
//! (BOM, netlist, SVG, PDF, manufacturing files), printing, and upgrading
//! library files.

use super::*;

impl SheetView {
    pub(crate) fn autosave(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.sync_view_state();
        self.keep_footprints();
        match ecad_core::document::save_drawing_as(self.drawing.as_ref(), &path, self.save_text) {
            Ok(()) => self.dirty = false,
            Err(error) => eprintln!("autosave failed: {error:#}"),
        }
    }

    /// Save the window's size and position so the next launch restores it.
    pub(crate) fn maybe_schedule_autosave(&mut self, cx: &mut Context<Self>) {
        if self.path.is_none() || !self.dirty || self.autosave_scheduled {
            return;
        }
        self.autosave_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            cx.update(|app| {
                this.update(app, |view, _cx| {
                    view.autosave_scheduled = false;
                    if view.dirty {
                        view.autosave();
                    }
                })
                .ok();
            });
        })
        .detach();
    }

    // MARK: - Editing

    /// Write the drawing to `path`; true when it was saved.
    pub(crate) fn write_to(&mut self, path: &Path) -> bool {
        // Routes still settling after a move go in first.
        self.settle_now();
        self.sync_view_state();
        self.keep_footprints();
        match ecad_core::document::save_drawing_as(self.drawing.as_ref(), path, self.save_text) {
            Ok(()) => {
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
                self.write_to(&path);
                cx.notify();
            }
            None => self.save_as(cx),
        }
    }

    pub(crate) fn save_as(&mut self, cx: &mut Context<Self>) {
        let directory = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.ecad", self.display_name);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            cx.update(|app| {
                this.update(app, |view, cx| {
                    if view.write_to(&path) {
                        crate::refresh_menus(cx);
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    pub(crate) fn import_kicad_schematic(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import a KiCad schematic (.kicad_sch)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let Ok(text) = std::fs::read_to_string(&path) else {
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
                            view.undo.clear();
                            view.redo.clear();
                            view.dirty = true;
                            view.autosave_scheduled = false;
                            view.fits = true;
                            view.restore_centre = None;
                            view.page_views.clear();
                            view.view_synced = None;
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
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import a KiCad board (.kicad_pcb)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported")
                .to_string();
            let Ok(text) = std::fs::read_to_string(&path) else {
                eprintln!("could not read {}", path.display());
                return;
            };
            let result = ecad_core::kicad::import_board(&text, &name).map(|mut imported| {
                let project = std::fs::read_to_string(path.with_extension("kicad_pro")).ok();
                let custom = std::fs::read_to_string(path.with_extension("kicad_dru")).ok();
                if let Some(project) = project {
                    if let Err(error) = imported.add_rules(&project, custom.as_deref()) {
                        imported
                            .notes
                            .push(format!("the project file's rules: {error:#}"));
                    }
                }
                imported.name_footprints_after(&name);
                imported
            });
            cx.update(|app| {
                this.update(app, |view, cx| {
                    match result {
                        Ok(imported) => {
                            let (mut written, mut failed) = (0usize, 0usize);
                            match root.as_ref() {
                                Some(root) => {
                                    let dir = root.join("Footprints");
                                    let _ = std::fs::create_dir_all(&dir);
                                    for (footprint_name, footprint) in &imported.footprints {
                                        let saved = ecad_core::document::write_footprint(footprint)
                                            .ok()
                                            .and_then(|bytes| {
                                                std::fs::write(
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
                            view.library = None;
                            view.footprint_cache.clear();
                            // The board's footprints go in the drawing too,
                            // so it opens whole without the library.
                            let mut drawing = imported.drawing;
                            drawing.footprints = imported.footprints.into_iter().collect();
                            view.drawing = Arc::new(drawing);
                            view.path = None;
                            view.display_name = name;
                            view.undo.clear();
                            view.redo.clear();
                            view.dirty = true;
                            view.clear_for_drawing();
                            view.fits = true;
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
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import KiCad symbol libraries (.kicad_sym)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let dir = root.join("Imported");
            let _ = std::fs::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            for path in paths {
                let Ok(text) = std::fs::read_to_string(&path) else {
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
                                .and_then(|bytes| std::fs::write(&out, bytes).ok());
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
                    view.library = None;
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
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import KiCad footprints (.kicad_mod)".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let dir = root.join("Footprints");
            let _ = std::fs::create_dir_all(&dir);
            let mut written = 0usize;
            let mut failed = 0usize;
            let mut imported = Vec::new();
            for path in paths {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    failed += 1;
                    continue;
                };
                match ecad_core::kicad::import_footprint(&text) {
                    Ok(footprint) => {
                        let safe = footprint.name.replace(['/', ':'], "-");
                        let saved = ecad_core::document::write_footprint(&footprint)
                            .ok()
                            .and_then(|bytes| {
                                std::fs::write(dir.join(format!("{safe}.ecadfoot")), bytes).ok()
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
                    view.library = None;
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
        let drawing = self.drawing.clone();
        let page_index = self.page_index;
        let Some(page) = drawing.pages.get(page_index) else {
            return;
        };
        let hopped = drawing.hop_overs.then(|| ecad_core::hops::with_hops(page));
        let svg = ecad_core::Svg::page(
            drawing.sheet_size,
            hopped.as_ref().unwrap_or(page),
            drawing.title_block.as_ref(),
            page_index,
            drawing.pages.len(),
            &drawing.off_page_nets(),
        );
        self.export_text("svg", svg, cx);
    }

    /// Every sheet of the drawing as a PDF, one sheet to a page.
    pub(crate) fn export_pdf(&mut self, cx: &mut Context<Self>) {
        let pdf = ecad_core::Pdf::drawing(self.drawing.as_ref());
        self.export_bytes("pdf", pdf, cx);
    }

    /// Print the drawing: write it as a PDF beside the system's temporary
    /// files and open it in the PDF viewer (Preview on macOS), whose Print
    /// command takes it from there.
    pub(crate) fn print(&mut self, _cx: &mut Context<Self>) {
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
        let footprints: HashMap<String, Footprint> = self
            .footprint_cache
            .iter()
            .filter_map(|(name, found)| found.clone().map(|f| (name.clone(), f)))
            .collect();
        let Some(output) = ecad_core::gerber::manufacturing(
            self.drawing.as_ref(),
            &footprints,
            &self.display_name,
        ) else {
            return;
        };
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose a folder for the manufacturing files".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |_this, _cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            for (name, content) in &output.files {
                if let Err(error) = std::fs::write(dir.join(name), content.as_bytes()) {
                    eprintln!("could not write {name}: {error:#}");
                }
            }
            for note in &output.notes {
                eprintln!("{note}");
            }
        })
        .detach();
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
                    self.library = None;
                    self.footprint_cache.clear();
                }
                Err(error) => eprintln!("could not re-save the library: {error:#}"),
            }
        } else {
            eprintln!("no library folder found");
        }

        // The drawing that is open, if its file isn't already current.
        if let Some(path) = self.path.clone() {
            let needs_upgrade = match std::fs::read(&path) {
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
        let directory = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.{}", self.display_name, ext);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            if let Err(error) = std::fs::write(&path, &content) {
                eprintln!("could not write {}: {error:#}", path.display());
            }
            cx.update(|app| {
                this.update(app, |_view, cx| cx.notify()).ok();
            });
        })
        .detach();
    }

    pub(crate) fn load_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        // Opening a drawing mid-edit leaves the edit, unsaved, first.
        if self.library_edit.is_some() {
            self.end_library_edit(cx);
            if self.dirty {
                self.autosave();
            }
        }
        match ecad_core::document::load_drawing_noted(path) {
            Ok((drawing, note)) => {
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
                self.undo.clear();
                self.redo.clear();
                self.dirty = false;
                self.clear_for_drawing();
                match self.drawing.view.clone() {
                    Some(state) => self.apply_view_state(&state),
                    None => {
                        self.fits = true;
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
        self.routing = false;
        self.placing_via = false;
        self.via_cursor = None;
        self.route_pending.clear();
        self.route_cursor = None;
        self.draft_tool = None;
        self.draft_points.clear();
        self.draft_cursor = None;
        self.autosave_scheduled = false;
        self.restore_centre = None;
        self.view_synced = None;
        self.page_views.clear();
        self.fit_undo = None;
        self.compare = None;
        self.timeline = None;
        self.branches = Default::default();
        // Routing for the drawing that was open stops.
        self.dismiss_suggestions();
        self.stop_routing();
        self.reflow = Default::default();
        self.nudge = Default::default();
    }

    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open an eCad drawing".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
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
