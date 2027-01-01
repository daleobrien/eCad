//! Copying parts of a sheet and pasting them, here or in another drawing:
//! they go by the system's clipboard as text ([`ecad_core::clip`]). A
//! browser's page can't read that when it likes, so there they're kept in
//! the page.

use ecad_core::clip::{is_clip, Clip, Pasted};

use super::*;

/// How many changed references a notice names.
const NAMED: usize = 3;

thread_local! {
    /// What was copied last, in a browser.
    static KEPT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn write(text: String, cx: &mut App) {
    if cfg!(target_family = "wasm") {
        KEPT.set(Some(text));
    } else {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

/// The parts on the clipboard, as text, if that's what is there.
fn read(cx: &App) -> Option<String> {
    let text = if cfg!(target_family = "wasm") {
        KEPT.with_borrow(Clone::clone)
    } else {
        cx.read_from_clipboard().and_then(|item| item.text())
    };
    text.filter(|text| is_clip(text))
}

/// What telling one paste from another goes by.
pub(crate) struct Copying {
    /// Which drawing this is, for telling what was copied from it: a new one
    /// whenever another is shown.
    drawing: Uuid,
    /// What was pasted last, and how many times.
    pasted: Option<(String, u32)>,
}

impl Copying {
    pub(crate) fn new() -> Self {
        Self {
            drawing: Uuid::new_v4(),
            pasted: None,
        }
    }

    /// Another drawing is shown.
    pub(super) fn another_drawing(&mut self) {
        *self = Self::new();
    }

    /// Which paste of `text` in a row another would be, from 1.
    fn next_paste(&mut self, text: &str) -> u32 {
        match self.pasted.take() {
            Some((last, times)) if last == text => times + 1,
            _ => 1,
        }
    }
}

impl SheetView {
    /// Copy what's selected. With nothing selected the clipboard stays as it
    /// is. Whether anything was copied.
    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let found = |name: &str| self.footprint_cache.get(name).cloned().flatten();
        let (page, from) = (self.page_index, self.copying.drawing);
        let clip = Clip::of(&self.drawing, page, self.schematic.selection(), found, from);
        if clip.parts.is_empty() {
            return false;
        }
        self.copying.pasted = None;
        let copied = match clip.to_text() {
            Ok(text) => {
                write(text, cx);
                true
            }
            Err(error) => {
                self.problem(format!("Could not copy: {error:#}"));
                false
            }
        };
        cx.notify();
        copied
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = read(cx) else {
            return;
        };
        cx.notify();
        let clip = match Clip::read(&text) {
            Ok(clip) => clip,
            Err(error) => {
                self.problem(format!("Could not paste: {error:#}"));
                return;
            }
        };
        if clip.parts.is_empty() || self.page_index >= self.drawing.pages.len() {
            return;
        }
        // Each paste of the same thing is a step on from the last.
        let times = self.copying.next_paste(&text);
        let shift = self.paste_shift(&clip, times);
        // The drawing's own footprints are in it, to be kept over the clip's.
        self.keep_footprints();
        self.push_undo();
        self.file.mark_dirty();
        let (page, here) = (self.page_index, self.copying.drawing);
        let pasted = clip.paste(Arc::make_mut(&mut self.drawing), page, shift, here);
        for name in &pasted.footprints {
            self.footprint_cache.remove(name);
        }
        if let Some(said) = said(&pasted) {
            self.notice(said);
        }
        self.schematic.select(pasted.ids);
        self.typing.drop_edit();
        self.copying.pasted = Some((text, times));
    }

    /// How far a paste is from where it was copied: a grid step for each
    /// time. What's from another drawing goes to the middle of the view if
    /// it would be out of sight, or off the sheet.
    fn paste_shift(&self, clip: &Clip, times: u32) -> Pt {
        let by = |steps: u32| {
            let step = GRID_PITCH * f64::from(steps);
            Pt::new(step, -step)
        };
        let shift = by(times);
        if clip.from == Some(self.copying.drawing) {
            return shift;
        }
        let Some(middle) = clip.bounds().map(|bounds| bounds.center()) else {
            return shift;
        };
        let ecad_core::Size(w, h) = self.drawing.sheet_size;
        let sheet = Rect::new(0.0, 0.0, w, h);
        let (left, top, right, bottom) = self.panels.insets();
        let corner = |x: f32, y: f32| self.model_at(point(px(x), px(y)));
        let seen = Rect::from_corners(
            corner(left, top),
            corner(self.viewport.width - right, self.viewport.height - bottom),
        );
        let lands = Pt::new(middle.x + shift.x, middle.y + shift.y);
        if sheet.contains(lands) && seen.contains(lands) {
            return shift;
        }
        let to = Some(seen.center()).filter(|to| sheet.contains(*to));
        let to = to.unwrap_or_else(|| sheet.center());
        // A whole number of grid steps, so its pins stay on the grid.
        let over = Pt::new(to.x - middle.x, to.y - middle.y).snapped(GRID_PITCH);
        let more = by(times - 1);
        Pt::new(over.x + more.x, over.y + more.y)
    }
}

/// What the user should know of a paste: what isn't as it was copied.
fn said(pasted: &Pasted) -> Option<String> {
    let mut said = Vec::new();
    let changed = &pasted.renumbered;
    if changed.len() > NAMED {
        said.push(format!(
            "{} references were taken, so the pasted parts have new ones",
            changed.len()
        ));
    } else if !changed.is_empty() {
        let each = changed
            .iter()
            .map(|(was, now)| format!("{was} is now {now}"));
        said.push(format!(
            "Already taken: {}",
            each.collect::<Vec<_>>().join(", ")
        ));
    }
    if !pasted.differ.is_empty() {
        said.push(format!(
            "This drawing's own {} kept, which differs from the one copied",
            pasted.differ.join(", ")
        ));
    }
    (!said.is_empty()).then(|| said.join(". "))
}

#[cfg(test)]
mod tests;
