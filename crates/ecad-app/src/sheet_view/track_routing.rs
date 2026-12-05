//! What a selected track or via is part of, and ways to route it, in its
//! details: the net it's on, whether the new router laid it (drag it to
//! re-route) or it was drawn by hand, and buttons to lay it again with the
//! new router (**Re-route**), and the Connections card's Suggest, Sketch
//! and Paint layer, which with a track selected work on its net's
//! connections.

use super::segmented::action_button;
use super::*;
use ecad_core::suggest::{plan_route, Request};
use ecad_core::Board;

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
        self.ensure_board_footprints();
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        let Some(re) = self
            .board_ref()
            .and_then(|board| self.reroutable(board, id))
        else {
            return;
        };
        // Without its old copper, so it's free to go another way.
        let mut without = (*self.drawing).clone();
        re.take_away(&mut without, page);
        let derived = self.derived();
        let request = Request {
            from: re.from,
            from_layers: None,
            to: re.to,
            to_layers: None,
            width: Some(re.width),
        };
        match plan_route(&without, &derived.footprints, &derived.netlist, request) {
            Ok(laying) => {
                self.push_undo();
                self.drawing = Arc::new(without);
                self.put_laying(&laying);
                self.dirty = true;
                self.board_selection.clear();
                self.lay_note = Some("Re-routed.".into());
            }
            Err(why) => self.lay_note = Some(why.reason),
        }
        cx.notify();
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
