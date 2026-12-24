//! Pin and gate swaps (P6) in the panels: the Connections card's **Swaps**
//! lists the swaps that would leave the whole board better (those the
//! ratsnest suggests, each checked in the background, see `swap_trial`),
//! each made with one click as one undo, deleting the tracks a routed
//! pin's swap would leave on the wrong net (or deleting them and laying
//! the routes it was checked with), or with **Swap all**, in the Actions
//! card, made over and
//! over, routing again what they open, while the board is better for it; a part's **Pin
//! swaps** card says which of its pins can trade places; and **Swaps to
//! review** lists the swaps made, whose pins show on the sheet until
//! they're marked reviewed. See [`ecad_core::swaps`].

use std::rc::Rc;

use super::cards::{card, icon_button};
use super::route_actions::{action_icon, Look};
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;

use ecad_core::suggest::job::engine_order;
use ecad_core::suggest::{swap_all, SwapDoing, SwapStage, SwappedAll, Worthy};
use ecad_core::swaps::{self, Suggestion};

/// Swaps listed.
pub(super) const SHOWN: usize = 5;

/// What a swap or a nudge gains, in green.
pub(super) fn gain_pill(gain: String) -> Div {
    div()
        .flex_none()
        .px(px(5.0))
        .rounded(px(8.0))
        .text_xs()
        .text_color(rgb(palette::SUCCESS))
        .bg(rgb(palette::SUCCESS_BG))
        .child(gain)
}

impl SheetView {
    /// The swaps the ratsnest suggests now (worked out once per change),
    /// whether or not the whole board is better for them.
    pub(super) fn swap_suggestions(&self) -> Rc<Vec<Suggestion>> {
        let derived = self.derived();
        let mut cached = derived.swaps.borrow_mut();
        cached
            .get_or_insert_with(|| {
                Rc::new(match derived.copper.as_ref() {
                    Some(copper) => swaps::suggest(&self.drawing, copper),
                    None => Vec::new(),
                })
            })
            .clone()
    }

    /// Parts back to back on the board (worked out once per change).
    pub(crate) fn twins(&self) -> Rc<swaps::Twins> {
        let derived = self.derived();
        let mut cached = derived.twins.borrow_mut();
        cached
            .get_or_insert_with(|| {
                Rc::new(match derived.copper.as_ref() {
                    Some(copper) => swaps::twins(&self.drawing, copper),
                    None => swaps::Twins::new(),
                })
            })
            .clone()
    }

    /// The swappable pin at `p` on this sheet and its twin's pin under it,
    /// or none.
    pub(crate) fn swappable_pin_at(&self, p: Pt) -> Vec<(Uuid, i32)> {
        /// How near a pin's end the pointer must be, sheet units.
        const NEAR: f64 = 3.0;
        let Some(page) = self.drawing.pages.get(self.page_index) else {
            return Vec::new();
        };
        let twins = self.twins();
        let swappable = swaps::swappable(&self.drawing, &twins);
        for part in &page.parts {
            let Some(pins) = swappable.get(&part.id) else {
                continue;
            };
            let at = part.items.iter().find(|i| {
                i.kind == PrimitiveKind::Pin
                    && pins.contains(&i.number)
                    && i.points.first().is_some_and(|q| q.distance(p) <= NEAR)
            });
            if let Some(item) = at {
                return swaps::pin_pair(&self.drawing, &twins, part.id, item.number);
            }
        }
        Vec::new()
    }

    /// **Swap all**, or its **Stop** while it works; `None` with no swap
    /// suggested.
    pub(crate) fn swap_all_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.job_going(SWAPPING) {
            let tip = (
                "Stop".to_string(),
                "Stop swapping. The board stays as it was before Swap all.",
            );
            let stop = action_icon(
                "swap-all",
                Icon::ShadeSolid,
                Look::Lit,
                tip,
                cx,
                |this, cx| this.stop_job(cx),
            );
            return Some(stop.into_any_element());
        }
        if self.swap_suggestions().is_empty() {
            return None;
        }
        let tip = (
            "Swap all".to_string(),
            "Make the best swap, look again, and go on until none is left, as one undo. Tracks swaps delete are routed again, and that's kept only if the whole board is better for it.",
        );
        let swap = action_icon(
            "swap-all",
            Icon::SwapPins,
            Look::Plain,
            tip,
            cx,
            Self::start_swap_all,
        );
        Some(swap.into_any_element())
    }

    /// What Swap all is at, while it works.
    pub(crate) fn swapping_text(&self) -> Option<String> {
        self.job_going(SWAPPING)
            .then(|| stage_text(self.swapping_at().as_ref()))
    }

    fn swapping_at(&self) -> Option<SwapStage> {
        self.swap_stage.lock().ok().and_then(|s| s.clone())
    }

    /// How many swaps are worth making, for the Swaps tab: "2…" while
    /// there are more to check.
    pub(crate) fn swaps_count(&self, cx: &mut Context<Self>) -> String {
        if self.job_going(SWAPPING) {
            return "…".into();
        }
        let found = self.swap_suggestions();
        if found.is_empty() {
            return "0".into();
        }
        match self.worthy_swaps(&found, cx) {
            (worthy, Some(_)) if worthy.is_empty() => "…".into(),
            (worthy, Some(_)) => format!("{}…", worthy.len()),
            (worthy, None) => worthy.len().to_string(),
        }
    }

    /// The Connections card's Swaps: those worth making.
    pub(crate) fn swaps_list(&self, cx: &mut Context<Self>) -> Div {
        let mut out = div().flex().flex_col().gap(px(3.0));
        if self.job_going(SWAPPING) {
            return match self.swapping_at() {
                Some(stage) => self.swaps_at_work(out, &stage.list, stage.at),
                None => out,
            };
        }
        let found = self.swap_suggestions();
        if found.is_empty() {
            return out.child(quiet("No swap would help.".into()));
        }
        let (worthy, checking) = self.worthy_swaps(&found, cx);
        for (i, worthy) in worthy.iter().enumerate() {
            let suggestion = &worthy.swap;
            let text = self.swap_text(i, suggestion);
            let mut row = div().flex().items_center().gap(px(6.0)).child(text);
            let tip = if suggestion.rips() {
                "Make this swap on the schematic, deleting the tracks it would leave on the wrong net"
            } else {
                "Make this swap on the schematic"
            };
            let take = worthy.clone();
            row = row.child(icon_button(
                ("swap", i),
                Icon::SwapPins,
                false,
                tip,
                cx,
                move |this, cx| this.make_swap(&take, false, cx),
            ));
            if !worthy.routes.is_empty() {
                let take = worthy.clone();
                row = row.child(icon_button(
                    ("swap-route", i),
                    Icon::Route,
                    false,
                    "Make this swap and route again what it opens",
                    cx,
                    move |this, cx| this.make_swap(&take, true, cx),
                ));
            }
            out = out.child(row);
        }
        let line = match checking {
            Some(judged) => Some(format!("Checking {} of {}…", judged + 1, found.len())),
            None if worthy.is_empty() => {
                Some("No swap on its own makes the whole board better.".into())
            }
            None => None,
        };
        out.children(line.map(quiet))
    }

    /// Swap `index`'s row: "U1 6↔23 · U2 9↔24", a mark if it deletes
    /// tracks, and what it gains; all of it in the tooltip.
    fn swap_text(&self, index: usize, suggestion: &Suggestion) -> Stateful<Div> {
        let short = swaps::short(&self.drawing, &suggestion.swap);
        let ripped = suggestion.rip_short();
        let gain = suggestion.gain_short();
        let said = [short.clone(), gain.clone(), ripped.clone()];
        let said: Vec<String> = said.into_iter().filter(|s| !s.is_empty()).collect();
        // The first of "−2 crossings · −4.1 mm" is the one that counts.
        let first = gain.split(" · ").next().unwrap_or_default().to_string();
        div()
            .id(("swap-text", index))
            .flex()
            .items_center()
            .gap(px(4.0))
            .flex_1()
            .min_w(px(0.0))
            .text_xs()
            .tooltip(super::help::help_tip(said.join(", "), ""))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(short))
            .children((!ripped.is_empty()).then(|| {
                div()
                    .flex_none()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(palette::WARNING))
                    .child("!")
            }))
            .children((!first.is_empty()).then(|| gain_pill(first)))
    }

    /// The list while Swap all works down it: the swap it's on (all, when
    /// `at` is `None`) highlighted, and those after it. Those it's done
    /// with are gone from the top. No buttons: a click would stop the run.
    fn swaps_at_work(&self, mut out: Div, list: &[Suggestion], at: Option<usize>) -> Div {
        let from = at.filter(|&i| i < list.len()).unwrap_or(0);
        for (i, suggestion) in list.iter().enumerate().skip(from).take(SHOWN) {
            let on = at.is_none_or(|at| at == i);
            out = out.child(
                self.swap_text(i, suggestion)
                    .flex_none()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .border_l_2()
                    .border_color(if on {
                        rgb(palette::ACCENT)
                    } else {
                        gpui::rgba(0)
                    })
                    .when(on, |d| d.bg(rgb(palette::ACTIVE_BG))),
            );
        }
        let more = list.len().saturating_sub(from + SHOWN);
        out.children((more > 0).then(|| quiet(format!("{more} more"))))
    }

    /// A part's Pin swaps card: its swappable pins, typed as "1 2; 5 6 7".
    pub(crate) fn part_swaps_card(&self, part: &Part, cx: &mut Context<Self>) -> Option<Div> {
        part.info.as_ref()?;
        let drawing = &self.drawing;
        let group = ecad_core::units::group_id(part);
        let own = swaps::has_own_sets(drawing, group);
        let sets = swaps::swap_sets(drawing, group);
        let target = EditTarget::PinSwaps { group };
        let note = if own {
            "Sets of pins that can trade places on the board, apart by \";\"."
        } else if !sets.is_empty() {
            "Its two ends trade places anyway."
        } else {
            "Pins that can trade places on the board, e.g. \"1 2; 5-8\"."
        };
        let gates: Vec<String> = ecad_core::units::members(drawing, group)
            .into_iter()
            .filter(|other| swaps::gate_pairs(part, other).is_some())
            .filter_map(|other| other.unit.as_ref())
            .map(|u| {
                if u.name.is_empty() {
                    ecad_core::model::unit_letter(u.number)
                } else {
                    u.name.clone()
                }
            })
            .collect();
        Some(
            card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Pin swaps"),
                )
                .child(self.edit_box(
                    "pin-swaps",
                    target,
                    swaps::format_sets(&part.info.as_ref()?.swaps),
                    cx,
                    move |this, cx| this.start_pin_swaps_edit(group, cx),
                ))
                .child(quiet(note.into()))
                .children((!gates.is_empty()).then(|| {
                    quiet(format!(
                        "Trades places with unit {} (the same pins).",
                        gates.join(", ")
                    ))
                }))
                .children(self.twins().get(&group).map(|(twin, _)| {
                    let name = ecad_core::units::members(drawing, *twin)
                        .first()
                        .and_then(|p| p.info.as_ref())
                        .map(|i| i.reference())
                        .unwrap_or_else(|| "?".into());
                    quiet(format!(
                        "Back to back with {name}: its pins under these swap with them, and get these sets too."
                    ))
                })),
        )
    }

    /// The Swaps to review card, when any swaps are waiting. Only a list
    /// while Improve has a board to keep or is looking for one: marking one
    /// reviewed changes the drawing, which would drop it.
    pub(crate) fn swapped_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let notes = &self.drawing.swapped;
        if notes.is_empty() {
            return None;
        }
        let mut out = card()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Swaps to review"),
            )
            .child(quiet(
                "Their pins are marked on the sheet until reviewed.".into(),
            ));
        let improving = self.improving.is_some();
        // A linked swap's notes as one row.
        let groups = swaps::review_groups(&self.drawing);
        for (i, group) in groups.iter().enumerate() {
            let group = group.clone();
            out = out.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_sm()
                            .child(notes[group[0]].text.clone()),
                    )
                    .children((!improving).then(|| {
                        icon_button(
                            ("swap-reviewed", i),
                            Icon::Check,
                            false,
                            "Reviewed",
                            cx,
                            move |this, cx| this.swap_group_reviewed(&group, cx),
                        )
                    })),
            );
        }
        if groups.len() > 1 && !improving {
            out = out.child(action_button(
                cx,
                "swaps-all-reviewed",
                "All reviewed",
                false,
                |this, cx| this.swaps_reviewed(None, cx),
            ));
        }
        Some(out)
    }

    /// Make `worthy`'s swap, deleting the copper that goes with it, and
    /// with `reroute` lay the routes it was checked with, as one undo.
    pub(super) fn make_swap(&mut self, worthy: &Worthy, reroute: bool, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| {
            let made = worthy.make(Arc::make_mut(&mut this.drawing), reroute);
            made.is_some()
        });
        cx.notify();
    }

    /// **Swap all**: make the swaps suggested, best first, until none is
    /// left, routing again what they open while the board is better for it
    /// ([`swap_all`]), away from the screen; as one undo.
    pub(crate) fn start_swap_all(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.settle_now();
        self.ensure_board_footprints();
        self.stop_routing();
        // As the first save would, which would leave the swaps behind.
        self.keep_footprints();
        self.lay_note = None;
        // Where it shows how far it's got.
        self.show_connections_tab(super::connections_panel::Tab::Swaps, cx);
        let drawing = self.drawing.clone();
        let footprints = self.derived().footprints.clone();
        let engines = engine_order(self.route_engine());
        let stage = Arc::new(std::sync::Mutex::new(None));
        self.swap_stage = stage.clone();
        self.run_routing(
            SWAPPING,
            0,
            move |progress| {
                let mut tell = |at: SwapStage| {
                    if let Ok(mut stage) = stage.lock() {
                        *stage = Some(at);
                    }
                };
                let mut go_on = || !progress.stopped();
                swap_all(&drawing, &footprints, &engines, &mut go_on, &mut tell)
            },
            |view, found, current, cx| view.swapped_all(found, current, cx),
            cx,
        );
        cx.notify();
    }

    fn swapped_all(&mut self, found: Option<SwappedAll>, current: bool, cx: &mut Context<Self>) {
        let Some(found) = found else {
            return;
        };
        self.lay_note = Some(if !current {
            "The drawing changed while swapping, so nothing was swapped.".into()
        } else {
            swapped_note(&found)
        });
        if current && found.made > 0 {
            self.edit(|this| {
                this.drawing = Arc::new(found.drawing);
                true
            });
        }
        cx.notify();
    }

    /// Mark the notes at `indices` reviewed, as one undo.
    fn swap_group_reviewed(&mut self, indices: &[usize], cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| {
            let drawing = Arc::make_mut(&mut this.drawing);
            let mut any = false;
            for &i in indices.iter().rev() {
                any |= swaps::reviewed(drawing, Some(i));
            }
            any
        });
        cx.notify();
    }

    fn swaps_reviewed(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| swaps::reviewed(Arc::make_mut(&mut this.drawing), index));
        cx.notify();
    }

    fn start_pin_swaps_edit(&mut self, group: Uuid, cx: &mut Context<Self>) {
        let own = ecad_core::units::members(&self.drawing, group)
            .into_iter()
            .filter_map(|p| p.info.as_ref())
            .map(|i| swaps::format_sets(&i.swaps))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PinSwaps { group },
            buffer: TextEdit::new(own),
        });
        cx.notify();
    }

    /// Write typed swappable pins. Returns whether anything changed.
    pub(crate) fn commit_pin_swaps(&mut self, group: Uuid, text: &str) -> bool {
        let Some(sets) = swaps::parse_sets(text) else {
            return false;
        };
        // A twin's pins under these get the same sets.
        let twin = self
            .twins()
            .get(&group)
            .map(|(twin, map)| (*twin, swaps::twin_sets(&sets, map)));
        let drawing = Arc::make_mut(&mut self.drawing);
        let mut changed = swaps::set_sets(drawing, group, sets);
        if let Some((twin, sets)) = twin {
            changed |= swaps::set_sets(drawing, twin, sets);
        }
        changed
    }
}

/// Swap all's job, as the toolbar names it.
pub(super) const SWAPPING: &str = "Swapping";

/// What Swap all is doing: "Trying each and routing again: 3 of 20, 2 kept."
fn stage_text(stage: Option<&SwapStage>) -> String {
    let Some(stage) = stage else {
        return "Starting…".into();
    };
    let kept = |n: usize| match n {
        0 => String::new(),
        n => format!(", {n} kept"),
    };
    match stage.doing {
        SwapDoing::Swapping => format!("Swapping: {} made.", stage.made),
        SwapDoing::Routing => format!(
            "Made these {}, routing what they opened{}.",
            stage.list.len(),
            kept(stage.made)
        ),
        SwapDoing::Trying => format!(
            "Trying each and routing again: {} of {}{}.",
            stage.at.unwrap_or(0) + 1,
            stage.list.len(),
            kept(stage.made)
        ),
    }
}

/// What Swap all did: "Made 9 swaps: 37 crossings to 18, 1387 mm to 1376.",
/// or on a routed board "Made 15 swaps and routed 39 again: 1386 mm to
/// 1376, 71 vias to 69."
fn swapped_note(found: &SwappedAll) -> String {
    if found.made == 0 {
        return if found.put_back {
            "Swapped and routed again, but the board was no better for it, so nothing was changed."
                .into()
        } else {
            "No swaps to make: any left need tracks gone that were drawn by hand or have a length to keep.".into()
        };
    }
    let swaps = match found.made {
        1 => "1 swap".to_string(),
        n => format!("{n} swaps"),
    };
    let (before, after) = (found.before, found.after);
    match &found.scores {
        Some((was, is)) if found.routed > 0 => {
            let open = match is.open {
                0 => String::new(),
                n => format!(", {n} still to route"),
            };
            format!(
                "Made {swaps} and routed {} again: {:.0} mm to {:.0}, {} vias to {}{open}.",
                found.routed, was.length, is.length, was.vias, is.vias
            )
        }
        _ => format!(
            "Made {swaps}: {} crossings to {}, {:.0} mm to {:.0}.",
            before.crossings, after.crossings, before.length, after.length
        ),
    }
}
