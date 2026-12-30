//! The user's own text on the board ([`BoardText`], kept in `Board::texts`),
//! straight or along an arc. On the silkscreen it's made: the Gerbers and
//! the board view both draw its [`strokes`](BoardText::strokes). (The loose
//! drawing in `Board::drafts` is a footprint being drawn, and never made.)

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::arc_path::ArcPath;
use crate::board::{Board, FootprintLayer};
use crate::copper_edit::{mm, parse_mm};
use crate::geometry::{Pt, Rect};
use crate::gerber::{bent_strokes, text_width};
use crate::reference_spot::silk_pen;

/// The smallest arc a text is first bent round, in millimetres.
const LEAST_BEND: f64 = 5.0;

/// Text of the user's own on the board, in board millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardText {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub text: String,
    /// The middle of the words, halfway up a capital.
    pub at: Pt,
    /// Radians anticlockwise, seen from above, on either face.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// A capital's height.
    #[serde(default = "default_size")]
    pub size: f64,
    /// The arc the words follow: 0 is straight, more arches them over the
    /// arc's centre, and less hangs them below it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    #[serde(default = "default_layer")]
    pub layer: FootprintLayer,
    /// On the bottom face, where it's mirrored, to read true from below.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// Fields from a newer eCad, kept so that saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn default_size() -> f64 {
    1.0
}

fn default_layer() -> FootprintLayer {
    FootprintLayer::Silk
}

impl BoardText {
    /// Straight text, 1 mm tall, on the top silkscreen.
    pub fn new(text: impl Into<String>, at: Pt) -> Self {
        Self {
            id: Uuid::new_v4(),
            text: text.into(),
            at,
            rotation: 0.0,
            size: default_size(),
            radius: 0.0,
            layer: default_layer(),
            back: false,
            extra: Default::default(),
        }
    }

    pub fn is_straight(&self) -> bool {
        self.radius == 0.0
    }

    /// Lay it out straight, or along an arc. The middle of the words stays
    /// where it is, facing the same way.
    pub fn set_straight(&mut self, straight: bool) {
        if straight {
            self.radius = 0.0;
        } else if self.is_straight() {
            // Round no more than half a circle.
            let radius = (self.width() / PI).max(LEAST_BEND);
            self.radius = (radius * 10.0).ceil() / 10.0;
        }
    }

    /// How long the words are, along their line.
    pub fn width(&self) -> f64 {
        text_width(&self.text, self.size)
    }

    /// How wide the pen that draws it is.
    pub fn pen(&self) -> f64 {
        silk_pen(self.size)
    }

    /// Where `p`, measured from the middle of the words as they read, is on
    /// the board.
    fn world(&self, p: Pt) -> Pt {
        let x = if self.back { -p.x } else { p.x };
        self.at + Pt::new(x, p.y).rotated(self.rotation, Pt::ORIGIN)
    }

    /// What's drawn, on the board: mirrored on the bottom, as it's made.
    pub fn strokes(&self) -> Vec<ArcPath> {
        bent_strokes(&self.text, self.size, self.radius)
            .iter()
            .map(|path| path.placed(|p| self.world(p)))
            .collect()
    }

    /// The area it covers, with the pen's width.
    pub fn bounds(&self) -> Rect {
        let points = self.strokes().into_iter().flat_map(|path| path.flat());
        points
            .map(|p| Rect::from_corners(p, p))
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| Rect::from_corners(self.at, self.at))
            .inset(self.pen() / 2.0)
    }

    /// How far `p` is from its line of letters: 0 on or between them.
    pub fn distance_to(&self, p: Pt) -> f64 {
        let turned = p.rotated(-self.rotation, self.at) - self.at;
        let x = if self.back { -turned.x } else { turned.x };
        // Along the words, and up from the middle of them.
        let (along, up) = if self.is_straight() {
            (x, turned.y)
        } else {
            let out = Pt::new(x, turned.y + self.radius);
            let side = self.radius.signum();
            let angle = (out.x * side).atan2(out.y * side);
            (
                angle * self.radius,
                out.distance(Pt::ORIGIN) * side - self.radius,
            )
        };
        let past = |v: f64, half: f64| (v.abs() - half).max(0.0);
        let half = self.pen() / 2.0;
        past(along, self.width() / 2.0 + half).hypot(past(up, self.size / 2.0 + half))
    }

    pub fn move_by(&mut self, d: Pt) {
        self.at += d;
    }

    /// Turn by `angle` radians anticlockwise about `about`.
    pub fn rotate(&mut self, angle: f64, about: Pt) {
        self.at = self.at.rotated(angle, about);
        self.rotation = (self.rotation + angle).rem_euclid(TAU);
    }
}

/// One value of a text that's typed. (Its layer, face and shape are picked
/// with buttons.)
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BoardTextField {
    Words,
    X,
    Y,
    Height,
    /// Degrees anticlockwise.
    Angle,
    /// The arc's radius, whichever way it bends.
    Radius,
}

impl BoardTextField {
    pub fn label(self) -> &'static str {
        match self {
            BoardTextField::Words => "Text",
            BoardTextField::X => "X",
            BoardTextField::Y => "Y",
            BoardTextField::Height => "Height",
            BoardTextField::Angle => "Angle",
            BoardTextField::Radius => "Radius",
        }
    }

    /// The field's value for `text`, as shown.
    pub fn value(self, text: &BoardText) -> String {
        match self {
            BoardTextField::Words => text.text.clone(),
            BoardTextField::X => mm(text.at.x),
            BoardTextField::Y => mm(text.at.y),
            BoardTextField::Height => mm(text.size),
            BoardTextField::Angle => mm(text.rotation.to_degrees().rem_euclid(360.0)),
            BoardTextField::Radius => mm(text.radius.abs()),
        }
    }

    /// Set the field of the board's text `id` from what was `typed`. Refuses
    /// what makes no sense: no words, no height, or an arc tighter than the
    /// letters. Returns whether anything changed.
    pub fn apply(self, board: &mut Board, id: Uuid, typed: &str) -> bool {
        let Some(text) = board.texts.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        // Showing three places, one left as it was changes nothing.
        if typed.trim() == self.value(text) {
            return false;
        }
        if self == BoardTextField::Words {
            let words = typed.trim();
            if words.is_empty() {
                return false;
            }
            text.text = words.to_string();
            return true;
        }
        let Some(v) = parse_mm(typed.trim().trim_end_matches('°')) else {
            return false;
        };
        match self {
            BoardTextField::X => text.at.x = v,
            BoardTextField::Y => text.at.y = v,
            BoardTextField::Height if v > 0.0 && (text.is_straight() || text.radius.abs() >= v) => {
                text.size = v
            }
            BoardTextField::Angle => text.rotation = v.rem_euclid(360.0).to_radians(),
            BoardTextField::Radius if !text.is_straight() && v >= text.size => {
                text.radius = v * text.radius.signum()
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn points(text: &BoardText) -> Vec<Pt> {
        text.strokes().iter().flat_map(ArcPath::flat).collect()
    }

    #[test]
    fn straight_text_is_the_silkscreens_own() {
        for back in [false, true] {
            let mut text = BoardText::new("R2 v1.0", Pt::new(4.0, 5.0));
            text.back = back;
            let silk = crate::gerber::silk_strokes(&text.text, 1.0, text.at, back);
            let silk: Vec<Pt> = silk.iter().flat_map(ArcPath::flat).collect();
            let ours = points(&text);
            assert_eq!(silk.len(), ours.len());
            assert!(silk.iter().zip(ours).all(|(a, b)| a.distance(b) < 1e-9));
        }
    }

    #[test]
    fn curved_text_follows_its_arc_either_way() {
        for (radius, rotation, back) in [(6.0, 0.0, false), (-6.0, 0.4, false), (6.0, 2.0, true)] {
            let mut text = BoardText::new("HHHHHHHHHH", Pt::new(1.0, 2.0));
            (text.radius, text.rotation, text.back) = (radius, rotation, back);
            let up = Pt::polar(1.0, rotation + FRAC_PI_2);
            let center = text.at - up * radius;
            // Every H reaches from half a letter inside the arc to half
            // outside it.
            let far = points(&text).into_iter().map(|p| p.distance(center));
            let (low, high) = far.fold((f64::MAX, 0.0_f64), |(a, b), d| (a.min(d), b.max(d)));
            assert!(
                (5.4..5.7).contains(&low) && (6.5..6.6).contains(&high),
                "{low} {high}"
            );
            // The words are as wide round the arc as in a line, and picked
            // anywhere along it.
            for p in points(&text) {
                assert!(text.distance_to(p) < 1e-9);
            }
            assert!(text.distance_to(center) > 5.0);
            // The area has room for the pen.
            let area = text.bounds();
            let inner = area.inset(-text.pen() / 2.0 + 1e-9);
            assert!(area.w > inner.w && points(&text).iter().all(|p| inner.contains(*p)));
        }
    }

    #[test]
    fn text_on_the_bottom_mirrors_the_top() {
        let mut top = BoardText::new("Ab", Pt::ORIGIN);
        top.radius = 5.0;
        let bottom = BoardText {
            back: true,
            ..top.clone()
        };
        for (a, b) in points(&top).into_iter().zip(points(&bottom)) {
            assert!((a.x + b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
        }
    }

    #[test]
    fn bending_and_straightening_leave_the_middle_be() {
        let mut text = BoardText::new("A rather long line of words", Pt::new(3.0, 3.0));
        text.set_straight(false);
        assert!(text.width() <= PI * text.radius + 1e-9);
        let bent = text.radius;
        text.set_straight(false);
        assert_eq!((text.radius, text.at), (bent, Pt::new(3.0, 3.0)));
        text.set_straight(true);
        assert!(text.is_straight());
    }

    #[test]
    fn fields_edit_and_refuse_nonsense() {
        let mut board = Board::default();
        let text = BoardText::new("eCad", Pt::new(1.0, 2.0));
        let id = text.id;
        board.texts.push(text);
        let mut set = |field: BoardTextField, typed: &str| field.apply(&mut board, id, typed);
        assert!(set(BoardTextField::Words, " Hello "));
        assert!(!set(BoardTextField::Words, "  "));
        assert!(!set(BoardTextField::X, "1"));
        assert!(set(BoardTextField::Angle, "450°"));
        assert!(!set(BoardTextField::Height, "0"));
        assert!(set(BoardTextField::Height, "2 mm"));
        // Straight, it has no arc.
        assert!(!set(BoardTextField::Radius, "8"));
        board.texts[0].radius = -6.0;
        let mut set = |field: BoardTextField, typed: &str| field.apply(&mut board, id, typed);
        assert!(!set(BoardTextField::Radius, "1"));
        assert!(!set(BoardTextField::Height, "7"));
        assert!(set(BoardTextField::Radius, "8"));
        let text = &board.texts[0];
        assert_eq!(
            (text.text.as_str(), text.size, text.radius),
            ("Hello", 2.0, -8.0)
        );
        assert_eq!(BoardTextField::Angle.value(text), "90");
        assert_eq!(BoardTextField::Radius.value(text), "8");
    }
}
