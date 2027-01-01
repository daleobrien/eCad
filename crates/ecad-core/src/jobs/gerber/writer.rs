use super::*;
use crate::arc_path::{ArcPath, Piece};

/// Writes one Gerber layer; apertures are collected as they are used.
pub(crate) struct GerberWriter {
    apertures: HashMap<String, usize>,
    definitions: Vec<String>,
    body: Vec<String>,
    current: Option<usize>,
    /// How the pen moves now: `G01` straight, `G02` clockwise, `G03`
    /// anticlockwise.
    motion: &'static str,
    function: String,
    polarity: &'static str,
    /// Pads are being cleared from what's drawn, not drawn.
    clearing: bool,
}

impl GerberWriter {
    pub(crate) fn new(function: impl Into<String>, negative: bool) -> Self {
        Self {
            apertures: HashMap::new(),
            definitions: Vec::new(),
            body: Vec::new(),
            current: None,
            motion: "G01",
            function: function.into(),
            polarity: if negative { "Negative" } else { "Positive" },
            clearing: false,
        }
    }

    pub(crate) fn n(v: f64) -> String {
        format!("{:.6}", v.max(0.001))
    }

    pub(crate) fn select(&mut self, template: &str) {
        let d = if let Some(&existing) = self.apertures.get(template) {
            existing
        } else {
            let d = 10 + self.apertures.len();
            self.apertures.insert(template.to_string(), d);
            self.definitions.push(format!("%ADD{d}{template}*%"));
            d
        };
        if self.current != Some(d) {
            self.body.push(format!("D{d}*"));
            self.current = Some(d);
        }
    }

    /// `p` in the file's units, millionths of a millimetre.
    fn units(p: Pt) -> (i64, i64) {
        (
            (p.x * 1_000_000.0).round() as i64,
            (p.y * 1_000_000.0).round() as i64,
        )
    }

    pub(crate) fn xy(p: Pt) -> String {
        let (x, y) = Self::units(p);
        format!("X{x}Y{y}")
    }

    pub(crate) fn circle(&mut self, at: Pt, diameter: f64) {
        self.select(&format!("C,{}", Self::n(diameter)));
        self.body.push(format!("{}D03*", Self::xy(at)));
    }

    pub(crate) fn line(&mut self, points: &[Pt], width: f64) {
        if let Some(path) = ArcPath::lines(points) {
            self.stroke(&path, width);
        }
    }

    /// `path` drawn with a round pen `width` across.
    pub(crate) fn stroke(&mut self, path: &ArcPath, width: f64) {
        self.select(&format!("C,{}", Self::n(width)));
        self.follow(path);
    }

    pub(crate) fn region(&mut self, polygon: &[Pt]) {
        if polygon.len() < 3 {
            return;
        }
        let mut closed = polygon.to_vec();
        closed.push(polygon[0]);
        if let Some(path) = ArcPath::lines(&closed) {
            self.fill(&path);
        }
    }

    /// The inside of `path`, which ends where it starts.
    pub(crate) fn fill(&mut self, path: &ArcPath) {
        self.body.push("G36*".to_string());
        self.follow(path);
        self.body.push("G37*".to_string());
    }

    /// Moves to the path's start and draws along it.
    fn follow(&mut self, path: &ArcPath) {
        self.body.push(format!("{}D02*", Self::xy(path.start)));
        let mut at = Self::units(path.start);
        for piece in &path.pieces {
            match *piece {
                Piece::Line(end) => {
                    self.set_motion("G01");
                    self.body.push(format!("{}D01*", Self::xy(end)));
                    at = Self::units(end);
                }
                Piece::Arc {
                    end,
                    center,
                    anticlockwise,
                } => {
                    let to = Self::units(end);
                    // Too small to see: written as an arc, ending where it
                    // starts, it would be a whole circle.
                    if to == at {
                        continue;
                    }
                    self.set_motion(if anticlockwise { "G03" } else { "G02" });
                    let c = Self::units(center);
                    self.body.push(format!(
                        "{}I{}J{}D01*",
                        Self::xy(end),
                        c.0 - at.0,
                        c.1 - at.1
                    ));
                    at = to;
                }
            }
        }
    }

    fn set_motion(&mut self, motion: &'static str) {
        if self.motion != motion {
            self.body.push(format!("{motion}*"));
            self.motion = motion;
        }
    }

    pub(crate) fn clear(&mut self, on: bool) {
        self.body
            .push(if on { "%LPC*%" } else { "%LPD*%" }.to_string());
    }

    /// Whether nothing has been drawn.
    pub(crate) fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    /// Clears `pads`, each grown as given, from all that's drawn so far.
    pub(crate) fn clear_pads<'a>(&mut self, pads: impl Iterator<Item = (&'a PadSite, f64)>) {
        self.clear(true);
        self.clearing = true;
        for (site, grow) in pads {
            self.pad(site, grow);
        }
        self.clearing = false;
        self.clear(false);
    }

    /// A pad, grown by `grow` on every side (mask openings and fill gaps).
    pub(crate) fn pad(&mut self, site: &PadSite, grow: f64) {
        if !site.cuts.is_empty() || !site.polygon.is_empty() {
            self.notched_pad(site, grow);
            return;
        }
        let mut w = site.size.0 + 2.0 * grow;
        let mut h = site.size.1 + 2.0 * grow;
        let turns = site.rotation / (PI / 2.0);
        let square = (turns - turns.round()).abs() < 0.001;
        if site.shape == PadShape::Circle || (site.shape == PadShape::Oval && (w - h).abs() < 0.001)
        {
            self.circle(site.center, w.min(h));
        } else if site.shape == PadShape::RoundRect || (site.shape == PadShape::Oval && !square) {
            let radius = if site.shape == PadShape::Oval {
                w.min(h) / 2.0
            } else {
                site.corner_radius + grow
            };
            self.fill(&rounded_path(site.center, w, h, radius, site.rotation));
        } else if square {
            if (turns.round() as i64) % 2 != 0 {
                std::mem::swap(&mut w, &mut h);
            }
            let prefix = if site.shape == PadShape::Oval {
                "O"
            } else {
                "R"
            };
            self.select(&format!("{},{}X{}", prefix, Self::n(w), Self::n(h)));
            self.body.push(format!("{}D03*", Self::xy(site.center)));
        } else if let Some(corners) = &site.corners {
            let c = site.center;
            let poly: Vec<Pt> = corners
                .iter()
                .map(|q| {
                    Pt::new(
                        c.x + (q.x - c.x) * w / site.size.0,
                        c.y + (q.y - c.y) * h / site.size.1,
                    )
                })
                .collect();
            self.region(&poly);
        }
    }

    /// A polygon pad, or one with notches cut out of it, grown by `grow`
    /// (its notches shrinking by as much): drawn as regions, any holes left in the
    /// copper cleared.
    fn notched_pad(&mut self, site: &PadSite, grow: f64) {
        let (w, h) = (site.size.0 + 2.0 * grow, site.size.1 + 2.0 * grow);
        let outline = match (site.shape, &site.corners) {
            _ if !site.polygon.is_empty() => {
                self.polygon_pad(site, grow);
                return;
            }
            (PadShape::Circle, _) | (_, None) => rounded_rectangle(
                site.center,
                w.min(h),
                w.min(h),
                w.min(h) / 2.0,
                site.rotation,
            ),
            (PadShape::Oval, _) => {
                rounded_rectangle(site.center, w, h, w.min(h) / 2.0, site.rotation)
            }
            (PadShape::RoundRect, _) => {
                rounded_rectangle(site.center, w, h, site.corner_radius + grow, site.rotation)
            }
            (PadShape::Rect, Some(corners)) => {
                let c = site.center;
                corners
                    .iter()
                    .map(|q| {
                        Pt::new(
                            c.x + (q.x - c.x) * w / site.size.0,
                            c.y + (q.y - c.y) * h / site.size.1,
                        )
                    })
                    .collect()
            }
        };
        self.shapes(crate::footprint::cut_circles(
            &outline,
            &grown_cuts(site, grow),
        ));
    }

    /// A polygon pad, less any notches, grown by `grow`.
    fn polygon_pad(&mut self, site: &PadSite, grow: f64) {
        let cuts = grown_cuts(site, grow);
        for shape in crate::pad_polygon::grown(&site.polygon, grow) {
            // Its outline less the notches; a hole of its own is left as it
            // is (a pad's outline has none, but growing can close one off).
            if let [outline] = shape.as_slice() {
                self.shapes(crate::footprint::cut_circles(outline, &cuts));
            } else {
                self.shapes(vec![shape]);
            }
        }
    }

    /// Filled shapes (an outline then its holes each) as regions, the holes
    /// cleared. While clearing pads the holes go too: filling them again
    /// would draw where nothing was.
    fn shapes(&mut self, shapes: Vec<Vec<Vec<Pt>>>) {
        for shape in shapes {
            let mut contours = shape.iter();
            if let Some(outer) = contours.next() {
                self.region(outer);
            }
            let holes: Vec<&Vec<Pt>> = contours.collect();
            if !holes.is_empty() && !self.clearing {
                self.clear(true);
                for hole in holes {
                    self.region(hole);
                }
                self.clear(false);
            }
        }
    }

    pub(crate) fn text(&self) -> String {
        let mut lines = vec![
            "%TF.GenerationSoftware,eCad,,1*%".to_string(),
            format!("%TF.FileFunction,{}*%", self.function),
            format!("%TF.FilePolarity,{}*%", self.polarity),
            "%FSLAX46Y46*%".to_string(),
            "%MOMM*%".to_string(),
            "%LPD*%".to_string(),
        ];
        lines.extend(self.definitions.iter().cloned());
        lines.push("G01*".to_string());
        // Arcs may turn as far as they like, their centres given exactly.
        lines.push("G75*".to_string());
        lines.extend(self.body.iter().cloned());
        lines.push("M02*".to_string());
        lines.join("\n") + "\n"
    }
}

/// A pad's notches when it's grown by `grow`: smaller by as much.
fn grown_cuts(site: &PadSite, grow: f64) -> Vec<(Pt, f64)> {
    site.cuts
        .iter()
        .map(|(at, radius)| (*at, radius - grow))
        .filter(|(_, radius)| *radius > 0.0)
        .collect()
}

/// As [`rounded_path`], its corners cut into short lines, for cutting
/// notches out of.
pub(crate) fn rounded_rectangle(
    center: Pt,
    width: f64,
    height: f64,
    radius: f64,
    rotation: f64,
) -> Vec<Pt> {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let hx = width / 2.0 - r;
    let hy = height / 2.0 - r;
    let corners = [
        Pt::new(hx, hy),
        Pt::new(-hx, hy),
        Pt::new(-hx, -hy),
        Pt::new(hx, -hy),
    ];
    let mut points = Vec::new();
    for (i, corner) in corners.iter().enumerate() {
        for step in 0..=6 {
            let a = i as f64 * PI / 2.0 + step as f64 * PI / 12.0;
            points.push(Pt::new(corner.x + r * a.cos(), corner.y + r * a.sin()));
        }
    }
    points
        .into_iter()
        .map(|p| {
            Pt::new(
                center.x + p.x * rotation.cos() - p.y * rotation.sin(),
                center.y + p.x * rotation.sin() + p.y * rotation.cos(),
            )
        })
        .collect()
}
