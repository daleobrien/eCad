//! The STEP file itself (ISO 10303-21, in AP214's terms): each plate a solid
//! bounded by a top, a bottom and a face up every side, flat or round. Faces
//! share their edges and edges their corners, so a CAD gets a closed solid and
//! not loose sheets.

use std::collections::HashMap;

use super::Plate;
use crate::arc_path::{ArcPath, Piece};
use crate::geometry::Pt;
use crate::netlist::today_iso;

/// The file of `plates`, each `thickness` high from z = 0.
pub(super) fn file(name: &str, plates: &[Plate], thickness: f64) -> String {
    let mut out = Writer::default();
    let name = string(name);
    let app =
        out.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    out.add(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let context = out.add(&format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let product = out.add(&format!("PRODUCT({name},{name},'',(#{context}))"));
    out.add(&format!(
        "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
    ));
    let formation = out.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let design = out.add(&format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let definition = out.add(&format!(
        "PRODUCT_DEFINITION('design','',#{formation},#{design})"
    ));
    let shape = out.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));

    let length = out.add("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))");
    let angle = out.add("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))");
    let solid_angle = out.add("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())");
    let within = out.add(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#{length},'distance_accuracy_value','')"
    ));
    let space = out.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3) \
         GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{within})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid_angle})) \
         REPRESENTATION_CONTEXT('',''))"
    ));

    let mut items = vec![out.placement(Pt::ORIGIN, 0.0, UP, EAST)];
    for plate in plates {
        items.push(out.solid(plate, thickness));
    }
    let body = out.add(&format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION({name},{},#{space})",
        list(&items)
    ));
    out.add(&format!(
        "SHAPE_DEFINITION_REPRESENTATION(#{shape},#{body})"
    ));

    format!(
        "ISO-10303-21;\nHEADER;\n\
         FILE_DESCRIPTION(('A bare circuit board'),'2;1');\n\
         FILE_NAME({name},'{}T00:00:00',(''),(''),'eCad','eCad','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\n\
         ENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        today_iso(),
        out.data
    )
}

type Direction = [f64; 3];
const UP: Direction = [0.0, 0.0, 1.0];
const DOWN: Direction = [0.0, 0.0, -1.0];
const EAST: Direction = [1.0, 0.0, 0.0];

/// The edges up one closed side of the board.
struct Wall {
    /// Round the bottom and the top, a piece each, the way the ring goes.
    bottom: Vec<usize>,
    top: Vec<usize>,
}

#[derive(Default)]
struct Writer {
    data: String,
    last: usize,
    /// Directions written already, which many lines and faces share.
    directions: HashMap<String, usize>,
}

impl Writer {
    /// Write `entity`, and give its number.
    fn add(&mut self, entity: &str) -> usize {
        self.last += 1;
        self.data += &format!("#{}={entity};\n", self.last);
        self.last
    }

    fn point(&mut self, at: Pt, z: f64) -> usize {
        let (x, y, z) = (real(at.x), real(at.y), real(z));
        self.add(&format!("CARTESIAN_POINT('',({x},{y},{z}))"))
    }

    fn direction(&mut self, [x, y, z]: Direction) -> usize {
        let text = format!("DIRECTION('',({},{},{}))", real(x), real(y), real(z));
        if let Some(number) = self.directions.get(&text) {
            return *number;
        }
        let number = self.add(&text);
        self.directions.insert(text, number);
        number
    }

    fn placement(&mut self, at: Pt, z: f64, axis: Direction, x: Direction) -> usize {
        let at = self.point(at, z);
        let (axis, x) = (self.direction(axis), self.direction(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{at},#{axis},#{x})"))
    }

    fn vertex(&mut self, at: Pt, z: f64) -> usize {
        let point = self.point(at, z);
        self.add(&format!("VERTEX_POINT('',#{point})"))
    }

    fn line(&mut self, at: Pt, z: f64, way: Direction) -> usize {
        let at = self.point(at, z);
        let way = self.direction(way);
        let vector = self.add(&format!("VECTOR('',#{way},1.)"));
        self.add(&format!("LINE('',#{at},#{vector})"))
    }

    fn edge(&mut self, from: usize, to: usize, curve: usize) -> usize {
        self.add(&format!("EDGE_CURVE('',#{from},#{to},#{curve},.T.)"))
    }

    /// A loop of edges in order, each gone along forwards or backwards.
    fn ring(&mut self, edges: impl IntoIterator<Item = (usize, bool)>) -> usize {
        let edges: Vec<usize> = edges
            .into_iter()
            .map(|(edge, forwards)| {
                let way = flag(forwards);
                self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{way})"))
            })
            .collect();
        self.add(&format!("EDGE_LOOP('',{})", list(&edges)))
    }

    /// A face of `surface` inside the first of `rings` and outside the rest.
    /// `outwards` when the surface's own normal points out of the board.
    fn face(&mut self, rings: &[usize], surface: usize, outwards: bool) -> usize {
        let bounds: Vec<usize> = rings
            .iter()
            .enumerate()
            .map(|(i, ring)| {
                let kind = if i == 0 {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                };
                self.add(&format!("{kind}('',#{ring},.T.)"))
            })
            .collect();
        self.add(&format!(
            "ADVANCED_FACE('',{},#{surface},{})",
            list(&bounds),
            flag(outwards)
        ))
    }

    fn solid(&mut self, plate: &Plate, thickness: f64) -> usize {
        let mut faces = Vec::new();
        let walls: Vec<Wall> = std::iter::once(&plate.outline)
            .chain(&plate.holes)
            .map(|path| self.wall(path, thickness, &mut faces))
            .collect();
        // Each loop goes anticlockwise seen from outside, holes the other
        // way: for the top as the rings do, for the bottom backwards.
        let top: Vec<usize> = walls
            .iter()
            .map(|wall| self.ring(wall.top.iter().map(|e| (*e, true))))
            .collect();
        let bottom: Vec<usize> = walls
            .iter()
            .map(|wall| self.ring(wall.bottom.iter().rev().map(|e| (*e, false))))
            .collect();
        for (rings, z, out) in [(top, thickness, UP), (bottom, 0.0, DOWN)] {
            let at = self.placement(plate.outline.start, z, out, EAST);
            let plane = self.add(&format!("PLANE('',#{at})"));
            faces.push(self.face(&rings, plane, true));
        }
        let shell = self.add(&format!("CLOSED_SHELL('',{})", list(&faces)));
        self.add(&format!("MANIFOLD_SOLID_BREP('',#{shell})"))
    }

    /// The faces up the sides of `path`, which has the board to its left,
    /// added to `faces`.
    fn wall(&mut self, path: &ArcPath, height: f64, faces: &mut Vec<usize>) -> Wall {
        let count = path.pieces.len();
        let starts: Vec<Pt> = std::iter::once(path.start)
            .chain(path.pieces.iter().map(Piece::end))
            .take(count)
            .collect();
        let corners: Vec<[usize; 2]> = starts
            .iter()
            .map(|at| [self.vertex(*at, 0.0), self.vertex(*at, height)])
            .collect();
        let uprights: Vec<usize> = starts
            .iter()
            .zip(&corners)
            .map(|(at, [low, high])| {
                let line = self.line(*at, 0.0, UP);
                self.edge(*low, *high, line)
            })
            .collect();
        let mut wall = Wall {
            bottom: Vec::new(),
            top: Vec::new(),
        };
        for (i, piece) in path.pieces.iter().enumerate() {
            let next = (i + 1) % count;
            let (from, to) = (starts[i], starts[next]);
            let way = (to - from).unit().unwrap_or(Pt::new(1.0, 0.0));
            let along = [way.x, way.y, 0.0];
            let edges = [0.0, height].map(|z| match *piece {
                Piece::Line(_) => self.line(from, z, along),
                Piece::Arc {
                    center,
                    anticlockwise,
                    ..
                } => {
                    let axis = if anticlockwise { UP } else { DOWN };
                    let at = self.placement(center, z, axis, EAST);
                    let radius = real(center.distance(from));
                    self.add(&format!("CIRCLE('',#{at},{radius})"))
                }
            });
            let low = self.edge(corners[i][0], corners[next][0], edges[0]);
            let high = self.edge(corners[i][1], corners[next][1], edges[1]);
            let (surface, outwards) = match *piece {
                Piece::Line(_) => {
                    // Out of the board is to the right of the way along it.
                    let at = self.placement(from, 0.0, [way.y, -way.x, 0.0], along);
                    (self.add(&format!("PLANE('',#{at})")), true)
                }
                Piece::Arc {
                    center,
                    anticlockwise,
                    ..
                } => {
                    let at = self.placement(center, 0.0, UP, EAST);
                    let radius = real(center.distance(from));
                    let round = self.add(&format!("CYLINDRICAL_SURFACE('',#{at},{radius})"));
                    (round, anticlockwise)
                }
            };
            let ring = self.ring([
                (low, true),
                (uprights[next], true),
                (high, false),
                (uprights[i], false),
            ]);
            faces.push(self.face(&[ring], surface, outwards));
            wall.bottom.push(low);
            wall.top.push(high);
        }
        wall
    }
}

fn flag(yes: bool) -> &'static str {
    if yes {
        ".T."
    } else {
        ".F."
    }
}

fn list(numbers: &[usize]) -> String {
    let all: Vec<String> = numbers.iter().map(|n| format!("#{n}")).collect();
    format!("({})", all.join(","))
}

/// A real number as STEP has it, always with a point.
fn real(value: f64) -> String {
    let text = format!("{value:.9}");
    let text = text.trim_end_matches('0');
    if text == "-0." {
        "0.".to_string()
    } else {
        text.to_string()
    }
}

/// Text as a STEP string, what isn't plain ASCII by its UTF-16 codes.
fn string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out += "''",
            '\\' => out += "\\\\",
            ' '..='~' => out.push(c),
            _ => {
                out += "\\X2\\";
                for code in c.encode_utf16(&mut [0; 2]) {
                    out += &format!("{code:04X}");
                }
                out += "\\X0\\";
            }
        }
    }
    out + "'"
}
