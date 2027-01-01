//! **Import ▸ Board Outline (DXF)…**: a board's edge brought in from a
//! mechanical drawing, asking which layer it's on and what its numbers are
//! in where the file leaves that open.

#[cfg(test)]
mod tests;

use super::messages::with_notes;
use super::*;
use crate::file_dialogs::{self, Pick};
use ecad_core::disk;
use ecad_core::dxf::{self, Dxf, Unit};
use ecad_core::edge_curve::bounds;
use ecad_core::edge_edit::EdgeId;

/// As many layers as are asked about by name, the largest first.
const LAYERS: usize = 6;

/// A size as a question shows it.
fn size((w, h): (f64, f64)) -> String {
    let short = |v: f64| {
        let text = format!("{v:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    format!("{} × {}", short(w), short(h))
}

impl SheetView {
    pub(crate) fn import_board_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.board_ref().is_none() {
            self.notice("Show the board first: that's what the outline goes on.");
            cx.notify();
            return;
        }
        self.commit_edit(cx);
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import a board outline (.dxf)",
                kinds: ".dxf",
                many: false,
            },
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Some(path) = picked.await.into_iter().next() {
                bring_in(&this, &path, cx).await;
            }
        })
        .detach();
    }

    /// Make the edge on `layer` of `file` the board's, as one undo, and say
    /// what came of it.
    fn place_outline(&mut self, file: &Dxf, layer: Option<&str>, unit: Unit, name: &str) {
        let (edge, mut notes) = match file.edge(layer, unit) {
            Ok(read) => read,
            Err(error) => return self.problem(format!("Could not import {name}: {error:#}")),
        };
        let changed = self.edit(|this| {
            let Some(board) = this.board_mut() else {
                return false;
            };
            notes.extend(dxf::place(board, &edge));
            true
        });
        if !changed {
            return;
        }
        // The hole or corner picked may be gone.
        self.pcb.select_edge(EdgeId::Outline);
        self.in_pcb = true;
        let box_ = bounds(&edge.outline);
        let said = format!("{name} is the board's edge, {} mm", size((box_.w, box_.h)));
        self.notice(with_notes(said, &notes));
    }
}

/// Read the DXF at `path` and make its edge the board's, asking what the
/// file doesn't say.
async fn bring_in(this: &WeakEntity<SheetView>, path: &Path, cx: &mut AsyncWindowContext) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let read = disk::read(path)
        .map_err(Into::into)
        .and_then(|bytes| Dxf::read(&bytes));
    let file = match read {
        Ok(file) => file,
        Err(error) => {
            this.update(cx, |view, cx| {
                view.problem(format!("Could not import {name}: {error:#}"));
                cx.notify();
            })
            .ok();
            return;
        }
    };
    let Some(layer) = ask_layer(&file, cx).await else {
        return;
    };
    let Some(unit) = ask_unit(&file, layer.as_deref(), cx).await else {
        return;
    };
    this.update(cx, |view, cx| {
        view.place_outline(&file, layer.as_deref(), unit, &name);
        cx.notify();
    })
    .ok();
}

/// Which layer to use, asked when more than one would do: `Some(None)` is
/// all of them together, and `None` that the user cancels.
async fn ask_layer(file: &Dxf, cx: &mut AsyncWindowContext) -> Option<Option<String>> {
    let layers = file.layers();
    let together = file.size(None);
    match layers.as_slice() {
        [] => return Some(None),
        [only] if together == Some(only.size) => return Some(Some(only.name.clone())),
        _ => {}
    }
    let shown = &layers[..layers.len().min(LAYERS)];
    let unit = match file.unit {
        Some(_) => " mm",
        None => "",
    };
    let scale = file.unit.map_or(1.0, Unit::mm);
    let label =
        |name: &str, (w, h): (f64, f64)| format!("{name} ({}{unit})", size((w * scale, h * scale)));
    let mut answers: Vec<String> = shown.iter().map(|l| label(&l.name, l.size)).collect();
    answers.push(together.map_or("All Layers Together".into(), |size| {
        label("All Layers Together", size)
    }));
    answers.push("Cancel".into());
    let picked = ask(
        "Which layer has the board's edge?",
        "Its largest loop is the outline, and those inside it are cut-outs.",
        &answers,
        cx,
    )
    .await?;
    if picked == shown.len() {
        return Some(None);
    }
    shown.get(picked).map(|layer| Some(layer.name.clone()))
}

/// What the numbers are in, asked when the file doesn't say. `None` if the
/// user cancels.
async fn ask_unit(file: &Dxf, layer: Option<&str>, cx: &mut AsyncWindowContext) -> Option<Unit> {
    // With nothing to measure, what's wrong is said as it's placed.
    let (None, Some((w, h))) = (file.unit, file.size(layer)) else {
        return Some(file.unit.unwrap_or(Unit::Millimetres));
    };
    let units = [("Millimetres", Unit::Millimetres), ("Inches", Unit::Inches)];
    let mut answers: Vec<String> = units
        .iter()
        .map(|(name, unit)| format!("{name} ({} mm)", size((w * unit.mm(), h * unit.mm()))))
        .collect();
    answers.push("Cancel".into());
    let picked = ask(
        "Is the drawing in millimetres or inches?",
        "The file doesn't say. This is how big the board would be.",
        &answers,
        cx,
    )
    .await?;
    units.get(picked).map(|(_, unit)| *unit)
}

/// Which of `answers` is picked.
async fn ask(
    question: &str,
    detail: &str,
    answers: &[String],
    cx: &mut AsyncWindowContext,
) -> Option<usize> {
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let answer = cx.update(|window, cx| {
        window.prompt(PromptLevel::Info, question, Some(detail), &answers, cx)
    });
    answer.ok()?.await.ok()
}
