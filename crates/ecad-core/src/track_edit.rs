//! Editing part of a track: sliding one straight piece across (its
//! neighbours stretch, and the track's ends keep their place with a short
//! leg), moving one corner, splitting a track in two, taking out one piece,
//! giving one piece a width of its own, and cutting out the stretch a new
//! route replaces.

use uuid::Uuid;

use crate::board::{Board, CopperLayer, Track};
use crate::geometry::{Geometry, Pt};
use crate::netlist::TOLERANCE;
use crate::path_tidy::straighten;

/// Where along `path` a point is: the piece it's on, and how far along that
/// piece (0 at its start, 1 at its end).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PathPosition {
    pub piece: usize,
    pub along: f64,
}

impl PathPosition {
    /// Whether this comes before `other` going along the path.
    fn before(self, other: PathPosition) -> bool {
        (self.piece, self.along) < (other.piece, other.along)
    }
}

/// The point on `path` nearest `p`, and where along the path it is.
pub fn nearest_on(path: &[Pt], p: Pt) -> Option<(Pt, PathPosition)> {
    path.windows(2)
        .enumerate()
        .map(|(piece, w)| {
            let d = w[1] - w[0];
            let len2 = d.dot(d);
            let along = if len2 > 0.0 {
                ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (w[0] + d * along, PathPosition { piece, along })
        })
        .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
}

/// Where `p` lies on `path`, if it does.
pub fn position_on(path: &[Pt], p: Pt) -> Option<PathPosition> {
    let (q, at) = nearest_on(path, p)?;
    (q.distance(p) < TOLERANCE).then_some(at)
}

/// The corners of `path` up to `at`, and from `at` on: the two halves of it
/// cut there.
fn cut_at(path: &[Pt], at: PathPosition, p: Pt) -> (Vec<Pt>, Vec<Pt>) {
    let mut before = path[..=at.piece].to_vec();
    before.push(p);
    let mut after = vec![p];
    after.extend_from_slice(&path[at.piece + 1..]);
    (straighten(&before), straighten(&after))
}

/// `path` with piece `index` slid across by the part of `offset` across it.
/// Its neighbours stretch to follow; if it's the first or last piece, the
/// track's end keeps its place, joined by a short leg.
pub fn slide_piece(path: &[Pt], index: usize, offset: Pt) -> Vec<Pt> {
    if index + 1 >= path.len() {
        return path.to_vec();
    }
    let along = (path[index + 1] - path[index]).unit();
    let d = match along {
        Some(dir) => {
            let normal = Pt::new(-dir.y, dir.x);
            normal * offset.dot(normal)
        }
        None => offset,
    };
    let mut moved = path.to_vec();
    moved[index] += d;
    moved[index + 1] += d;
    if index + 2 == path.len() {
        moved.push(path[index + 1]);
    }
    if index == 0 {
        moved.insert(0, path[0]);
    }
    moved
}

/// `path` with corner `index` moved to `to`.
pub fn move_corner(path: &[Pt], index: usize, to: Pt) -> Vec<Pt> {
    let mut moved = path.to_vec();
    if let Some(corner) = moved.get_mut(index) {
        *corner = to;
    }
    moved
}

/// A track like `track` (its layer and width) through `points`.
fn like(track: &Track, points: Vec<Pt>) -> Track {
    Track::new(track.layer, track.width, points)
}

impl Board {
    fn track_index(&self, id: Uuid) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    /// Put `parts` (paths of at least two corners) in place of track `i`:
    /// the first keeps its id, the rest are new tracks like it.
    fn replace_track(&mut self, i: usize, parts: Vec<Vec<Pt>>) {
        let mut parts = parts.into_iter().filter(|p| p.len() >= 2);
        let old = self.tracks[i].clone();
        match parts.next() {
            Some(first) => self.tracks[i].points = first,
            None => {
                self.tracks.remove(i);
            }
        }
        self.tracks.extend(parts.map(|points| like(&old, points)));
    }

    /// Cut track `id` in two at the point on it nearest `at`. Returns the
    /// new track (the half beyond the cut), or `None` if the cut was at an
    /// end.
    pub fn split_track(&mut self, id: Uuid, at: Pt) -> Option<Uuid> {
        let i = self.track_index(id)?;
        let (p, position) = nearest_on(&self.tracks[i].points, at)?;
        let (before, after) = cut_at(&self.tracks[i].points, position, p);
        if before.len() < 2 || after.len() < 2 {
            return None;
        }
        self.replace_track(i, vec![before, after]);
        self.tracks.last().map(|t| t.id)
    }

    /// Put a via `diameter` across with a `drill` hole at `at`, cutting any
    /// track it lands part way along (between corners) so both halves end
    /// on it and join it. Its id, or `None` if there's a via there already.
    pub fn place_via(&mut self, at: Pt, diameter: f64, drill: f64) -> Option<Uuid> {
        if self.vias.iter().any(|v| v.at.distance(at) < TOLERANCE) {
            return None;
        }
        let crossing: Vec<Uuid> = self
            .tracks
            .iter()
            .filter(|track| {
                let on =
                    nearest_on(&track.points, at).is_some_and(|(q, _)| q.distance(at) < TOLERANCE);
                on && !track.points.iter().any(|p| p.distance(at) < TOLERANCE)
            })
            .map(|track| track.id)
            .collect();
        for id in crossing {
            self.split_track(id, at);
        }
        let via = crate::board::Via {
            id: Uuid::new_v4(),
            at,
            diameter,
            drill,
            span: None,
            net: None,
        };
        let id = via.id;
        self.vias.push(via);
        Some(id)
    }

    /// The track ends on via `id`: each track (on a layer the via reaches)
    /// with an end within the via's ring, and which corner that end is. A
    /// track with both ends on it is listed twice.
    pub fn ends_on_via(&self, id: Uuid) -> Vec<(Uuid, usize)> {
        let Some(via) = self.vias.iter().find(|v| v.id == id) else {
            return Vec::new();
        };
        let reach = via.diameter / 2.0 + TOLERANCE;
        let mut ends = Vec::new();
        for track in self.tracks.iter().filter(|t| via.on(t.layer)) {
            let last = track.points.len().saturating_sub(1);
            for index in [0, last] {
                if track.points[index].distance(via.at) <= reach
                    && !ends.contains(&(track.id, index))
                {
                    ends.push((track.id, index));
                }
            }
        }
        ends
    }

    /// Move via `id` to `to`, taking the track ends in `ends` (from
    /// [`Board::ends_on_via`]) with it. Whether anything moved.
    pub fn move_via(&mut self, id: Uuid, ends: &[(Uuid, usize)], to: Pt) -> bool {
        let Some(via) = self.vias.iter_mut().find(|v| v.id == id) else {
            return false;
        };
        if via.at == to {
            return false;
        }
        via.at = to;
        for &(track, index) in ends {
            if let Some(corner) = self
                .tracks
                .iter_mut()
                .find(|t| t.id == track)
                .and_then(|t| t.points.get_mut(index))
            {
                *corner = to;
            }
        }
        true
    }

    /// Take piece `index` out of track `id`, leaving what's either side as
    /// tracks of their own. Whether it was there to take.
    pub fn delete_piece(&mut self, id: Uuid, index: usize) -> bool {
        let Some(i) = self.track_index(id) else {
            return false;
        };
        let points = &self.tracks[i].points;
        if index + 1 >= points.len() {
            return false;
        }
        let before = points[..=index].to_vec();
        let after = points[index + 1..].to_vec();
        self.replace_track(i, vec![before, after]);
        true
    }

    /// Give piece `index` of track `id` a `width` of its own: it becomes a
    /// track by itself (keeping the id), the rest new tracks either side.
    /// Whether anything changed.
    pub fn set_piece_width(&mut self, id: Uuid, index: usize, width: f64) -> bool {
        let Some(i) = self.track_index(id) else {
            return false;
        };
        let track = &self.tracks[i];
        if width <= 0.0 || index + 1 >= track.points.len() || (track.width - width).abs() < 1e-9 {
            return false;
        }
        let piece = vec![track.points[index], track.points[index + 1]];
        let before = track.points[..=index].to_vec();
        let after = track.points[index + 1..].to_vec();
        let old = track.clone();
        self.tracks[i].points = piece;
        self.tracks[i].width = width;
        self.tracks.extend(
            [before, after]
                .into_iter()
                .filter(|p| p.len() >= 2)
                .map(|points| like(&old, points)),
        );
        true
    }

    /// A new route on `layer` from `from` to `to`: if both lie on one track
    /// there, the stretch of it between them is cut out, the new route
    /// taking its place. Whether anything was cut.
    pub fn replace_stretch(&mut self, layer: CopperLayer, from: Pt, to: Pt) -> bool {
        if from.distance(to) < TOLERANCE {
            return false;
        }
        let found = self.tracks.iter().enumerate().find_map(|(i, track)| {
            if track.layer != layer {
                return None;
            }
            let a = position_on(&track.points, from)?;
            let b = position_on(&track.points, to)?;
            Some((i, a, b))
        });
        let Some((i, a, b)) = found else {
            return false;
        };
        let ((first, p), (second, q)) = if a.before(b) {
            ((a, from), (b, to))
        } else {
            ((b, to), (a, from))
        };
        let points = self.tracks[i].points.clone();
        let (keep_start, _) = cut_at(&points, first, p);
        let (_, keep_end) = cut_at(&points, second, q);
        self.replace_track(i, vec![keep_start, keep_end]);
        true
    }
}

/// The piece of `path` nearest `p`, within `reach`: the one under the
/// pointer.
pub fn piece_at(path: &[Pt], p: Pt, reach: f64) -> Option<usize> {
    path.windows(2)
        .enumerate()
        .map(|(i, w)| (i, Geometry::distance_to_segment(p, w[0], w[1])))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_via_placed_part_way_along_a_track_cuts_it_so_both_halves_join_it() {
        let track = Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)],
        );
        let mut board = Board {
            tracks: vec![track],
            ..Board::default()
        };
        let at = Pt::new(4.0, 0.0);
        assert!(board.place_via(at, 0.6, 0.3).is_some());
        assert_eq!(board.vias.len(), 1);
        assert_eq!(board.tracks.len(), 2);
        for track in &board.tracks {
            let ends = [track.points[0], *track.points.last().unwrap()];
            assert!(ends.iter().any(|p| p.distance(at) < 1e-9), "{track:?}");
        }
        // One there already: none added, nothing cut.
        assert!(board.place_via(at, 0.6, 0.3).is_none());
        assert_eq!((board.vias.len(), board.tracks.len()), (1, 2));
        // Off any track, or on a corner: nothing to cut.
        assert!(board.place_via(Pt::new(0.0, 0.0), 0.6, 0.3).is_some());
        assert!(board.place_via(Pt::new(5.0, 5.0), 0.6, 0.3).is_some());
        assert_eq!((board.vias.len(), board.tracks.len()), (3, 2));
    }

    fn pts(points: &[(f64, f64)]) -> Vec<Pt> {
        points.iter().map(|&(x, y)| Pt::new(x, y)).collect()
    }

    fn board(points: &[(f64, f64)]) -> (Board, Uuid) {
        let track = Track::new(CopperLayer::Top, 0.25, pts(points));
        let id = track.id;
        (
            Board {
                tracks: vec![track],
                ..Board::default()
            },
            id,
        )
    }

    #[test]
    fn sliding_a_middle_piece_stretches_its_neighbours() {
        let path = pts(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (20.0, 10.0)]);
        // Only the part across the piece counts.
        let moved = slide_piece(&path, 1, Pt::new(3.0, 7.0));
        assert_eq!(
            moved,
            pts(&[(0.0, 0.0), (13.0, 0.0), (13.0, 10.0), (20.0, 10.0)])
        );
    }

    #[test]
    fn sliding_an_end_piece_keeps_the_end_with_a_leg() {
        let path = pts(&[(0.0, 0.0), (10.0, 0.0)]);
        let moved = slide_piece(&path, 0, Pt::new(0.0, 2.0));
        assert_eq!(
            moved,
            pts(&[(0.0, 0.0), (0.0, 2.0), (10.0, 2.0), (10.0, 0.0)])
        );
    }

    #[test]
    fn a_track_splits_where_asked() {
        let (mut board, id) = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
        let new = board.split_track(id, Pt::new(4.0, 0.3)).unwrap();
        let first = board.tracks.iter().find(|t| t.id == id).unwrap();
        let second = board.tracks.iter().find(|t| t.id == new).unwrap();
        assert_eq!(first.points, pts(&[(0.0, 0.0), (4.0, 0.0)]));
        assert_eq!(second.points, pts(&[(4.0, 0.0), (10.0, 0.0), (10.0, 10.0)]));
        // Not at an end.
        assert_eq!(board.split_track(id, Pt::new(0.0, 0.0)), None);
    }

    #[test]
    fn deleting_a_piece_leaves_both_sides() {
        let (mut board, id) = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (20.0, 10.0)]);
        assert!(board.delete_piece(id, 1));
        assert_eq!(board.tracks.len(), 2);
        assert_eq!(board.tracks[0].points, pts(&[(0.0, 0.0), (10.0, 0.0)]));
        assert_eq!(board.tracks[1].points, pts(&[(10.0, 10.0), (20.0, 10.0)]));
    }

    #[test]
    fn a_piece_takes_its_own_width() {
        let (mut board, id) = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
        assert!(board.set_piece_width(id, 1, 0.5));
        let piece = board.tracks.iter().find(|t| t.id == id).unwrap();
        assert_eq!((piece.width, piece.points.len()), (0.5, 2));
        assert_eq!(board.tracks.len(), 2);
        assert!(!board.set_piece_width(id, 0, 0.5));
    }

    #[test]
    fn a_new_route_replaces_the_stretch_between_its_ends() {
        let (mut board, _) = board(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0)]);
        assert!(board.replace_stretch(CopperLayer::Top, Pt::new(15.0, 0.0), Pt::new(5.0, 0.0)));
        assert_eq!(board.tracks.len(), 2);
        assert_eq!(board.tracks[0].points, pts(&[(0.0, 0.0), (5.0, 0.0)]));
        assert_eq!(
            board.tracks[1].points,
            pts(&[(15.0, 0.0), (20.0, 0.0), (20.0, 10.0)])
        );
        // Not on another layer.
        assert!(!board.replace_stretch(CopperLayer::Bottom, Pt::new(1.0, 0.0), Pt::new(2.0, 0.0)));
    }

    #[test]
    fn dragging_a_via_takes_the_track_ends_on_it_along() {
        let at = Pt::new(5.0, 0.0);
        let left = Track::new(CopperLayer::Top, 0.25, pts(&[(0.0, 0.0), (5.0, 0.0)]));
        let right = Track::new(CopperLayer::Bottom, 0.25, pts(&[(5.1, 0.0), (10.0, 0.0)]));
        // Passing by, its ends away from the via: it stays.
        let by = Track::new(CopperLayer::Top, 0.25, pts(&[(0.0, 2.0), (10.0, 2.0)]));
        let mut board = Board {
            tracks: vec![left.clone(), right.clone(), by.clone()],
            ..Board::default()
        };
        let via = board.place_via(at, 0.6, 0.3).unwrap();
        let ends = board.ends_on_via(via);
        assert_eq!(ends, vec![(left.id, 1), (right.id, 0)]);

        let to = Pt::new(5.0, 1.0);
        assert!(board.move_via(via, &ends, to));
        assert_eq!(board.vias[0].at, to);
        let track = |id| board.tracks.iter().find(|t| t.id == id).unwrap();
        assert_eq!(track(left.id).points, pts(&[(0.0, 0.0), (5.0, 1.0)]));
        assert_eq!(track(right.id).points, pts(&[(5.0, 1.0), (10.0, 0.0)]));
        assert_eq!(track(by.id).points, by.points);
        // Already there: nothing moves.
        assert!(!board.move_via(via, &ends, to));
    }

    #[test]
    fn a_blind_via_takes_only_the_ends_on_its_layers() {
        let at = Pt::new(5.0, 0.0);
        let top = Track::new(CopperLayer::Top, 0.25, pts(&[(0.0, 0.0), (5.0, 0.0)]));
        let bottom = Track::new(CopperLayer::Bottom, 0.25, pts(&[(5.0, 0.0), (9.0, 0.0)]));
        let mut board = Board {
            tracks: vec![top.clone(), bottom],
            ..Board::default()
        };
        let via = board.place_via(at, 0.6, 0.3).unwrap();
        board.vias[0].span = Some([CopperLayer::Top, CopperLayer::Inner(1)]);
        assert_eq!(board.ends_on_via(via), vec![(top.id, 1)]);
    }
}
