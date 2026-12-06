//! What a selected track or via is part of, and ways to route it, in its
//! details: the net it's on, whether the new router laid it (drag it to
//! re-route) or it was drawn by hand, and buttons to lay it again with the
//! new router (**Re-route**), and the Connections card's Suggest, Sketch
//! and Paint layer, which with a track selected work on its net's
//! connections. A picked pad gets the same: its net, its connections left,
//! **Re-route** for the tracks ending on it, and Suggest, Sketch and Paint
//! layer for its net.

use super::segmented::action_button;
use super::*;
use ecad_core::suggest::{plan_connection, Pours, Request};
use ecad_core::{Board, Netlist, PadSite};

impl SheetView {
    /// The net of track or via `id`, as an index into the netlist.
    pub(crate) fn copper_net(&self, id: Uuid) -> Option<usize> {
        let derived = self.derived();
        let copper = derived.copper.as_ref()?;
        let i = match copper.tracks.iter().position(|t| t.id == id) {
            Some(t) => copper.track_base() + t,
            None => {
                let v = copper.vias.iter().position(|v| v.id == id)?;
                copper.track_base() + copper.tracks.len() + v
            }
        };
        copper.net_of_group().get(&copper.group[i]).copied()
    }

    /// The nets of the tracks and vias selected.
    pub(crate) fn selected_copper_nets(&self) -> HashSet<usize> {
        let Some(board) = self.board_ref() else {
            return HashSet::new();
        };
        self.board_selection
            .iter()
            .filter(|id| {
                board.tracks.iter().any(|t| t.id == **id) || board.vias.iter().any(|v| v.id == **id)
            })
            .filter_map(|id| self.copper_net(*id))
            .collect()
    }

    /// The pads at the two ends of track `id` (on its layer), if both ends
    /// are on one: where a route of it would run from and to.
    fn track_ends(&self, id: Uuid) -> Option<(Pt, Pt)> {
        let board = self.board_ref()?;
        let track = board.tracks.iter().find(|t| t.id == id)?;
        let derived = self.derived();
        let copper = derived.copper.as_ref()?;
        let pad_at = |p: Pt| {
            copper
                .pads
                .iter()
                .find(|pad| pad.has_layer(track.layer) && pad.contains(p))
                .map(|pad| pad.center)
        };
        let from = pad_at(*track.points.first()?)?;
        let to = pad_at(*track.points.last()?)?;
        (from.distance(to) > 1e-6).then_some((from, to))
    }

    /// Where track `id`'s route runs from and to, its width, and the copper
    /// to take away to lay it again: the route the new router laid, or the
    /// track alone when both its ends are on pads.
    pub(crate) fn reroutable(&self, board: &Board, id: Uuid) -> Option<Reroute> {
        let track = board.tracks.iter().find(|t| t.id == id)?;
        if let Some(route) = board
            .routes
            .iter()
            .find(|r| r.tracks.contains(&id) && r.intact(board))
        {
            return Some(Reroute {
                from: route.from,
                to: route.to,
                width: route.width,
                tracks: route.tracks.clone(),
                vias: route.vias.clone(),
                route: Some(route.id),
            });
        }
        let (from, to) = self.track_ends(id)?;
        Some(Reroute {
            from,
            to,
            width: track.width,
            tracks: vec![id],
            vias: Vec::new(),
            route: None,
        })
    }

    /// Lay track `id`'s route again with the new router, as one undo; or
    /// say why it can't be.
    fn reroute_track(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(re) = self
            .board_ref()
            .and_then(|board| self.reroutable(board, id))
        else {
            return;
        };
        self.reroute_all(vec![re], cx);
    }

    /// Lay `list`'s routes again with the new router, in turn, away from
    /// the screen, as one undo; or say why one can't be (and change
    /// nothing).
    fn reroute_all(&mut self, list: Vec<Reroute>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        if list.is_empty() {
            return;
        }
        // Without their old copper, so they're free to go another way.
        let mut without = (*self.drawing).clone();
        for re in &list {
            re.take_away(&mut without, page);
        }
        let footprints = self.derived().footprints.clone();
        let count = list.len();
        let taken: Vec<Uuid> = list
            .iter()
            .flat_map(|re| re.tracks.iter().chain(&re.vias).copied())
            .collect();
        self.run_routing(
            "Re-routing",
            count,
            move |progress| {
                let netlist = Netlist::new(&without);
                let mut pours = Pours::default();
                for re in &list {
                    if progress.stopped() {
                        return Err(String::new());
                    }
                    let request = Request {
                        from: re.from,
                        from_layers: None,
                        to: re.to,
                        to_layers: None,
                        width: Some(re.width),
                    };
                    let laying =
                        plan_connection(&without, &footprints, &netlist, &mut pours, request)
                            .map_err(|why| why.reason)?;
                    pours.put(&mut without, &laying);
                    progress.step();
                }
                Ok(without)
            },
            move |view, found, current, cx| {
                view.lay_note = Some(match (found, current) {
                    (_, false) => "The board changed while re-routing, so nothing changed.".into(),
                    (Err(why), true) => why,
                    (Ok(relaid), true) => {
                        view.push_undo();
                        view.drawing = Arc::new(relaid);
                        view.dirty = true;
                        view.board_selection.retain(|id| !taken.contains(id));
                        match count {
                            1 => "Re-routed.".into(),
                            n => format!("Re-routed {n} routes."),
                        }
                    }
                });
                cx.notify();
            },
            cx,
        );
    }

    /// The net of the pad picked, as an index into the netlist.
    pub(crate) fn picked_pad_net(&self) -> Option<usize> {
        self.picked_pad_site().and_then(|pad| pad.net)
    }

    /// The copper of the pad picked.
    fn picked_pad_site(&self) -> Option<PadSite> {
        let (placement, index) = self.board_pad?;
        let derived = self.derived();
        let copper = derived.copper.as_ref()?;
        copper
            .pads
            .iter()
            .find(|pad| pad.placement == placement && pad.index == index)
            .cloned()
    }

    /// The routes of the tracks that end on the pad picked, to lay again
    /// (each once).
    fn pad_reroutes(&self) -> Vec<Reroute> {
        let (Some(board), Some(pad)) = (self.board_ref(), self.picked_pad_site()) else {
            return Vec::new();
        };
        let mut out: Vec<Reroute> = Vec::new();
        for track in &board.tracks {
            let ends = [track.points.first(), track.points.last()];
            let on_pad =
                pad.has_layer(track.layer) && ends.into_iter().flatten().any(|p| pad.contains(*p));
            if !on_pad || out.iter().any(|re| re.tracks.contains(&track.id)) {
                continue;
            }
            if let Some(re) = self.reroutable(board, track.id) {
                out.push(re);
            }
        }
        out
    }

    /// The routing part of the picked pad's details: its net's
    /// connections left, the ones from the pad, **Re-route** for the
    /// tracks ending on it, and Suggest, Sketch and Paint layer for its
    /// net.
    pub(crate) fn pad_routing(&self, cx: &mut Context<Self>) -> Option<Div> {
        let pad = self.picked_pad_site()?;
        let net = pad.net?;
        let derived = self.derived();
        let on_net: Vec<_> = derived
            .connections
            .list
            .iter()
            .filter(|c| c.net == net)
            .collect();
        let from_pad = on_net
            .iter()
            .filter(|c| {
                (c.from.placement == pad.placement && c.from.pad == pad.index)
                    || (c.to.placement == pad.placement && c.to.pad == pad.index)
            })
            .count();
        let quiet = |text: String| {
            div()
                .text_sm()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(text)
        };
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .mt(px(4.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("Routing"),
            )
            .child(quiet(match (on_net.len(), from_pad) {
                (0, _) => "Nothing left to route on this net.".into(),
                (n, 0) => format!("{n} left to route on this net, none from this pad."),
                (n, m) => format!("{n} left to route on this net, {m} from this pad."),
            }));
        let reroutes = self.pad_reroutes();
        if !reroutes.is_empty() {
            let label = match reroutes.len() {
                1 => "Re-route its track",
                _ => "Re-route its tracks",
            };
            section = section.child(div().flex().gap(px(6.0)).mt(px(2.0)).child(action_button(
                cx,
                "pad-reroute",
                label,
                false,
                move |this, cx| {
                    let list = this.pad_reroutes();
                    this.reroute_all(list, cx);
                },
            )));
        }
        section = section.child(self.suggest_section(cx));
        if let Some(note) = self.lay_note.clone() {
            section = section.child(quiet(note));
        }
        Some(section)
    }

    /// The routes of the tracks selected, to lay again (each once).
    pub(crate) fn selected_reroutes(&self) -> Vec<Reroute> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let mut out: Vec<Reroute> = Vec::new();
        for id in &self.board_selection {
            if out.iter().any(|re| re.tracks.contains(id)) {
                continue;
            }
            if let Some(re) = self.reroutable(board, *id) {
                out.push(re);
            }
        }
        out
    }

    /// The routing part of a lone selected track's or via's details.
    pub(crate) fn copper_routing(&self, board: &Board, id: Uuid, cx: &mut Context<Self>) -> Div {
        let derived = self.derived();
        let net = self.copper_net(id);
        let left = net.map_or(0, |n| {
            derived
                .connections
                .list
                .iter()
                .filter(|c| c.net == n)
                .count()
        });
        let laid = board
            .routes
            .iter()
            .any(|r| (r.tracks.contains(&id) || r.vias.contains(&id)) && r.intact(board));
        let is_track = board.tracks.iter().any(|t| t.id == id);
        let status = if laid {
            "Laid by the router: drag it to re-route."
        } else if is_track {
            "Drawn by hand."
        } else {
            "Placed by hand."
        };
        let mut buttons = div().flex().flex_wrap().gap(px(6.0)).mt(px(2.0));
        if is_track && self.reroutable(board, id).is_some() {
            buttons = buttons.child(action_button(
                cx,
                "track-reroute",
                "Re-route",
                false,
                move |this, cx| this.reroute_track(id, cx),
            ));
        }
        let quiet = |text: String| {
            div()
                .text_sm()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(text)
        };
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(quiet(status.into()));
        if net.is_some() {
            section = section.child(quiet(match left {
                0 => "Nothing left to route on this net.".into(),
                1 => "1 connection left to route on this net.".into(),
                n => format!("{n} connections left to route on this net."),
            }));
        }
        // Suggest (the new router's ways for its net's connections, to
        // accept), Sketch and Paint layer, or the suggestions showing.
        section = section.child(buttons).child(self.suggest_section(cx));
        if let Some(note) = self.lay_note.clone() {
            section = section.child(quiet(note));
        }
        section
    }
}

/// What laying a track's route again takes.
#[derive(Clone, Debug)]
pub(crate) struct Reroute {
    from: Pt,
    to: Pt,
    width: f64,
    /// The copper to take away first.
    tracks: Vec<Uuid>,
    vias: Vec<Uuid>,
    /// The route record to take away, if the new router laid it.
    route: Option<Uuid>,
}

impl Reroute {
    /// Take its old copper (and route record) off the board on `page`.
    pub(crate) fn take_away(&self, drawing: &mut Drawing, page: usize) {
        if let Some(board) = drawing.pages[page].board.as_mut() {
            board.tracks.retain(|t| !self.tracks.contains(&t.id));
            board.vias.retain(|v| !self.vias.contains(&v.id));
            board.routes.retain(|r| Some(r.id) != self.route);
        }
    }

    /// Whether it runs between `a` and `b` (either way round).
    pub(crate) fn joins(&self, a: Pt, b: Pt) -> bool {
        const NEAR: f64 = 1e-3;
        (self.from.distance(a) < NEAR && self.to.distance(b) < NEAR)
            || (self.from.distance(b) < NEAR && self.to.distance(a) < NEAR)
    }
}
