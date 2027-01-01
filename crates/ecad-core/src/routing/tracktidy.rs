//! Keeps a board's tracks clean after edits, by the same rules as the
//! schematic's wires (see `path_tidy`). On each copper layer, a track that
//! doubles back or loops loses the part that leads nowhere, unless a pad,
//! via or other track meets that part; and tracks of the same width that
//! duplicate, overlap or meet end to end become one, though not where a
//! pad, via or third track also connects.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::Board;
use crate::geometry::Pt;
use crate::netlist::TOLERANCE;
use crate::path_tidy::{
    collinear_union, covers, cut_strays, join_ends, on_path, straighten, Anchor,
};

impl Board {
    /// What track `i` connects to besides itself: `pads`, the vias, and
    /// the other tracks' corners on its layer.
    fn track_anchors(&self, i: usize, pads: &[Anchor]) -> Vec<Anchor> {
        let track = &self.tracks[i];
        let mut anchors: Vec<Anchor> = pads.to_vec();
        anchors.extend(
            self.vias
                .iter()
                .map(|via| Anchor::disc(via.at, via.diameter / 2.0)),
        );
        for (j, other) in self.tracks.iter().enumerate() {
            if j != i && other.layer == track.layer {
                anchors.push(Anchor::path(&other.points, other.width / 2.0));
            }
        }
        anchors
    }

    /// Whether anything but tracks `a` and `b` connects at `p`: one of
    /// `pads`, a via, or another track on their layer.
    fn other_connection(&self, p: Pt, a: usize, b: usize, pads: &[Anchor]) -> bool {
        let layer = self.tracks[a].layer;
        pads.iter().any(|pad| {
            pad.path
                .iter()
                .any(|q| q.distance(p) < pad.radius + TOLERANCE)
        }) || self
            .vias
            .iter()
            .any(|via| via.at.distance(p) < via.diameter / 2.0 + TOLERANCE)
            || self.tracks.iter().enumerate().any(|(j, other)| {
                j != a && j != b && other.layer == layer && on_path(p, &other.points)
            })
    }

    /// Tidy the tracks on the board: those in `only` (and what they merge
    /// with), or with `None` every one. `pads` are where the footprints'
    /// pads are (the board's own vias are added). Returns which track each
    /// removed track was merged into, so a selection can follow it.
    ///
    /// Tidying only the tracks just edited leaves alone tracks split on
    /// purpose elsewhere, which would otherwise join up again.
    pub fn tidy_tracks(
        &mut self,
        pads: &[Anchor],
        only: Option<&HashSet<Uuid>>,
    ) -> HashMap<Uuid, Uuid> {
        let mut scope: Option<HashSet<Uuid>> = only.cloned();
        let in_scope = |scope: &Option<HashSet<Uuid>>, id: Uuid| {
            scope.as_ref().is_none_or(|ids| ids.contains(&id))
        };
        // The new router's tracks are left as laid, so they can re-flow.
        let routed = self.routed_tracks();
        let mut merged_into: HashMap<Uuid, Uuid> = HashMap::new();
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..self.tracks.len() {
                let id = self.tracks[i].id;
                if !in_scope(&scope, id) || routed.contains(&id) {
                    continue;
                }
                let anchors = self.track_anchors(i, pads);
                let tidied = cut_strays(&self.tracks[i].points, &anchors);
                if tidied.len() >= 2 && tidied != self.tracks[i].points {
                    self.tracks[i].points = tidied;
                    changed = true;
                }
            }
            'search: for a in 0..self.tracks.len() {
                for b in 0..self.tracks.len() {
                    let (ta, tb) = (&self.tracks[a], &self.tracks[b]);
                    if a == b || ta.layer != tb.layer || ta.points.len() < 2 {
                        continue;
                    }
                    if !in_scope(&scope, ta.id) && !in_scope(&scope, tb.id) {
                        continue;
                    }
                    if routed.contains(&ta.id) || routed.contains(&tb.id) {
                        continue;
                    }
                    let same_width = (ta.width - tb.width).abs() < 1e-9;
                    let joined = if tb.width <= ta.width + 1e-9 && covers(&ta.points, &tb.points) {
                        Some(ta.points.clone())
                    } else if !same_width {
                        None
                    } else if let Some(union) = collinear_union(&ta.points, &tb.points) {
                        Some(union)
                    } else {
                        join_ends(&ta.points, &tb.points)
                            .filter(|(meet, _)| !self.other_connection(*meet, a, b, pads))
                            .map(|(_, joined)| joined)
                    };
                    let Some(points) = joined else {
                        continue;
                    };
                    let (id_a, id_b) = (ta.id, tb.id);
                    self.tracks[a].points = straighten(&points);
                    merged_into.insert(id_b, id_a);
                    if let Some(ids) = scope.as_mut() {
                        ids.insert(id_a);
                    }
                    self.tracks.remove(b);
                    changed = true;
                    break 'search;
                }
            }
        }
        // Follow chains (c merged into b, b into a) to the surviving track.
        merged_into
            .keys()
            .map(|&id| {
                let mut target = id;
                while let Some(&next) = merged_into.get(&target) {
                    target = next;
                }
                (id, target)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{CopperLayer, Track, Via};

    fn track(points: &[(f64, f64)]) -> Track {
        Track::new(
            CopperLayer::Top,
            0.25,
            points.iter().map(|&(x, y)| Pt::new(x, y)).collect(),
        )
    }

    fn board(tracks: Vec<Track>) -> Board {
        Board {
            tracks,
            ..Board::default()
        }
    }

    #[test]
    fn duplicates_overlaps_and_meeting_ends_join() {
        let a = track(&[(0.0, 0.0), (10.0, 0.0)]);
        let duplicate = track(&[(10.0, 0.0), (0.0, 0.0)]);
        let overlap = track(&[(5.0, 0.0), (15.0, 0.0)]);
        let onward = track(&[(15.0, 0.0), (15.0, 5.0)]);
        let id = a.id;
        let mut board = board(vec![a, duplicate, overlap, onward]);
        let merged = board.tidy_tracks(&[], None);
        assert_eq!(board.tracks.len(), 1);
        assert_eq!(board.tracks[0].id, id);
        assert_eq!(
            board.tracks[0].points,
            vec![Pt::new(0.0, 0.0), Pt::new(15.0, 0.0), Pt::new(15.0, 5.0)]
        );
        assert_eq!(merged.len(), 3);
        assert!(merged.values().all(|&into| into == id));
    }

    #[test]
    fn other_widths_and_layers_stay_apart() {
        let a = track(&[(0.0, 0.0), (10.0, 0.0)]);
        let mut wider = track(&[(10.0, 0.0), (20.0, 0.0)]);
        wider.width = 0.5;
        let mut below = track(&[(0.0, 0.0), (10.0, 0.0)]);
        below.layer = CopperLayer::Bottom;
        let mut board = board(vec![a, wider, below]);
        assert!(board.tidy_tracks(&[], None).is_empty());
        assert_eq!(board.tracks.len(), 3);
    }

    #[test]
    fn only_the_tracks_asked_for_are_tidied() {
        // Two halves of a track split on purpose stay apart while a new
        // track elsewhere is tidied.
        let halves = [
            track(&[(0.0, 0.0), (5.0, 0.0)]),
            track(&[(5.0, 0.0), (10.0, 0.0)]),
        ];
        let new = track(&[(0.0, 20.0), (5.0, 20.0), (10.0, 20.0)]);
        let only = HashSet::from([new.id]);
        let mut board = board(vec![halves[0].clone(), halves[1].clone(), new]);
        board.tidy_tracks(&[], Some(&only));
        assert_eq!(board.tracks.len(), 3);
        assert_eq!(board.tracks[2].points.len(), 2);
    }

    #[test]
    fn ends_meeting_at_a_via_stay_apart() {
        let mut board = board(vec![
            track(&[(0.0, 0.0), (10.0, 0.0)]),
            track(&[(10.0, 0.0), (10.0, 5.0)]),
        ]);
        board.vias.push(Via {
            id: Uuid::new_v4(),
            at: Pt::new(10.0, 0.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        });
        board.tidy_tracks(&[], None);
        assert_eq!(board.tracks.len(), 2);
    }

    #[test]
    fn a_stray_loop_goes_but_one_to_a_via_stays() {
        let looped = &[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (5.0, 0.0), (10.0, 0.0)];
        let mut plain = board(vec![track(looped)]);
        plain.tidy_tracks(&[], None);
        assert_eq!(
            plain.tracks[0].points,
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)]
        );
        let mut with_via = board(vec![track(looped)]);
        with_via.vias.push(Via {
            id: Uuid::new_v4(),
            at: Pt::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        });
        with_via.tidy_tracks(&[], None);
        assert_eq!(with_via.tracks[0].points.len(), 5);
    }
}
