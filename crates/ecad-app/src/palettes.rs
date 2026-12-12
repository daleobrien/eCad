//! Floating palettes: where each activity is (docked in the left panel,
//! floating over the canvas, rolled up to its title bar, or parked), and
//! which floating one is in front. Pure, so it is tested without a window;
//! the view draws it (`sheet_view/palette_view.rs`). The layout's text form
//! is one line per activity that isn't docked (see docs/ui_plan.md):
//!
//! ```text
//! float layers 820 140 220 180
//! rolled check 40 400 260 300
//! ```

use crate::activity::{Activity, ALL};

/// A palette's frame in window pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub(crate) const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub(crate) fn right(&self) -> f32 {
        self.x + self.w
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

/// Where an activity is.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum Place {
    /// In the left panel (shown when it's the chosen activity).
    Docked,
    /// Over the canvas.
    Floating(Rect),
    /// Over the canvas, title bar only; the rect is kept for unrolling.
    Rolled(Rect),
    /// Put away while the focus doesn't suit it (U5); the rect is kept
    /// for when it comes back.
    #[allow(dead_code)] // parking comes in U5
    Parked(Rect),
}

/// A palette's title bar height: a rolled palette is this tall.
pub(crate) const HEADER_H: f32 = 26.0;
/// A torn-off palette's size.
pub(crate) const DEFAULT_SIZE: (f32, f32) = (300.0, 380.0);
/// The smallest a palette can be resized to.
pub(crate) const MIN_SIZE: (f32, f32) = (180.0, 100.0);
/// How much of a title bar is kept on screen when the window shrinks.
const KEEP: f32 = 60.0;
/// The gap between the left panel and a palette floated beside it, and
/// the step between palettes that would land on the same spot.
const GAP: f32 = 12.0;
const STAGGER: f32 = 24.0;

/// Every activity's place, and the order of the ones not docked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Palettes {
    /// Activities that aren't docked, front first.
    order: Vec<(Activity, Place)>,
}

impl Palettes {
    pub(crate) fn place(&self, a: Activity) -> Place {
        self.order
            .iter()
            .find(|(b, _)| *b == a)
            .map(|(_, place)| *place)
            .unwrap_or(Place::Docked)
    }

    pub(crate) fn is_docked(&self, a: Activity) -> bool {
        self.place(a) == Place::Docked
    }

    /// Floating or rolled up: over the canvas.
    pub(crate) fn is_floating(&self, a: Activity) -> bool {
        matches!(self.place(a), Place::Floating(_) | Place::Rolled(_))
    }

    /// The palettes over the canvas, back first (the order to draw them).
    pub(crate) fn back_to_front(&self) -> Vec<(Activity, Place)> {
        self.order
            .iter()
            .rev()
            .filter(|(_, place)| matches!(place, Place::Floating(_) | Place::Rolled(_)))
            .copied()
            .collect()
    }

    /// The part of a palette that shows: all of it, or its title bar.
    pub(crate) fn shown_rect(place: Place) -> Option<Rect> {
        match place {
            Place::Floating(r) => Some(r),
            Place::Rolled(r) => Some(Rect { h: HEADER_H, ..r }),
            Place::Docked | Place::Parked(_) => None,
        }
    }

    /// The front palette under a point, if any.
    pub(crate) fn hit(&self, x: f32, y: f32) -> Option<Activity> {
        self.order.iter().find_map(|(a, place)| {
            Self::shown_rect(*place)
                .filter(|r| r.contains(x, y))
                .map(|_| *a)
        })
    }

    /// Put `a` in front with `place`.
    fn set_front(&mut self, a: Activity, place: Place) {
        self.order.retain(|(b, _)| *b != a);
        self.order.insert(0, (a, place));
    }

    fn set(&mut self, a: Activity, place: Place) {
        if let Some(entry) = self.order.iter_mut().find(|(b, _)| *b == a) {
            entry.1 = place;
        }
    }

    /// Float `a` beside `beside` (the left panel) at the default size,
    /// stepped down and right past any palette already there.
    pub(crate) fn tear_off(&mut self, a: Activity, beside: Rect) {
        let mut origin = (beside.right() + GAP, beside.y);
        while self.order.iter().any(|(b, place)| {
            *b != a
                && Self::shown_rect(*place)
                    .is_some_and(|r| (r.x - origin.0).abs() < 1.0 && (r.y - origin.1).abs() < 1.0)
        }) {
            origin = (origin.0 + STAGGER, origin.1 + STAGGER);
        }
        self.float_at(a, origin);
    }

    /// Float `a` at the default size with its top left at `origin`.
    pub(crate) fn float_at(&mut self, a: Activity, origin: (f32, f32)) {
        let (w, h) = DEFAULT_SIZE;
        self.set_front(a, Place::Floating(Rect::new(origin.0, origin.1, w, h)));
    }

    /// Back into the left panel.
    pub(crate) fn dock(&mut self, a: Activity) {
        self.order.retain(|(b, _)| *b != a);
    }

    /// Closed: docked again, though the panel needn't show it.
    pub(crate) fn close(&mut self, a: Activity) {
        self.dock(a);
    }

    /// Roll up to the title bar, or down again.
    pub(crate) fn roll(&mut self, a: Activity) {
        match self.place(a) {
            Place::Floating(r) => self.set(a, Place::Rolled(r)),
            Place::Rolled(r) => self.set(a, Place::Floating(r)),
            Place::Docked | Place::Parked(_) => {}
        }
    }

    /// Bring `a` to the front.
    pub(crate) fn raise(&mut self, a: Activity) {
        if let Some(i) = self.order.iter().position(|(b, _)| *b == a) {
            let entry = self.order.remove(i);
            self.order.insert(0, entry);
        }
    }

    /// Raise `a` and unroll it: what clicking its bar button does.
    pub(crate) fn show(&mut self, a: Activity) {
        if let Place::Rolled(r) = self.place(a) {
            self.set(a, Place::Floating(r));
        }
        self.raise(a);
    }

    fn with_rect(&mut self, a: Activity, change: impl Fn(Rect) -> Rect) {
        let place = match self.place(a) {
            Place::Floating(r) => Place::Floating(change(r)),
            Place::Rolled(r) => Place::Rolled(change(r)),
            other => other,
        };
        self.set(a, place);
    }

    /// Move `a`'s top left to `origin`.
    pub(crate) fn move_to(&mut self, a: Activity, origin: (f32, f32)) {
        self.with_rect(a, |r| Rect {
            x: origin.0,
            y: origin.1,
            ..r
        });
    }

    /// Resize `a`, no smaller than [`MIN_SIZE`].
    pub(crate) fn resize(&mut self, a: Activity, size: (f32, f32)) {
        self.with_rect(a, |r| Rect {
            w: size.0.max(MIN_SIZE.0),
            h: size.1.max(MIN_SIZE.1),
            ..r
        });
    }

    /// Dropped at a point: docks `a` if the point is over `panel` (the
    /// left panel and activity bar). Says whether it docked.
    pub(crate) fn drop_at(&mut self, a: Activity, point: (f32, f32), panel: Rect) -> bool {
        if panel.contains(point.0, point.1) {
            self.dock(a);
            true
        } else {
            false
        }
    }

    /// Keep every palette's title bar within `window` (enough of it to
    /// grab), so none is lost off an edge when the window shrinks.
    pub(crate) fn clamp(&mut self, window: Rect) {
        let fit = |r: Rect| {
            let min_x = window.x + KEEP - r.w;
            let max_x = (window.right() - KEEP).max(min_x);
            let max_y = (window.bottom() - HEADER_H).max(window.y);
            Rect {
                x: r.x.clamp(min_x, max_x),
                y: r.y.clamp(window.y, max_y),
                ..r
            }
        };
        for (_, place) in &mut self.order {
            *place = match *place {
                Place::Floating(r) => Place::Floating(fit(r)),
                Place::Rolled(r) => Place::Rolled(fit(r)),
                other => other,
            };
        }
    }

    /// The layout as text: one line per activity not docked, front first.
    #[allow(dead_code)] // saved from U5
    pub(crate) fn to_text(&self) -> String {
        let mut text = String::new();
        for (a, place) in &self.order {
            let (word, r) = match place {
                Place::Floating(r) => ("float", r),
                Place::Rolled(r) => ("rolled", r),
                Place::Parked(r) => ("parked", r),
                Place::Docked => continue,
            };
            text.push_str(&format!(
                "{word} {} {} {} {} {}\n",
                a.id(),
                r.x.round(),
                r.y.round(),
                r.w.round(),
                r.h.round()
            ));
        }
        text
    }

    /// Read [`Palettes::to_text`]'s form. Lines it can't read, unknown
    /// activities and repeats are skipped; `docked <id>` is accepted.
    #[allow(dead_code)] // loaded from U5
    pub(crate) fn from_text(text: &str) -> Palettes {
        let mut palettes = Palettes::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let Some(a) = words
                .get(1)
                .and_then(|id| ALL.iter().copied().find(|a| a.id() == *id))
            else {
                continue;
            };
            if palettes.order.iter().any(|(b, _)| *b == a) {
                continue;
            }
            let rect = || -> Option<Rect> {
                if words.len() != 6 {
                    return None;
                }
                let n: Vec<f32> = words[2..]
                    .iter()
                    .map(|w| w.parse::<f32>().ok().filter(|v| v.is_finite()))
                    .collect::<Option<_>>()?;
                Some(Rect::new(
                    n[0],
                    n[1],
                    n[2].max(MIN_SIZE.0),
                    n[3].max(MIN_SIZE.1),
                ))
            };
            let place = match words[0] {
                "float" => rect().map(Place::Floating),
                "rolled" => rect().map(Place::Rolled),
                "parked" => rect().map(Place::Parked),
                _ => None,
            };
            if let Some(place) = place {
                palettes.order.push((a, place));
            }
        }
        palettes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Activity::{Check, Layers, Route};

    const PANEL: Rect = Rect::new(36.0, 40.0, 300.0, 600.0);

    #[test]
    fn everything_starts_docked() {
        let palettes = Palettes::default();
        for &a in ALL {
            assert!(palettes.is_docked(a));
        }
        assert!(palettes.back_to_front().is_empty());
    }

    #[test]
    fn tear_off_floats_beside_the_panel() {
        let mut palettes = Palettes::default();
        palettes.tear_off(Route, PANEL);
        let (w, h) = DEFAULT_SIZE;
        assert_eq!(
            palettes.place(Route),
            Place::Floating(Rect::new(PANEL.right() + GAP, PANEL.y, w, h))
        );
        assert!(palettes.is_floating(Route));
        // A second one steps past the first.
        palettes.tear_off(Layers, PANEL);
        let Place::Floating(r) = palettes.place(Layers) else {
            panic!("not floating");
        };
        assert_eq!(
            (r.x, r.y),
            (PANEL.right() + GAP + STAGGER, PANEL.y + STAGGER)
        );
        // The newest is in front.
        assert_eq!(palettes.hit(r.x + 1.0, r.y + 1.0), Some(Layers));
    }

    #[test]
    fn dock_and_close_put_it_back() {
        let mut palettes = Palettes::default();
        palettes.tear_off(Route, PANEL);
        palettes.dock(Route);
        assert!(palettes.is_docked(Route));
        palettes.tear_off(Check, PANEL);
        palettes.close(Check);
        assert!(palettes.is_docked(Check));
        assert!(palettes.back_to_front().is_empty());
    }

    #[test]
    fn roll_toggles_and_keeps_the_rect() {
        let mut palettes = Palettes::default();
        palettes.float_at(Route, (500.0, 100.0));
        let Place::Floating(r) = palettes.place(Route) else {
            panic!("not floating");
        };
        palettes.roll(Route);
        assert_eq!(palettes.place(Route), Place::Rolled(r));
        // Only the title bar is there to hit.
        assert_eq!(palettes.hit(r.x + 5.0, r.y + 5.0), Some(Route));
        assert_eq!(palettes.hit(r.x + 5.0, r.y + HEADER_H + 5.0), None);
        palettes.roll(Route);
        assert_eq!(palettes.place(Route), Place::Floating(r));
        // Rolling a docked one does nothing.
        palettes.roll(Check);
        assert!(palettes.is_docked(Check));
    }

    #[test]
    fn raise_and_show_bring_to_front() {
        let mut palettes = Palettes::default();
        palettes.float_at(Route, (500.0, 100.0));
        palettes.float_at(Layers, (500.0, 100.0));
        assert_eq!(palettes.hit(510.0, 110.0), Some(Layers));
        palettes.raise(Route);
        assert_eq!(palettes.hit(510.0, 110.0), Some(Route));
        let drawn: Vec<Activity> = palettes.back_to_front().iter().map(|e| e.0).collect();
        assert_eq!(drawn, vec![Layers, Route]);
        palettes.roll(Layers);
        palettes.show(Layers);
        assert!(matches!(palettes.place(Layers), Place::Floating(_)));
        assert_eq!(palettes.hit(510.0, 110.0), Some(Layers));
    }

    #[test]
    fn move_and_resize() {
        let mut palettes = Palettes::default();
        palettes.float_at(Route, (500.0, 100.0));
        palettes.move_to(Route, (600.0, 200.0));
        palettes.resize(Route, (400.0, 500.0));
        assert_eq!(
            palettes.place(Route),
            Place::Floating(Rect::new(600.0, 200.0, 400.0, 500.0))
        );
        palettes.resize(Route, (10.0, 10.0));
        let Place::Floating(r) = palettes.place(Route) else {
            panic!("not floating");
        };
        assert_eq!((r.w, r.h), MIN_SIZE);
        // Moving a docked one does nothing.
        palettes.move_to(Check, (1.0, 1.0));
        assert!(palettes.is_docked(Check));
    }

    #[test]
    fn drop_on_the_panel_docks() {
        let mut palettes = Palettes::default();
        palettes.float_at(Route, (500.0, 100.0));
        assert!(!palettes.drop_at(Route, (700.0, 300.0), PANEL));
        assert!(palettes.is_floating(Route));
        assert!(palettes.drop_at(Route, (100.0, 300.0), PANEL));
        assert!(palettes.is_docked(Route));
    }

    #[test]
    fn clamp_keeps_title_bars_on_screen() {
        let mut palettes = Palettes::default();
        palettes.float_at(Route, (1500.0, 900.0));
        palettes.float_at(Layers, (-500.0, -50.0));
        palettes.float_at(Check, (200.0, 200.0));
        palettes.roll(Check);
        let window = Rect::new(0.0, 0.0, 1000.0, 700.0);
        palettes.clamp(window);
        let Place::Floating(r) = palettes.place(Route) else {
            panic!("not floating");
        };
        assert_eq!((r.x, r.y), (1000.0 - KEEP, 700.0 - HEADER_H));
        let Place::Floating(r) = palettes.place(Layers) else {
            panic!("not floating");
        };
        assert_eq!((r.x, r.y), (KEEP - r.w, 0.0));
        // One already on screen stays put.
        assert_eq!(
            palettes.place(Check),
            Place::Rolled(Rect::new(200.0, 200.0, DEFAULT_SIZE.0, DEFAULT_SIZE.1))
        );
    }

    #[test]
    fn text_round_trip() {
        let mut palettes = Palettes::default();
        palettes.float_at(Layers, (820.0, 140.0));
        palettes.resize(Layers, (220.0, 180.0));
        palettes.float_at(Check, (40.0, 400.0));
        palettes.resize(Check, (260.0, 300.0));
        palettes.roll(Check);
        palettes
            .order
            .push((Route, Place::Parked(Rect::new(1.0, 2.0, 300.0, 400.0))));
        let text = palettes.to_text();
        assert_eq!(
            text,
            "rolled check 40 400 260 300\nfloat layers 820 140 220 180\nparked route 1 2 300 400\n"
        );
        assert_eq!(Palettes::from_text(&text), palettes);
    }

    #[test]
    fn bad_lines_are_skipped() {
        let text = "float layers 820 140 220 180\n\
                    float nowhere 1 2 3 4\n\
                    float route 1 2 three 4\n\
                    float check 1 2 3\n\
                    hover cost 1 2 300 300\n\
                    docked tidy\n\
                    \n\
                    rolled layers 5 5 300 300\n";
        let palettes = Palettes::from_text(text);
        assert_eq!(
            palettes.place(Layers),
            Place::Floating(Rect::new(820.0, 140.0, 220.0, 180.0))
        );
        for a in [Route, Check, Activity::Cost, Activity::Tidy] {
            assert!(palettes.is_docked(a));
        }
        assert_eq!(Palettes::from_text("").to_text(), "");
    }
}
