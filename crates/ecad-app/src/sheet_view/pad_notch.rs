//! Pads clear of holes. A footprint whose bare holes come within one of
//! its copper pads (a reversible hot-swap socket, say) shows it in the
//! placement's details, with **Notch pads clear of holes**: a round notch
//! is cut out of each such pad round the hole, the hole's radius plus the
//! fab's least gap from a hole to copper, and the footprint is saved to the
//! library, so every placement of it (on any board) is cleared.

use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;

/// What notching a footprint's pads clear of its holes did: the footprint,
/// and what to say.
#[derive(Default)]
pub(crate) struct NotchNote(Option<(String, String)>);

impl SheetView {
    /// How much copper must keep clear of a hole: the fab's least gap from
    /// a hole to a track.
    fn hole_clearance(&self) -> f64 {
        self.board_ref()
            .map(|board| board.limits().hole_track)
            .unwrap_or(0.3)
    }

    /// The card in a placement's details for footprint `name` when its
    /// holes come within its pads: how many, and the button to notch them.
    pub(crate) fn notch_row(&self, name: &str, cx: &mut Context<Self>) -> Option<Div> {
        let Some(Some(footprint)) = self.footprint_cache.get(name) else {
            return None;
        };
        let clearance = self.hole_clearance();
        let over = footprint.pads_over_holes(clearance);
        let mut pads: Vec<usize> = over.iter().map(|(pad, ..)| *pad).collect();
        pads.dedup();
        let note = self
            .notch_note
            .0
            .as_ref()
            .filter(|(of, _)| of == name)
            .map(|(_, note)| note.clone());
        if pads.is_empty() && note.is_none() {
            return None;
        }
        let (mut row, open) = self.details_card("notch-card", "Pads near holes", None, None, cx);
        if !open {
            return Some(row);
        }
        if !pads.is_empty() {
            let text = match pads.len() {
                1 => format!("A pad comes within {clearance:.2} mm of a hole."),
                n => format!("{n} pads come within {clearance:.2} mm of a hole."),
            };
            let name = name.to_string();
            row = row
                .child(quiet(text))
                .child(div().flex().child(action_button(
                    cx,
                    "notch-pads",
                    "Notch pads clear of holes",
                    false,
                    move |this, cx| this.notch_footprint(&name, cx),
                )));
        }
        if let Some(note) = note {
            row = row.child(quiet(note));
        }
        Some(row)
    }

    /// Notch footprint `name`'s pads clear of its holes and save it to the
    /// library.
    fn notch_footprint(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(Some(footprint)) = self.footprint_cache.get(name) else {
            return;
        };
        let mut footprint = footprint.clone();
        let done = footprint.notch_pads_clear_of_holes(self.hole_clearance());
        let path = crate::library_location::library_root()
            .and_then(|root| ecad_core::footprints::path_of(&root, name));
        let note = match path {
            None => format!("Couldn't find {name} in the library to save it."),
            Some(path) => match ecad_core::document::save_footprint(&footprint, &path) {
                Err(error) => format!("Couldn't save {name}: {error:#}"),
                Ok(()) => {
                    // The drawing's own copy is the one notched.
                    if self.drawing.footprints.contains_key(name) {
                        Arc::make_mut(&mut self.drawing)
                            .footprints
                            .insert(name.to_string(), footprint.clone());
                    }
                    self.footprint_cache
                        .insert(name.to_string(), Some(footprint));
                    // Work the copper out afresh with the notches.
                    self.forget_derived();
                    let notched = match done.notched {
                        1 => "Notched 1 pad".to_string(),
                        n => format!("Notched {n} pads"),
                    };
                    let not = match done.not {
                        0 => String::new(),
                        1 => "; 1 has a hole under its middle, so was left".into(),
                        n => format!("; {n} have a hole under their middle, so were left"),
                    };
                    format!("{notched} in {name}{not}. Saved to the library.")
                }
            },
        };
        self.notch_note.0 = Some((name.to_string(), note));
        cx.notify();
    }
}
