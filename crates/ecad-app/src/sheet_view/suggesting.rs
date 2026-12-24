//! Suggested routes (P5): **Suggest** in the Connections card works out the
//! new router's way for the selected footprints' connections (or all of
//! them) on a background thread ([`ecad_core::suggest`]) and shows them as
//! ghosts, each as soon as it's found (the toolbar shows how far it's got,
//! with Stop). **Return** accepts them all, clicking one accepts it, **Esc**
//! dismisses them. One it can't route shows a yellow ring where it got stuck,
//! and the card says why, with a fix to try (moving a footprint), which
//! moves it and suggests again.
//!
//! With tracks selected, Suggest lays their routes again too: the old
//! copper is left out while the suggestions are worked out, and accepting
//! the suggestion that runs between the same pads takes it away.

use std::sync::{Mutex, Weak};

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;
use ecad_core::connections::{Connections, End};
use ecad_core::shove::Pushable;
use ecad_core::suggest::Reroute;
use ecad_core::suggest::{lay, sketch_using, suggest_steered, MoveFix, Suggestion};
use ecad_core::topo::Steer;
use ecad_core::BoardCopper;

/// Suggestions shown, and what they were worked out from.
pub(crate) struct Suggesting {
    list: Arc<Vec<Suggestion>>,
    /// Handed over by the routing job as it finds them.
    found: Arc<Mutex<Vec<Suggestion>>>,
    /// How many it's working out.
    total: usize,
    made_from: Weak<Drawing>,
    /// Whether they're still being worked out.
    running: bool,
    /// The stroke they were sketched along, if they were.
    stroke: Option<Vec<Pt>>,
    /// Selected tracks' routes being laid again: a suggestion between the
    /// same pads replaces one.
    replacing: Vec<Reroute>,
}

impl Suggesting {
    /// Shown, like `list`, with nothing coming in.
    pub(crate) fn settled(
        list: Vec<Suggestion>,
        made_from: Weak<Drawing>,
        stroke: Option<Vec<Pt>>,
        replacing: Vec<Reroute>,
    ) -> Self {
        Self {
            total: list.len(),
            list: Arc::new(list),
            found: Arc::default(),
            made_from,
            running: false,
            stroke,
            replacing,
        }
    }

    /// Catch up with what the job has handed over.
    fn catch_up(&mut self) {
        if !self.running {
            return;
        }
        if let Ok(found) = self.found.lock() {
            if found.len() != self.list.len() {
                self.list = Arc::new(found.clone());
            }
        }
    }

    /// No more coming: keep what's been found.
    pub(crate) fn stopped(&mut self) {
        self.catch_up();
        self.running = false;
    }
}

impl SheetView {
    /// The connections of the picked pad's net; else of the selected
    /// footprints and of the nets of the selected tracks and vias, or
    /// every connection if nothing is selected.
    pub(crate) fn wanted_connections(&self) -> Vec<(End, End)> {
        // Connections picked in the Connections card come first.
        if !self.picked_connections.is_empty() {
            let picked: Vec<(End, End)> = self
                .derived()
                .connections
                .list
                .iter()
                .filter(|c| {
                    self.picked_connections
                        .contains(&super::connections_panel::picked(c))
                })
                .map(|c| (c.from.clone(), c.to.clone()))
                .collect();
            if !picked.is_empty() {
                return picked;
            }
        }
        // A picked pad: its net's connections, not its whole footprint's.
        if let Some(net) = self.selected_pad_net() {
            return self
                .derived()
                .connections
                .list
                .iter()
                .filter(|c| c.net == net)
                .map(|c| (c.from.clone(), c.to.clone()))
                .collect();
        }
        let picked = &self.board_selection;
        let nets = self.selected_copper_nets();
        self.derived()
            .connections
            .list
            .iter()
            .filter(|c| {
                picked.is_empty()
                    || picked.contains(&c.from.placement)
                    || picked.contains(&c.to.placement)
                    || nets.contains(&c.net)
            })
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect()
    }

    /// Work out suggestions for the selected footprints' connections, or
    /// every connection if none are selected; with tracks selected, their
    /// routes laid again as well.
    pub(crate) fn start_suggest(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let loaded = self.derived().footprints.clone();
        let replacing = self.selected_reroutes();
        let wanted = if replacing.is_empty() {
            self.wanted_connections()
        } else {
            self.wanted_without(&replacing, &loaded)
        };
        if wanted.is_empty() {
            self.lay_note = Some(if replacing.is_empty() {
                "Nothing to route.".into()
            } else {
                // Their pads are joined without them: by a pour, say.
                "Nothing to route: the pads are joined without these tracks. Re-route takes them away.".into()
            });
            self.suggesting = None;
            cx.notify();
            return;
        }
        self.run_suggestions(wanted, None, loaded, replacing, cx);
    }

    /// The connections wanted once `replacing`'s copper is taken away:
    /// theirs as well as the rest of their nets' and the selected
    /// footprints'.
    fn wanted_without(
        &self,
        replacing: &[Reroute],
        loaded: &HashMap<String, Footprint>,
    ) -> Vec<(End, End)> {
        let Some(page) = self.drawing.board_page_index() else {
            return Vec::new();
        };
        let picked = &self.board_selection;
        let nets = self.selected_copper_nets();
        let mut without = (*self.drawing).clone();
        for re in replacing {
            re.take_away(&mut without, page);
        }
        let copper = BoardCopper::new(&without, loaded);
        Connections::new(&copper)
            .list
            .iter()
            .filter(|c| {
                picked.contains(&c.from.placement)
                    || picked.contains(&c.to.placement)
                    || nets.contains(&c.net)
            })
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect()
    }

    /// Route `wanted` on a background thread, along `stroke` if there's
    /// one, and show them as suggestions when done.
    pub(crate) fn run_suggestions(
        &mut self,
        wanted: Vec<(End, End)>,
        stroke: Option<Vec<Pt>>,
        loaded: HashMap<String, Footprint>,
        replacing: Vec<Reroute>,
        cx: &mut Context<Self>,
    ) {
        self.lay_note = None;
        // As the first save would, which would drop them.
        self.keep_footprints();
        // Worked out without the copper being replaced.
        let mut drawing = self.drawing.clone();
        if let Some(page) = self.drawing.board_page_index() {
            if !replacing.is_empty() {
                let d = Arc::make_mut(&mut drawing);
                for re in &replacing {
                    re.take_away(d, page);
                }
            }
        }
        let made_from = Arc::downgrade(&self.drawing);
        let found: Arc<Mutex<Vec<Suggestion>>> = Arc::default();
        let total = wanted.len();
        let label = if stroke.is_some() {
            "Sketching"
        } else {
            "Suggesting"
        };
        // Started first: starting a job stops the one going, and any
        // suggestions it was handing over.
        let sink = found.clone();
        let along = stroke.clone();
        // Sketching steers each route along the stroke, so it needs an
        // engine that can be steered.
        let (engine, note) = if stroke.is_some() {
            self.steering_engine("Sketch")
        } else {
            (self.route_engine(), None)
        };
        let push = self.pushable();
        self.lay_note = note;
        self.run_routing(
            label,
            total,
            move |progress| {
                let mut each = |s: Suggestion| {
                    if let Ok(mut found) = sink.lock() {
                        found.push(s);
                    }
                    progress.step();
                    !progress.stopped()
                };
                match &along {
                    Some(stroke) => {
                        sketch_using(&drawing, &loaded, &wanted, stroke, Some(engine), &mut each)
                    }
                    None => {
                        // What may be pushed aside: the board as the run
                        // began, never what it lays itself.
                        let may = push.then(|| Pushable::of(&drawing, &loaded));
                        let steer = Steer::default()
                            .with_engine(Some(engine))
                            .with_push(may.as_ref());
                        suggest_steered(&drawing, &loaded, &wanted, steer, &mut each)
                    }
                }
            },
            |view, (), _current, cx| {
                // Dismissed meanwhile: leave it so.
                if let Some(s) = view.suggesting.as_mut() {
                    s.stopped();
                }
                cx.notify();
            },
            cx,
        );
        self.suggesting = Some(Suggesting {
            list: Arc::default(),
            found,
            total,
            made_from,
            running: true,
            stroke,
            replacing,
        });
    }

    /// The suggestions to show: none once the board has changed under
    /// them (they're dropped then).
    pub(crate) fn suggestions_shown(&mut self) -> Arc<Vec<Suggestion>> {
        let Some(s) = self.suggesting.as_mut() else {
            return Arc::default();
        };
        s.catch_up();
        let current = s
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        if current {
            s.list.clone()
        } else {
            // The board changed under them: no use going on.
            if s.running {
                self.stop_routing();
            }
            self.suggesting = None;
            Arc::default()
        }
    }

    /// Put the suggestions away, stopping any still being worked out.
    pub(crate) fn dismiss_suggestions(&mut self) {
        if self.suggesting.as_ref().is_some_and(|s| s.running) {
            self.stop_routing();
        }
        self.suggesting = None;
    }

    /// The suggestion whose ghost is under `bp` (board millimetres).
    pub(crate) fn suggestion_at(&self, bp: Pt) -> Option<usize> {
        let s = self.suggesting.as_ref()?;
        let board = self.board_ref()?;
        let reach = 4.0 / (self.viewport.zoom.max(0.0001) as f64 * board.scale);
        s.list.iter().position(|suggestion| {
            suggestion.result.as_ref().is_ok_and(|laying| {
                let on_track = laying.tracks.iter().any(|track| {
                    track.points.windows(2).any(|w| {
                        Geometry::distance_to_segment(bp, w[0], w[1]) <= track.width / 2.0 + reach
                    })
                });
                // A via alone (one in a pad, down to a pour) is picked too.
                on_track
                    || laying
                        .vias
                        .iter()
                        .any(|via| via.at.distance(bp) <= via.diameter / 2.0 + reach)
            })
        })
    }

    /// Lay suggestion `index`, and keep showing the rest.
    pub(crate) fn accept_suggestion(&mut self, index: usize) {
        // Laying one changes the board, so the rest stop coming.
        if self.suggesting.as_ref().is_some_and(|s| s.running) {
            self.stop_routing();
        }
        let Some(s) = self.suggesting.as_ref() else {
            return;
        };
        let Some(Ok(laying)) = s.list.get(index).map(|x| x.result.clone()) else {
            return;
        };
        let rest: Vec<Suggestion> = s
            .list
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, x)| x.clone())
            .collect();
        let stroke = s.stroke.clone();
        let suggestion = s.list[index].clone();
        let mut replacing = s.replacing.clone();
        self.push_undo();
        let replaced = replacing.len();
        self.replace_for(&suggestion, &mut replacing);
        self.put_laying(&laying);
        // Old copper taken away can leave stubs behind.
        if replacing.len() < replaced {
            self.trim_after_routing();
        }
        self.suggesting = Some(Suggesting::settled(
            rest,
            Arc::downgrade(&self.drawing),
            stroke,
            replacing,
        ));
    }

    /// Take away the old copper `suggestion` replaces, if any, and drop it
    /// from `replacing`.
    fn replace_for(&mut self, suggestion: &Suggestion, replacing: &mut Vec<Reroute>) {
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        let (a, b) = (suggestion.from.at, suggestion.to.at);
        let Some(i) = replacing.iter().position(|re| re.joins(a, b)) else {
            return;
        };
        let re = replacing.remove(i);
        re.take_away(Arc::make_mut(&mut self.drawing), page);
        self.dirty = true;
    }

    /// Lay every suggestion that found a way, as one undo.
    pub(crate) fn accept_all_suggestions(&mut self, cx: &mut Context<Self>) {
        if self.suggesting.as_ref().is_some_and(|s| s.running) {
            self.stop_routing();
        }
        let Some(s) = self.suggesting.take() else {
            return;
        };
        let found = s.list.iter().filter(|x| x.result.is_ok());
        let routed = found.clone().count();
        if routed > 0 {
            self.push_undo();
            let mut replacing = s.replacing.clone();
            for suggestion in found {
                self.replace_for(suggestion, &mut replacing);
            }
            self.dirty = true;
            lay(Arc::make_mut(&mut self.drawing), &s.list);
        }
        let missed = s.list.len() - routed;
        let pushed =
            super::route_lay::pushed_note(s.list.iter().filter_map(|x| x.result.as_ref().ok()));
        self.lay_note = Some(match missed {
            0 => format!("Routed {routed}{pushed}."),
            n => format!("Routed {routed}{pushed}; {n} couldn't be."),
        });
        // Old copper taken away can leave stubs behind.
        if routed > 0 && !s.replacing.is_empty() {
            self.trim_after_routing();
        }
        cx.notify();
    }

    /// Try `fix`: move its footprint (its routes following) and suggest
    /// again, along the same stroke if they were sketched.
    fn try_fix(&mut self, fix: &MoveFix, cx: &mut Context<Self>) {
        let locked = self
            .board_ref()
            .and_then(|b| b.placements.iter().find(|p| p.id == fix.placement))
            .is_some_and(|p| p.locked);
        if locked {
            self.lay_note =
                Some("That footprint is locked: free it in its Placement to move it.".into());
            cx.notify();
            return;
        }
        let stroke = self.suggesting.as_ref().and_then(|s| s.stroke.clone());
        self.push_undo();
        if let Some(page) = self.drawing.board_page_index() {
            let drawing = Arc::make_mut(&mut self.drawing);
            if let Some(board) = drawing.pages[page].board.as_mut() {
                if let Some(p) = board
                    .placements
                    .iter_mut()
                    .find(|p| p.id == fix.placement && !p.locked)
                {
                    p.offset += fix.by;
                }
            }
            self.dirty = true;
        }
        let moved: HashSet<Uuid> = [fix.placement].into();
        self.reflow_moved(&moved, cx);
        // Suggested again on the board with its routes in place.
        self.settle_now();
        match stroke {
            Some(stroke) => self.start_sketch(stroke, cx),
            None => self.start_suggest(cx),
        }
    }

    /// The Actions card's part for suggestions, while they show: how many, Accept all and Dismiss, and why any couldn't be
    /// routed, with fixes to try.
    pub(crate) fn suggest_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        // Route's candidates show their own card.
        let s = self
            .suggesting
            .as_ref()
            .filter(|_| !self.candidates_listed())?;
        if s.running {
            let going = card()
                .child(quiet(format!(
                    "Working out suggestions: {} of {} so far…",
                    s.list.len(),
                    s.total
                )))
                .child(div().flex().gap(px(6.0)).child(action_button(
                    cx,
                    "suggest-dismiss",
                    "Dismiss",
                    false,
                    |this, cx| {
                        this.dismiss_suggestions();
                        cx.notify();
                    },
                )));
            return Some(going);
        }
        let found = s.list.iter().filter(|x| x.result.is_ok()).count();
        let missed = s.list.len() - found;
        let pushed =
            super::route_lay::pushed_note(s.list.iter().filter_map(|x| x.result.as_ref().ok()));
        let mut section = card()
            .child(quiet(match missed {
                0 => format!("{found} suggested{pushed}: Return lays them, or click one."),
                n => format!("{found} suggested{pushed}, {n} can't be routed."),
            }))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(action_button(
                        cx,
                        "suggest-accept",
                        "Accept all",
                        true,
                        |this, cx| this.accept_all_suggestions(cx),
                    ))
                    .child(action_button(
                        cx,
                        "suggest-dismiss",
                        "Dismiss",
                        false,
                        |this, cx| {
                            this.dismiss_suggestions();
                            cx.notify();
                        },
                    )),
            );
        for (i, suggestion) in s.list.iter().enumerate() {
            let Err(why) = &suggestion.result else {
                continue;
            };
            let mut row = div().flex().flex_col().gap(px(2.0)).child(quiet(format!(
                "{} → {}: {}",
                suggestion.from.label(),
                suggestion.to.label(),
                why.reason
            )));
            if let Some(fix) = why.fix.clone() {
                row = row.child(
                    div()
                        .id(("suggest-fix", i))
                        .text_xs()
                        .text_color(rgb(palette::ACCENT))
                        .cursor_pointer()
                        .child(fix.label.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.try_fix(&fix, cx);
                                cx.notify();
                            }),
                        ),
                );
            }
            section = section.child(row);
        }
        Some(section)
    }

    /// Sketch and Paint layer, but not while suggestions show.
    pub(crate) fn sketch_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.suggesting.is_some() && !self.candidates_listed() {
            return Vec::new();
        }
        let brush = self.sketch.as_ref().map(|s| s.brush.is_some());
        let sketch = action_button(cx, "sketch", "Sketch", brush == Some(false), |this, cx| {
            this.toggle_sketch(cx)
        });
        let paint = action_button(
            cx,
            "paint-layer",
            "Paint layer",
            brush == Some(true),
            |this, cx| this.toggle_paint(cx),
        );
        vec![sketch.into_any_element(), paint.into_any_element()]
    }

    /// [`Self::sketch_buttons`] in a row, or the suggestions showing: for
    /// the cards of a pad and of the Route tool.
    pub(crate) fn suggest_or_sketch(&self, cx: &mut Context<Self>) -> Div {
        self.suggest_section(cx).unwrap_or_else(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .children(self.sketch_buttons(cx))
        })
    }
}
