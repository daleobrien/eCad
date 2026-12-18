//! Tab and Shift-Tab between the cards' fields. Each field the cards draw
//! registers itself here (what it edits and how to start editing it), in
//! the order drawn, which is the order down the panels. While one is being
//! typed into, Tab keeps what was typed and moves to the next field (Shift-
//! Tab the one before), with its text selected; from the last it wraps to
//! the first. A field that isn't a card's (a label on the sheet, the find
//! box) doesn't take part.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

/// How to start editing a field.
type StartEdit = Rc<dyn Fn(&mut SheetView, &mut Context<SheetView>)>;

/// The fields drawn last time, in order.
#[derive(Default)]
pub(crate) struct TabStops(RefCell<Vec<(EditTarget, StartEdit)>>);

impl SheetView {
    /// Register the field editing `target` as the next tab stop, `start`
    /// beginning its edit. Called while drawing it.
    pub(crate) fn tab_stop(
        &self,
        target: EditTarget,
        start: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
    ) {
        let mut stops = self.tab_stops.0.borrow_mut();
        if !stops.iter().any(|(t, _)| *t == target) {
            stops.push((target, Rc::new(start)));
        }
    }

    /// Forget the fields drawn last time, before drawing again.
    pub(super) fn clear_tab_stops(&mut self) {
        self.tab_stops.0.get_mut().clear();
    }

    /// Tab (or Shift-Tab, `back`) while a card's field is being edited:
    /// keep what was typed and start on the next field. Whether it did.
    pub(super) fn tab_to_field(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let Some(current) = self.editing.as_ref().map(|e| e.target) else {
            return false;
        };
        let (next, start) = {
            let stops = self.tab_stops.0.borrow();
            let targets: Vec<EditTarget> = stops.iter().map(|(t, _)| *t).collect();
            let Some(at) = next_stop(&targets, current, back) else {
                return false;
            };
            (targets[at], stops[at].1.clone())
        };
        self.commit_edit(cx);
        start(self, cx);
        if let Some(edit) = self.editing.as_mut().filter(|e| e.target == next) {
            edit.buffer.select_all();
        }
        self.caret_on = true;
        cx.notify();
        true
    }
}

/// Where Tab goes from `current` among `targets`: the next one, or with
/// `back` the one before, wrapping round. None when `current` isn't one of
/// them or there's nowhere else to go.
fn next_stop<T: PartialEq>(targets: &[T], current: T, back: bool) -> Option<usize> {
    let at = targets.iter().position(|t| *t == current)?;
    let n = targets.len();
    if n < 2 {
        return None;
    }
    Some(if back { (at + n - 1) % n } else { (at + 1) % n })
}

#[cfg(test)]
mod tests {
    use super::next_stop;

    #[test]
    fn tab_goes_to_the_next_field_and_wraps() {
        let fields = ["scale", "width", "height"];
        assert_eq!(next_stop(&fields, "scale", false), Some(1));
        assert_eq!(next_stop(&fields, "height", false), Some(0));
    }

    #[test]
    fn shift_tab_goes_back_and_wraps() {
        let fields = ["scale", "width", "height"];
        assert_eq!(next_stop(&fields, "width", true), Some(0));
        assert_eq!(next_stop(&fields, "scale", true), Some(2));
    }

    #[test]
    fn a_field_on_its_own_or_not_a_stop_goes_nowhere() {
        assert_eq!(next_stop(&["scale"], "scale", false), None);
        assert_eq!(next_stop(&["scale", "width"], "label", false), None);
    }
}
