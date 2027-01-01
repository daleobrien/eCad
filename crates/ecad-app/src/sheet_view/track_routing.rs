//! What a selected track or via is part of, and ways to route it, in its
//! details: whether the router laid it or it was put there by hand, and its
//! Actions card: **Re-route** lays it again, and Sketch and Paint layer, as
//! in the Route activity, work on its net's connections; with a piece of a
//! track picked, Split here and Delete too. A picked pad has the same, with
//! **Re-route** for the tracks ending on it.

use super::route_actions::{action_icon, Look};
use super::*;
use ecad_core::suggest::{reroute_using, Reroute};
use ecad_core::{Board, PadSite};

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
        self.pcb
            .selection()
            .iter()
            .filter(|id| {
                board.tracks.iter().any(|t| t.id == **id) || board.vias.iter().any(|v| v.id == **id)
            })
            .filter_map(|id| self.copper_net(*id))
            .collect()
    }

    /// Where track `id`'s route runs from and to, its width, and the copper
    /// to take away to lay it again: the route the new router laid, or the
    /// hand-drawn run of tracks and vias from pad to pad, or from a pad
    /// into a pour, it's part of.
    pub(crate) fn reroutable(&self, board: &Board, id: Uuid) -> Option<Reroute> {
        let derived = self.derived();
        Reroute::of(board, derived.copper.as_ref()?, id)
    }

    /// Lay track `id`'s route again with the new router, as one undo; or
    /// say why it can't be.
    pub(crate) fn reroute_track(&mut self, id: Uuid, cx: &mut Context<Self>) {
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
        if self.drawing.board_page_index().is_none() || list.is_empty() {
            return;
        }
        let footprints = self.derived().footprints.clone();
        let drawing = (*self.drawing).clone();
        let count = list.len();
        let taken: HashSet<Uuid> = list
            .iter()
            .flat_map(|re| re.tracks.iter().chain(&re.vias).copied())
            .collect();
        let old_tracks: Vec<Vec<Uuid>> = list.iter().map(|re| re.tracks.clone()).collect();
        let engine = self.route_engine();
        self.run_routing(
            "Re-routing",
            count,
            move |progress| {
                reroute_using(&drawing, &footprints, &list, Some(engine), &mut || {
                    progress.step();
                    !progress.stopped()
                })
            },
            move |view, found, current, cx| {
                let said: String = match (found, current) {
                    (_, false) => "The board changed while re-routing, so nothing changed.".into(),
                    (Err(why), true) => why,
                    (Ok(relaid), true) if same_copper(&view.drawing, &relaid) => {
                        "Already the cheapest way, so nothing changed.".into()
                    }
                    (Ok(relaid), true) => {
                        view.push_undo();
                        view.drawing = Arc::new(relaid);
                        view.file.mark_dirty();
                        // A route already the cheapest way kept its copper.
                        let on_board: HashSet<Uuid> = view
                            .board_ref()
                            .map(|b| {
                                let tracks = b.tracks.iter().map(|t| t.id);
                                tracks.chain(b.vias.iter().map(|v| v.id)).collect()
                            })
                            .unwrap_or_default();
                        view.pcb
                            .keep_selected(|id| !taken.contains(id) || on_board.contains(id));
                        let kept = old_tracks
                            .iter()
                            .filter(|ids| ids.iter().all(|id| on_board.contains(id)))
                            .count();
                        // What the old copper leaves dead goes too.
                        let trimmed = view.trim_in_place();
                        let relaid = match (count, kept) {
                            (1, _) => "Re-routed.".to_string(),
                            (n, 0) => format!("Re-routed {n} routes."),
                            (n, kept) => format!(
                                "Re-routed {} of {n} routes; the rest already go the cheapest way.",
                                n - kept
                            ),
                        };
                        if trimmed.is_empty() {
                            relaid
                        } else {
                            format!("{relaid} {}", trimmed.note())
                        }
                    }
                };
                view.routing.say(said);
                cx.notify();
            },
            cx,
        );
    }

    /// The net of the pad picked, as an index into the netlist.
    pub(crate) fn picked_pad_net(&self) -> Option<usize> {
        self.picked_pad_site().and_then(|pad| pad.net)
    }

    /// The same, but not of a pad only lit by picking a connection in the
    /// list: once that's routed, the rest of its net wasn't asked for.
    pub(crate) fn selected_pad_net(&self) -> Option<usize> {
        self.picked_pad_net()
            .filter(|_| self.routing.picked_connections().is_empty())
    }

    /// The copper of the pad picked.
    pub(crate) fn picked_pad_site(&self) -> Option<PadSite> {
        let (placement, index) = self.pcb.pad()?;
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

    /// The picked pad's Actions card, if it's on a net: Re-route for the
    /// tracks ending on it, and Sketch and Paint layer for its net.
    pub(crate) fn pad_actions(&self, cx: &mut Context<Self>) -> Option<Div> {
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
        let left = match (on_net.len(), from_pad) {
            (0, _) => "Nothing left to route on this net.".into(),
            (n, 0) => format!("{n} left to route on this net, none from this pad."),
            (n, m) => format!("{n} left to route on this net, {m} from this pad."),
        };
        let reroute = match self.pad_reroutes().is_empty() {
            true => (
                Look::Off,
                "No routes that can be laid again end on this pad.",
            ),
            false => (Look::Plain, "Lay the tracks ending on this pad again."),
        };
        let reroute = action_icon(
            "pad-reroute",
            Icon::Reroute,
            reroute.0,
            ("Re-route".to_string(), reroute.1),
            cx,
            |this, cx| {
                let list = this.pad_reroutes();
                this.reroute_all(list, cx);
            },
        );
        let mut buttons = vec![reroute.into_any_element()];
        buttons.extend(self.sketch_icons(cx));
        Some(self.details_actions(buttons, Some(left), cx))
    }

    /// The routes of the tracks selected, to lay again (each once).
    pub(crate) fn selected_reroutes(&self) -> Vec<Reroute> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let mut out: Vec<Reroute> = Vec::new();
        for id in self.pcb.selection() {
            if out.iter().any(|re| re.tracks.contains(id)) {
                continue;
            }
            if let Some(re) = self.reroutable(board, *id) {
                out.push(re);
            }
        }
        out
    }

    /// Whether the router laid track or via `id`, or it was put there by hand.
    pub(super) fn copper_laid(&self, board: &Board, id: Uuid) -> &'static str {
        let laid = board
            .routes
            .iter()
            .any(|r| (r.tracks.contains(&id) || r.vias.contains(&id)) && r.intact(board));
        if laid {
            "laid by the router"
        } else if board.tracks.iter().any(|t| t.id == id) {
            "drawn by hand"
        } else {
            "placed by hand"
        }
    }

    /// The Actions card of a lone selected track or via: Re-route for a
    /// track, Sketch and Paint layer for its net, then what can be done to
    /// the track's `piece`, if one is picked.
    pub(super) fn copper_actions(
        &self,
        board: &Board,
        id: Uuid,
        piece: Option<TrackPiece>,
        cx: &mut Context<Self>,
    ) -> Div {
        let derived = self.derived();
        let left = self.copper_net(id).map(|n| {
            let list = &derived.connections.list;
            match list.iter().filter(|c| c.net == n).count() {
                0 => "Nothing left to route on this net.".to_string(),
                n => format!("{n} left to route on this net."),
            }
        });
        let mut buttons = Vec::new();
        if board.tracks.iter().any(|t| t.id == id) {
            let (look, help) = match self.reroutable(board, id) {
                Some(_) => (Look::Plain, "Lay this track's route again."),
                None => (
                    Look::Off,
                    "Only for tracks that run from one pad to another, with no branches.",
                ),
            };
            let reroute = action_icon(
                "track-reroute",
                Icon::Reroute,
                look,
                ("Re-route".to_string(), help),
                cx,
                move |this, cx| this.reroute_track(id, cx),
            );
            buttons.push(reroute.into_any_element());
        }
        buttons.extend(self.sketch_icons(cx));
        if piece.is_some() {
            let split = action_icon(
                "piece-split",
                Icon::SplitTrack,
                Look::Plain,
                (
                    "Split here".to_string(),
                    "Make two tracks of it, parted where you clicked.",
                ),
                cx,
                |this, cx| this.split_at_piece(cx),
            );
            let delete = action_icon(
                "piece-delete",
                Icon::Trash,
                Look::Plain,
                (
                    "Delete the piece".to_string(),
                    "Takes out the picked piece; the rest of the track stays.",
                ),
                cx,
                |this, cx| {
                    this.delete_track_piece();
                    cx.notify();
                },
            );
            buttons.extend([split.into_any_element(), delete.into_any_element()]);
        }
        self.details_actions(buttons, left, cx)
    }
}

/// Whether `a` and `b` have the same tracks and vias on their boards.
fn same_copper(a: &Drawing, b: &Drawing) -> bool {
    let copper = |d: &Drawing| {
        d.board_page_index()
            .and_then(|page| d.pages[page].board.as_ref())
            .map(|board| {
                let mut ids: Vec<Uuid> = board.tracks.iter().map(|t| t.id).collect();
                ids.extend(board.vias.iter().map(|v| v.id));
                ids.sort_unstable();
                ids
            })
    };
    copper(a) == copper(b)
}
