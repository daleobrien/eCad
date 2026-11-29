//! Pins left open on purpose. With the Not Connected tool on, clicking a
//! pin's free end puts a ✕ on it (or takes it off); a lone pin's details have
//! the same choice. The design check leaves marked pins alone.

use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::no_connect;

impl SheetView {
    /// Turn the Not Connected tool on or off.
    pub(crate) fn set_no_connect_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            self.cancel_placing();
            self.set_wire_mode(false, cx);
            self.pan_mode = false;
        }
        self.no_connect_mode = on;
        cx.notify();
    }

    /// Mark the pin whose free end is near `p` not connected, or clear its
    /// mark.
    pub(crate) fn no_connect_click(&mut self, p: Pt, cx: &mut Context<Self>) {
        let reach = (1.5 * PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        let hit = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| no_connect::pin_end_at(page, p, reach));
        if let Some((part, item)) = hit {
            self.toggle_no_connect(part, item, cx);
        }
    }

    /// The choice between a pin being wired as usual and left open (✕), for
    /// `pin`, item `item` of part `part`.
    pub(crate) fn no_connect_chooser(
        &self,
        part: Uuid,
        item: usize,
        pin: &Primitive,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let choices = vec![
            Choice::text("Normal", false).tip("The pin is meant to be wired"),
            Choice::text("✕ Not connected", true)
                .tip("The pin is left open on purpose; Check Design skips it"),
        ];
        chooser(
            cx,
            "no-connect",
            choices,
            pin.no_connect == Some(true),
            move |this, open, cx| {
                let marked = this
                    .drawing
                    .pages
                    .get(this.page_index)
                    .and_then(|page| page.parts.iter().find(|p| p.id == part))
                    .and_then(|p| p.items.get(item))
                    .is_some_and(|pin| pin.no_connect == Some(true));
                if marked != open {
                    this.toggle_no_connect(part, item, cx);
                }
            },
        )
    }

    fn toggle_no_connect(&mut self, part: Uuid, item: usize, cx: &mut Context<Self>) {
        self.push_undo();
        if let Some(page) = self.page_mut() {
            no_connect::toggle(page, part, item);
        }
        cx.notify();
    }
}
