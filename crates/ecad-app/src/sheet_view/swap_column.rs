//! The Swap column of a part's Pins card: a box on each pin with the letter
//! of the set it trades places in, or – when it stays put. Clicking one
//! lists the sets to choose from and a new one; shift-clicking another then
//! puts the pins between in the same set. A letter is its set's colour, as
//! the set's pins are on the sheet, and grey when its pin
//! can't trade after all, and its tooltip says why. Above the pins, a check
//! box has them swap together with those of the part back to back with this
//! one on the board; under them, the units it trades with. See
//! [`ecad_core::swaps`].

use super::cards::small_icon;
use super::help::help_tip;
use super::pins::drop_list;
use super::rules_panel::quiet;
use super::*;
use crate::settings::canvas::swap_set;

use ecad_core::model::unit_letter;
use ecad_core::swaps;
use ecad_core::units::{group_id, group_of, members};
use ecad_core::PinType;

/// The width of a swap box.
const SWAP_W: f32 = 32.0;

/// What the Swap column shows for a part's pins.
pub(super) struct SwapColumn {
    sets: Vec<Vec<i32>>,
    /// The pins that can really trade, each with its set.
    can: HashMap<i32, usize>,
    twin: Option<Twin>,
}

/// The part back to back with another on the board, paired with it.
struct Twin {
    name: String,
    /// Its pin under each of the other's.
    under: HashMap<i32, i32>,
    sets: Vec<Vec<i32>>,
}

impl SwapColumn {
    /// How many of `pins` can trade.
    pub(super) fn count(&self, pins: &[(usize, &Primitive)]) -> usize {
        pins.iter()
            .filter(|(_, pin)| self.can.contains_key(&pin.number))
            .count()
    }

    /// The tooltip of pin `pin`'s box: its title, and more.
    fn tip(&self, pin: i32) -> (String, String) {
        let Some(set) = swaps::set_of(&self.sets, pin) else {
            return (
                "Stays put".into(),
                "Auto-routing won't swap this pin. Click to put it in a set with others that do the same job.".into(),
            );
        };
        let title = format!("Set {}", letter(set));
        let under = self
            .twin
            .as_ref()
            .map(|twin| (&twin.name, twin.under.get(&pin), &twin.sets));
        let more = match under {
            _ if self.sets[set].len() < 2 => {
                "Needs another pin in its set to trade with. Shift-click one to add the pins up to it."
                    .into()
            }
            Some((name, None, _)) => {
                format!("Can't trade: no pin of {name}, back to back with this part, is under it.")
            }
            Some((name, Some(&n), sets)) if swaps::set_of(sets, n).is_none() => format!(
                "Can't trade: {name}'s pin {n} is under it and stays put. Put pin {n} in this set too."
            ),
            Some((name, Some(&n), _)) if !self.can.contains_key(&pin) => {
                format!("Can't trade: {name}'s pin {n} is under it, and has no pin to trade with.")
            }
            Some((name, Some(&n), _)) => {
                format!("Auto-routing can swap it with the set's other pins, and {name}'s pin {n} under it goes along.")
            }
            None => "Auto-routing can swap it with the set's other pins. Shift-click another pin to add the pins up to it."
                .into(),
        };
        (title, more)
    }
}

/// Set `index`'s letter: A, B, C…
fn letter(index: usize) -> String {
    unit_letter(u8::try_from(index + 1).unwrap_or(u8::MAX))
}

/// The column's name.
pub(super) fn heading() -> Stateful<Div> {
    div()
        .id("pins-swap-heading")
        .flex_none()
        .w(px(SWAP_W))
        .whitespace_nowrap()
        .child("Swap")
        .tooltip(help_tip(
            "Swap",
            "Pins with the same letter do the same job, so auto-routing can swap them to route \
             the board better: Improve and Combine do when pins are on under May change, in \
             Route's Options. Choose a pin's set, then shift-click another pin to put the ones \
             between in it too; power, ground and unconnected pins are passed over.",
        ))
}

/// Whether a run of pins put in a set takes this one in.
fn joins_a_run(pin: &Primitive) -> bool {
    !matches!(
        pin.pin_type,
        Some(PinType::Power | PinType::Ground | PinType::NoConnect)
    )
}

/// The pins the swap boxes have to do with, each its part and item.
#[derive(Default)]
pub(crate) struct SwapMenu {
    /// The one whose list of sets is open.
    open: Option<(Uuid, usize)>,
    /// The one whose set was chosen last, which a shift-click fills from.
    from: Option<(Uuid, usize)>,
}

impl SheetView {
    /// What the Swap column shows for `part`: none for a library part being
    /// edited, or one whose two ends trade anyway.
    pub(super) fn swap_column(&self, part: &Part) -> Option<SwapColumn> {
        part.info.as_ref()?;
        let group = group_id(part);
        let own = swaps::has_own_sets(&self.drawing, group);
        let sets = swaps::swap_sets(&self.drawing, group);
        if self.edited_part().is_some() || (!own && !sets.is_empty()) {
            return None;
        }
        let twins = self.twins();
        let can = swaps::swappable(&self.drawing, &twins)
            .remove(&part.id)
            .unwrap_or_default();
        let twin = twins.get(&group).map(|(twin, map)| Twin {
            name: self.group_reference(*twin),
            under: map.clone(),
            sets: swaps::swap_sets(&self.drawing, *twin),
        });
        Some(SwapColumn { sets, can, twin })
    }

    fn group_reference(&self, group: Uuid) -> String {
        members(&self.drawing, group)
            .first()
            .and_then(|p| p.info.as_ref())
            .map_or_else(|| "?".into(), |info| info.reference())
    }

    /// The box with the set of `pin`, item `item` of part `part`, and its
    /// list of sets when open.
    pub(super) fn swap_box(
        &self,
        column: &SwapColumn,
        part: Uuid,
        item: usize,
        pin: &Primitive,
        cx: &mut Context<Self>,
    ) -> Div {
        let current = swaps::set_of(&column.sets, pin.number);
        let open = self.swap_menu.open == Some((part, item));
        let (title, more) = column.tip(pin.number);
        // Its set's colour, as the pin has on the sheet; grey if it can't.
        let color = match column.can.get(&pin.number) {
            Some(&set) => swap_set(set),
            None => rgb(palette::TEXT_SUBTLE),
        };
        let shown = current.map_or("–".to_string(), letter);
        let view = cx.entity().downgrade();
        let button = div()
            .id(("pin-swap", item))
            .w(px(SWAP_W))
            .py(px(1.0))
            .flex()
            .justify_center()
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .bg(rgb(palette::WHITE))
            .hover(|style| style.bg(rgb(palette::HOVER_BG)))
            .text_color(color)
            .when(current.is_some(), |d| d.font_weight(FontWeight::SEMIBOLD))
            .role(gpui::Role::Button)
            .aria_label(format!("Pin {} swaps: {title}", pin.number))
            .tooltip(help_tip(title, more))
            .child(shown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.click_swap_box(part, item, ev.modifiers.shift, cx);
                }),
            )
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                let _ = view.update(cx, |this, cx| this.click_swap_box(part, item, false, cx));
            });
        let menu = open.then(|| {
            let mut list = drop_list(cx, |this| this.swap_menu.open = None);
            let sets = column.sets.iter().enumerate().map(|(i, set)| {
                let count = match set.len() {
                    1 => "1 pin".to_string(),
                    n => format!("{n} pins"),
                };
                (format!("Set {}", letter(i)), count, Some(i))
            });
            let next = column.sets.len();
            let choices = std::iter::once(("Stays put".to_string(), String::new(), None))
                .chain(sets)
                .chain([(
                    format!("New set {}", letter(next)),
                    String::new(),
                    Some(next),
                )]);
            for (row, (name, count, to)) in choices.enumerate() {
                list = list.child(
                    div()
                        .id(("pin-swap-choice", row))
                        .flex()
                        .items_center()
                        .px(px(10.0))
                        .py(px(3.0))
                        .text_sm()
                        .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                        .when(to == current, |d| d.bg(rgb(palette::ACTIVE_BG)))
                        .child(
                            div()
                                .flex_1()
                                .when_some(to, |d, set| {
                                    d.text_color(swap_set(set))
                                        .font_weight(FontWeight::SEMIBOLD)
                                })
                                .child(name),
                        )
                        .child(quiet(count))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                cx.stop_propagation();
                                this.choose_swap_set(part, item, to, cx);
                            }),
                        ),
                );
            }
            deferred(
                anchored()
                    .anchor(gpui::Anchor::TopRight)
                    .snap_to_window()
                    .child(list),
            )
            .with_priority(1)
        });
        div()
            .flex_none()
            .w(px(SWAP_W))
            .flex()
            .flex_col()
            .items_end()
            .child(button)
            .children(menu)
    }

    /// Open the list of sets for pin `item` of `part`, or shut it; with
    /// `shift`, put the pins up to it in the set of the one chosen last.
    pub(super) fn click_swap_box(
        &mut self,
        part: Uuid,
        item: usize,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        match self.swap_menu.from.filter(|&(of, _)| shift && of == part) {
            Some((_, from)) => self.fill_swap_set(part, from, item, cx),
            None => {
                let (menu, pin) = (&mut self.swap_menu, Some((part, item)));
                menu.open = if menu.open == pin { None } else { pin };
            }
        }
        cx.notify();
    }

    /// Put pin `item` of `part` in set `to`, as chosen from its list.
    pub(super) fn choose_swap_set(
        &mut self,
        part: Uuid,
        item: usize,
        to: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.swap_menu.open = None;
        self.put_pins_in_set(part, &[item], to, cx);
        self.swap_menu.from = Some((part, item));
        cx.notify();
    }

    /// A check box pairing `part` with the part back to back with it on the
    /// board, so their pins swap together: when there is one, and either has
    /// pins that swap.
    pub(super) fn pair_check(&self, part: &Part, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.edited_part().is_some() {
            return None;
        }
        let group = group_id(part);
        let found = self.back_to_back();
        let twin = found.get(&group)?.0;
        if ![group, twin]
            .iter()
            .any(|&g| swaps::has_own_sets(&self.drawing, g))
        {
            return None;
        }
        let on = swaps::is_paired(&self.drawing, group, twin);
        let name = self.group_reference(twin);
        let label = format!("Swap together with {name}");
        let more = format!(
            "{name} is back to back with this part: on the board's other face, their pads on \
             one another. Ticked, a pin here swaps only along with {name}'s pin under it, and \
             choosing sets here gives {name} matching ones. Clear, each part's pins swap on \
             their own."
        );
        let view = cx.entity().downgrade();
        Some(
            div()
                .id("pins-pair")
                .flex()
                .items_center()
                .gap(px(6.0))
                .py(px(2.0))
                .text_sm()
                .cursor_pointer()
                .role(gpui::Role::CheckBox)
                .aria_label(label.clone())
                .aria_selected(on)
                .tooltip(help_tip(label.clone(), more))
                .child(
                    div()
                        .flex_none()
                        .size(px(16.0))
                        .p(px(1.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(rgb(if on { palette::ACCENT } else { palette::BORDER }))
                        .bg(rgb(if on { palette::ACCENT } else { palette::WHITE }))
                        .children(on.then(|| small_icon(Icon::Check, 12.0, rgb(palette::WHITE)))),
                )
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.set_swap_pair(group, !on, cx);
                    }),
                )
                .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                    let _ = view.update(cx, |this, cx| this.set_swap_pair(group, !on, cx));
                }),
        )
    }

    /// Have physical part `group` swap together with the one back to back
    /// with it, or on its own, as one undo.
    fn set_swap_pair(&mut self, group: Uuid, on: bool, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let found = self.back_to_back();
        if let Some(twin) = found.get(&group) {
            self.edit(|this| swaps::set_paired(Arc::make_mut(&mut this.drawing), group, twin, on));
        }
        cx.notify();
    }

    /// What else of `part` trades places, as quiet lines.
    pub(super) fn swap_facts(&self, part: &Part) -> Vec<AnyElement> {
        if part.info.is_none() || self.edited_part().is_some() {
            return Vec::new();
        }
        let drawing = &self.drawing;
        let group = group_id(part);
        let mut out = Vec::new();
        if !swaps::has_own_sets(drawing, group) && !swaps::swap_sets(drawing, group).is_empty() {
            out.push(quiet("Its two ends can trade places.".into()).into_any_element());
        }
        let gates: Vec<String> = members(drawing, group)
            .into_iter()
            .filter(|other| swaps::gate_pairs(part, other).is_some())
            .filter_map(|other| other.unit.as_ref())
            .map(|u| match u.name.as_str() {
                "" => unit_letter(u.number),
                name => name.to_string(),
            })
            .collect();
        if !gates.is_empty() {
            let text = format!("Can trade places with unit {}.", gates.join(", "));
            out.push(quiet(text).into_any_element());
        }
        out
    }

    /// Put pin `to` of `part` and those listed between it and pin `from`
    /// in `from`'s set, passing over pins that carry power or nothing.
    fn fill_swap_set(&mut self, part: Uuid, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(found) = self
            .drawing
            .pages
            .iter()
            .flat_map(|p| &p.parts)
            .find(|p| p.id == part)
        else {
            return;
        };
        let Some(start) = found.items.get(from) else {
            return;
        };
        let sets = swaps::swap_sets(&self.drawing, group_id(found));
        let set = swaps::set_of(&sets, start.number);
        let items: Vec<usize> = (from.min(to)..=from.max(to))
            .filter(|&i| {
                found.items.get(i).is_some_and(|item| {
                    item.kind == PrimitiveKind::Pin && (i == from || i == to || joins_a_run(item))
                })
            })
            .collect();
        self.swap_menu.open = None;
        self.put_pins_in_set(part, &items, set, cx);
        self.swap_menu.from = Some((part, to));
    }

    /// Put the pins `items` of `part` in set `to` (see
    /// [`swaps::put_in_set`]), and the pins under them on its twin in the
    /// matching set, as one undo.
    fn put_pins_in_set(
        &mut self,
        part: Uuid,
        items: &[usize],
        to: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        let Some(group) = group_of(&self.drawing, part) else {
            return;
        };
        let units = members(&self.drawing, group);
        let pins: Vec<i32> = units
            .iter()
            .filter(|unit| unit.id == part)
            .flat_map(|unit| items.iter().filter_map(|&i| unit.items.get(i)))
            .map(|pin| pin.number)
            .collect();
        let before = swaps::swap_sets(&self.drawing, group);
        let mut sets = before.clone();
        swaps::put_in_set(&mut sets, &pins, to);
        if sets == before {
            return;
        }
        let twin = self
            .twins()
            .get(&group)
            .map(|(twin, map)| (*twin, swaps::twin_sets(&sets, map)));
        self.edit(|this| {
            let drawing = Arc::make_mut(&mut this.drawing);
            let mut changed = swaps::set_sets(drawing, group, sets);
            if let Some((twin, sets)) = twin {
                changed |= swaps::set_sets(drawing, twin, sets);
            }
            changed
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use ecad_core::model::PartInfo;
    use gpui::TestAppContext;

    use super::*;

    /// A chip with pins 1 to 6, pin 3 its ground.
    fn chip() -> Drawing {
        let items = (1..=6).map(|n| {
            let y = f64::from(n) * 10.0;
            let points = vec![Pt::new(0.0, y), Pt::new(10.0, y)];
            let mut pin = Primitive::new(PrimitiveKind::Pin, points);
            pin.number = n;
            pin.pin_type = Some(match n {
                3 => PinType::Ground,
                _ => PinType::Bidirectional,
            });
            pin
        });
        let info = PartInfo {
            prefix: "U".into(),
            ..PartInfo::default()
        };
        let part = Part::new(items.collect(), Some(info));
        let mut drawing = Drawing::default();
        let mut page = ecad_core::model::Page::new("1");
        page.parts.push(part);
        drawing.pages = vec![page];
        drawing
    }

    #[gpui::test]
    fn a_new_set_is_started_and_filled_with_a_shift_click(cx: &mut TestAppContext) {
        let drawing = chip();
        let part = drawing.pages[0].parts[0].id;
        let view = cx.new(|cx| SheetView::new(drawing, "chip".into(), None, cx));
        let sets = |view: &SheetView| swaps::swap_sets(&view.drawing, part);
        view.update(cx, |view, cx| {
            // With no set chosen yet, a shift-click opens the list too.
            view.click_swap_box(part, 0, true, cx);
            assert_eq!(view.swap_menu.open, Some((part, 0)));
            view.choose_swap_set(part, 0, Some(0), cx);
            assert_eq!(view.swap_menu.open, None);
            assert_eq!(sets(view), vec![vec![1]]);
            // Up to pin 4, passing over the ground.
            view.click_swap_box(part, 3, true, cx);
            assert_eq!(sets(view), vec![vec![1, 2, 4]]);
            // A second set, filled upwards.
            view.choose_swap_set(part, 5, Some(1), cx);
            view.click_swap_box(part, 4, true, cx);
            assert_eq!(sets(view), vec![vec![1, 2, 4], vec![5, 6]]);
            let column = view.swap_column(&view.drawing.pages[0].parts[0]).unwrap();
            assert_eq!(column.can.len(), 5);
            // Each was one step to undo.
            assert_eq!(view.history.undo.len(), 4);
            // Choosing the set it's in changes nothing.
            view.choose_swap_set(part, 5, Some(1), cx);
            assert_eq!(view.history.undo.len(), 4);
        });
    }
}
