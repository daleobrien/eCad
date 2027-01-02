//! Any board as a KiCad one ([`export_board`], `.kicad_pcb`, KiCad 9 or
//! later): its edge, placed footprints with their nets, tracks, vias, pours
//! as filled, keep-outs and text. It's `placed`, `copper` and `outline` the
//! other way round, so a board written here comes back the same. What KiCad
//! has no place for is noted.

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::fmt::{Display, Write};

use anyhow::{bail, Result};

use super::export::{board_of, layer_name, number, quoted};
use crate::arc_path::{ArcPath, Piece};
use crate::board::{
    outline_of, Board, BoardPlacement, CopperLayer, Footprint, FootprintLayer, Pad, PadShape,
};
use crate::board_copper::BoardCopper;
use crate::geometry::{polygon_contains, Geometry, Pt};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::outlines::fine_circle;
use crate::pad_polygon;
use crate::poured::Fill;
use crate::reference_spot::{drawing_spots, ReferenceSpot};
use crate::rules::NetLimits;
use crate::silk::{silk_fill, silk_paths, silk_pen};

/// How far the board is from the page's top left corner, millimetres.
const PAGE_MARGIN: f64 = 50.0;

/// How far eCad opens the solder mask round a pad that doesn't say.
const MASK_MARGIN: f64 = 0.05;

/// A drawing's board as a KiCad one.
pub struct BoardExport {
    /// The `.kicad_pcb`'s text.
    pub text: String,
    /// The `.kicad_pro`'s, with the board's rules. KiCad finds it by its
    /// name, the board's but for the ending.
    pub project: String,
    /// What to know about the files.
    pub notes: Vec<String>,
}

/// The board in `drawing` as a `.kicad_pcb`, and its rules as a `.kicad_pro`.
pub fn export_board(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
) -> Result<BoardExport> {
    let board = board_of(drawing)?;
    if !board.area().is_area() {
        bail!("the board has no outline");
    }
    let netlist = Netlist::new(drawing);
    let fills = crate::pour::fill_board(drawing, footprints);
    let bounds = board.outline_bounds();
    let writer = Writer {
        drawing,
        board,
        footprints,
        copper: BoardCopper::with_netlist(drawing, footprints, Some(&fills), &netlist),
        corner: Pt::new(bounds.x - PAGE_MARGIN, bounds.max_y() + PAGE_MARGIN),
        netlist: &netlist,
    };
    let mut out = String::new();
    writer.head(&mut out)?;
    writer.parts(&mut out)?;
    writer.edge(&mut out)?;
    writer.texts(&mut out)?;
    writer.tracks(&mut out)?;
    writer.vias(&mut out)?;
    writer.pours(&fills, &mut out)?;
    writer.keepouts(&mut out)?;
    out.push_str(")\n");
    Ok(BoardExport {
        text: out,
        project: super::project::project(drawing, board, &netlist),
        notes: writer.notes(),
    })
}

struct Writer<'a> {
    drawing: &'a Drawing,
    board: &'a Board,
    footprints: &'a HashMap<String, Footprint>,
    copper: BoardCopper,
    netlist: &'a Netlist,
    /// The page's top left corner, on the board.
    corner: Pt,
}

/// How a footprint's drawing goes in the file.
struct Face {
    bottom: bool,
}

impl Face {
    /// A footprint point in the footprint's own frame in the file. KiCad's y
    /// runs down, and it keeps a bottom footprint as seen from above, turned
    /// half round: flipping it there brings y back up.
    fn local(&self, p: Pt) -> Pt {
        if self.bottom {
            p
        } else {
            Pt::new(p.x, -p.y)
        }
    }

    /// Where a layer of the footprint's front (or `back`) lands.
    fn lands_on_bottom(&self, back: bool) -> bool {
        self.bottom != back
    }
}

/// A word or more to write on the board.
struct Words<'a> {
    text: &'a str,
    /// In the file's coordinates, or the footprint's own in it.
    at: Pt,
    degrees: f64,
    size: f64,
    layer: &'static str,
    mirrored: bool,
    hidden: bool,
}

impl Words<'_> {
    /// Its text, and all that follows, after `head` (`gr_text`, `property "Value"`).
    fn write(&self, out: &mut String, indent: &str, head: &str) -> Result<()> {
        writeln!(
            out,
            "{indent}({head} {} (at {} {}) (layer \"{}\"){} (effects (font (size {size} {size}) \
             (thickness {})){}))",
            quoted(self.text),
            pair(self.at),
            number(self.degrees),
            self.layer,
            if self.hidden { " (hide yes)" } else { "" },
            number(silk_pen(self.size)),
            if self.mirrored {
                " (justify mirror)"
            } else {
                ""
            },
            size = number(self.size),
        )?;
        Ok(())
    }
}

impl Writer<'_> {
    /// A board point in the file.
    fn at(&self, p: Pt) -> Pt {
        Pt::new(p.x - self.corner.x, self.corner.y - p.y)
    }

    /// A net as an item gives it; the first is KiCad's 1, as 0 is none.
    fn net(&self, net: Option<usize>) -> usize {
        net.map_or(0, |n| n + 1)
    }

    fn head(&self, out: &mut String) -> Result<()> {
        let board = self.board;
        writeln!(
            out,
            "(kicad_pcb\n\t(version 20241229)\n\t(generator \"ecad\")\n\t(general (thickness {}))",
            number(board.thickness)
        )?;
        // A4, or what the board needs.
        let bounds = board.outline_bounds();
        let (w, h) = (bounds.w + 2.0 * PAGE_MARGIN, bounds.h + 2.0 * PAGE_MARGIN);
        if w <= 297.0 && h <= 210.0 {
            writeln!(out, "\t(paper \"A4\")")?;
        } else {
            writeln!(out, "\t(paper \"User\" {} {})", number(w), number(h))?;
        }
        if let Some(block) = &self.drawing.title_block {
            writeln!(out, "\t(title_block")?;
            for (key, words) in [
                ("title", &block.title),
                ("date", &block.date),
                ("rev", &block.revision),
                ("company", &block.company),
                ("comment 1", &block.author),
            ] {
                if !words.is_empty() {
                    writeln!(out, "\t\t({key} {})", quoted(words))?;
                }
            }
            writeln!(out, "\t)")?;
        }
        // KiCad has no board of one layer: its bottom is left empty.
        writeln!(out, "\t(layers")?;
        for layer in CopperLayer::stack(board.layer_count.max(2)) {
            let id = match layer {
                CopperLayer::Top => 0,
                CopperLayer::Bottom => 2,
                CopperLayer::Inner(n) => 2 * u32::from(n) + 2,
            };
            writeln!(out, "\t\t({id} \"{}\" signal)", layer_name(layer))?;
        }
        for (id, name) in [
            (9, "F.Adhes"),
            (11, "B.Adhes"),
            (13, "F.Paste"),
            (15, "B.Paste"),
            (5, "F.SilkS"),
            (7, "B.SilkS"),
            (1, "F.Mask"),
            (3, "B.Mask"),
            (17, "Dwgs.User"),
            (19, "Cmts.User"),
            (21, "Eco1.User"),
            (23, "Eco2.User"),
            (25, "Edge.Cuts"),
            (27, "Margin"),
            (31, "F.CrtYd"),
            (29, "B.CrtYd"),
            (35, "F.Fab"),
            (33, "B.Fab"),
        ] {
            writeln!(out, "\t\t({id} \"{name}\" user)")?;
        }
        writeln!(
            out,
            "\t)\n\t(setup (pad_to_mask_clearance {}))\n\t(net 0 \"\")",
            number(MASK_MARGIN)
        )?;
        for (n, net) in self.netlist.nets.iter().enumerate() {
            writeln!(out, "\t(net {} {})", n + 1, quoted(&net.name))?;
        }
        Ok(())
    }

    /// Every placement whose footprint is in the library.
    fn parts(&self, out: &mut String) -> Result<()> {
        let mut nets = HashMap::new();
        for site in &self.copper.pads {
            nets.insert((site.placement, site.index), site.net);
        }
        let spots = drawing_spots(self.drawing, self.board, self.footprints);
        for placement in &self.board.placements {
            let Some(footprint) = self.footprints.get(&placement.footprint) else {
                continue;
            };
            let face = Face {
                bottom: placement.is_bottom(),
            };
            let turn = placement.rotation - if face.bottom { PI } else { 0.0 };
            writeln!(
                out,
                "\t(footprint {} (layer \"{}\") (uuid \"{}\") (at {} {})",
                quoted(&library_name(&placement.footprint)),
                if face.bottom { "B.Cu" } else { "F.Cu" },
                placement.id,
                pair(self.at(placement.offset)),
                degrees(turn),
            )?;
            if placement.locked {
                writeln!(out, "\t\t(locked yes)")?;
            }
            if !footprint.description.is_empty() {
                writeln!(out, "\t\t(descr {})", quoted(&footprint.description))?;
            }
            self.labels(placement, footprint, &face, spots.get(&placement.id), out)?;
            self.attributes(placement, footprint, out)?;
            for graphic in &footprint.graphics {
                let layer = drawing_layer(graphic.layer, face.lands_on_bottom(graphic.back));
                let place = |p: Pt| face.local(p);
                if let Some(edge) = silk_fill(&graphic.item) {
                    let edge: Vec<Pt> = edge.flat().into_iter().map(place).collect();
                    writeln!(
                        out,
                        "\t\t(fp_poly (pts{}) (stroke (width 0) (type solid)) (fill yes) (layer \"{layer}\"))",
                        corners(&edge)
                    )?;
                }
                for path in silk_paths(&graphic.item) {
                    let path = path.placed(place);
                    draw(out, "\t\t", "fp", &path, graphic.item.line_width, layer)?;
                }
            }
            for (index, pad) in footprint.pads.iter().enumerate() {
                let net = nets.get(&(placement.id, index)).copied().flatten();
                self.pad(pad, &face, turn, net, out)?;
            }
            writeln!(out, "\t)")?;
        }
        Ok(())
    }

    /// The reference, value and other text, and the part's fields.
    fn labels(
        &self,
        placement: &BoardPlacement,
        footprint: &Footprint,
        face: &Face,
        spot: Option<&ReferenceSpot>,
        out: &mut String,
    ) -> Result<()> {
        let part = self.drawing.placement_part(placement);
        let info = part.and_then(|part| part.info.as_ref());
        let reference = info.map(|i| i.reference()).unwrap_or_default();
        let value = part
            .filter(|_| info.is_some())
            .map(|part| crate::variants::value(self.drawing, part))
            .unwrap_or_default();
        let (mut has_reference, mut has_value) = (false, false);
        for text in &footprint.texts {
            let bottom = face.lands_on_bottom(text.back);
            // KiCad has one reference and one value, each a field: any more
            // are text that stands for them.
            let (head, shown, hidden) = if text.is_reference() {
                let first = !std::mem::replace(&mut has_reference, true);
                let hidden = placement.hide_reference;
                if first {
                    ("property \"Reference\"", reference.as_str(), hidden)
                } else {
                    ("fp_text user", "${REFERENCE}", hidden)
                }
            } else if text.is_value() {
                let first = !std::mem::replace(&mut has_value, true);
                let hidden = placement.hide_value;
                if first {
                    ("property \"Value\"", value.as_str(), hidden)
                } else {
                    ("fp_text user", "${VALUE}", hidden)
                }
            } else {
                ("fp_text user", text.text.trim(), false)
            };
            if shown.is_empty() && head.starts_with("fp_text") {
                continue;
            }
            Words {
                text: shown,
                at: face.local(text.at),
                // Upright, as eCad shows and prints it.
                degrees: 0.0,
                size: text.size,
                layer: drawing_layer(text.layer, bottom),
                mirrored: bottom,
                hidden: hidden || text.hidden,
            }
            .write(out, "\t\t", head)?;
        }
        let unplaced = |text, at, size, layer, hidden| Words {
            text,
            at,
            degrees: 0.0,
            size,
            layer: drawing_layer(layer, face.bottom),
            mirrored: face.bottom,
            hidden,
        };
        if !has_reference {
            // Where eCad prints it when the footprint doesn't say.
            let (at, size) = spot.map_or((Pt::ORIGIN, 1.0), |spot| {
                (face.local(placement.local(spot.at)), spot.size)
            });
            unplaced(&reference, at, size, FootprintLayer::Silk, spot.is_none()).write(
                out,
                "\t\t",
                "property \"Reference\"",
            )?;
        }
        let field = |text| unplaced(text, Pt::ORIGIN, 1.0, FootprintLayer::Fab, true);
        if !has_value {
            field(&value).write(out, "\t\t", "property \"Value\"")?;
        }
        let Some(info) = info else {
            return Ok(());
        };
        let mut written = vec!["reference".to_string(), "value".into(), "footprint".into()];
        let own = [
            ("Datasheet", &info.datasheet),
            ("Description", &info.description),
            ("Manufacturer", &info.manufacturer),
            ("Part Number", &info.name),
        ];
        let fields = info.fields.iter().map(|f| (f.name.as_str(), &f.value));
        for (name, words) in own.into_iter().chain(fields) {
            let key = name.trim().to_lowercase();
            if key.is_empty() || words.is_empty() || written.contains(&key) {
                continue;
            }
            written.push(key);
            let head = format!("property {}", quoted(name.trim()));
            field(words).write(out, "\t\t", &head)?;
        }
        Ok(())
    }

    fn attributes(
        &self,
        placement: &BoardPlacement,
        footprint: &Footprint,
        out: &mut String,
    ) -> Result<()> {
        let has = &footprint.attributes;
        let surface = footprint.pads.iter().any(|p| p.drill.is_none());
        let fitted = self
            .drawing
            .placement_part(placement)
            .is_none_or(|part| crate::variants::fitted(self.drawing, part));
        let words: Vec<&str> = [
            (has.through_hole, "through_hole"),
            (!has.through_hole && !has.board_only && surface, "smd"),
            (has.board_only, "board_only"),
            (has.exclude_from_positions, "exclude_from_pos_files"),
            (has.exclude_from_bom, "exclude_from_bom"),
            (has.not_fitted || !fitted, "dnp"),
        ]
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect();
        if !words.is_empty() {
            writeln!(out, "\t\t(attr {})", words.join(" "))?;
        }
        Ok(())
    }

    /// A pad of a footprint turned by `turn` in the file.
    fn pad(
        &self,
        pad: &Pad,
        face: &Face,
        turn: f64,
        net: Option<usize>,
        out: &mut String,
    ) -> Result<()> {
        let angle = degrees(if face.bottom {
            turn - pad.rotation
        } else {
            turn + pad.rotation
        });
        // KiCad's pad is where its hole is.
        let hole = pad.drill_offset.unwrap_or(Pt::ORIGIN);
        let at = pair(face.local(pad.hole_center()));
        let drill = match (pad.drill, pad.slot) {
            (Some(_), Some(slot)) => Some(format!("oval {} {}", number(slot.0), number(slot.1))),
            (Some(drill), None) => Some(number(drill)),
            (None, _) => None,
        };
        if pad.unplated {
            let Some(drill) = drill else {
                return Ok(());
            };
            let size = pad.slot.map_or_else(
                || format!("{drill} {drill}"),
                |slot| format!("{} {}", number(slot.0), number(slot.1)),
            );
            let shape = if pad.slot.is_some() { "oval" } else { "circle" };
            writeln!(
                out,
                "\t\t(pad \"\" np_thru_hole {shape} (at {at} {angle}) (size {size}) (drill {drill}) (layers \"*.Cu\"{}){})",
                if pad.no_mask { "" } else { " \"*.Mask\"" },
                margins(pad),
            )?;
            return Ok(());
        }

        let side = if face.lands_on_bottom(pad.back) {
            "B"
        } else {
            "F"
        };
        let side = if drill.is_some() { "*" } else { side };
        let mut layers = format!("\"{side}.Cu\"");
        if !pad.no_mask {
            write!(layers, " \"{side}.Mask\"")?;
        }
        if drill.is_none() && !pad.no_paste {
            write!(layers, " \"{side}.Paste\"")?;
        }
        let name = if pad.number > 0 {
            pad.number.to_string()
        } else {
            String::new()
        };
        let kind = if drill.is_some() { "thru_hole" } else { "smd" };
        let mut rest = format!(" (layers {layers})");
        if net.is_some() {
            let name = net.map_or("", |n| self.netlist.nets[n].name.as_str());
            write!(rest, " (net {} {})", self.net(net), quoted(name))?;
        }
        rest.push_str(&margins(pad));

        if pad.polygon.is_empty() && pad.cuts.is_empty() {
            let shape = match pad.shape {
                PadShape::Rect => "rect",
                PadShape::RoundRect => "roundrect",
                PadShape::Circle => "circle",
                PadShape::Oval => "oval",
            };
            let mut size = (pad.size.0, pad.size.1);
            if pad.shape == PadShape::Circle {
                size = (size.0.min(size.1), size.0.min(size.1));
            }
            let offset = Pt::ORIGIN - hole;
            let drill = match drill {
                Some(drill) if offset != Pt::ORIGIN => {
                    format!(" (drill {drill} (offset {}))", pair(face.local(offset)))
                }
                Some(drill) => format!(" (drill {drill})"),
                None => String::new(),
            };
            if pad.shape == PadShape::RoundRect {
                let ratio = pad.roundrect_ratio.unwrap_or(0.25);
                write!(rest, " (roundrect_rratio {})", number(ratio))?;
            }
            writeln!(
                out,
                "\t\t(pad \"{name}\" {kind} {shape} (at {at} {angle}) (size {} {}){drill}{rest})",
                number(size.0),
                number(size.1),
            )?;
            return Ok(());
        }

        // Any other shape is a custom pad: a dot of copper, and the outline
        // round it. Notches can leave it in pieces, a pad each.
        for piece in own_shape(pad) {
            let from = if drill.is_some() {
                hole
            } else if polygon_contains(&piece, Pt::ORIGIN) {
                Pt::ORIGIN
            } else {
                pad_polygon::middle(&piece)
            };
            let dot = if polygon_contains(&piece, from) {
                2.0 * pad_polygon::edge_distance(&piece, from)
            } else {
                0.0
            };
            let dot = number((dot * 0.99).max(0.001));
            let at = face.local(pad.center + from.rotated(pad.rotation, Pt::ORIGIN));
            let outline: Vec<Pt> = piece.iter().map(|p| face.local(*p - from)).collect();
            let drill = drill
                .as_ref()
                .map(|drill| format!(" (drill {drill})"))
                .unwrap_or_default();
            writeln!(
                out,
                "\t\t(pad \"{name}\" {kind} custom (at {} {angle}) (size {dot} {dot}){drill}{rest} \
                 (options (clearance outline) (anchor circle)) \
                 (primitives (gr_poly (pts{}) (width 0) (fill yes))))",
                pair(at),
                corners(&outline),
            )?;
        }
        Ok(())
    }

    /// The outline, and the holes cut in the board.
    fn edge(&self, out: &mut String) -> Result<()> {
        for path in self.board.edge_paths() {
            let path = path.placed(|p| self.at(p));
            draw(out, "\t", "gr", &path, 0.05, "Edge.Cuts")?;
        }
        Ok(())
    }

    /// The user's own text. KiCad has none along an arc, so that's lines.
    fn texts(&self, out: &mut String) -> Result<()> {
        for text in &self.board.texts {
            let layer = drawing_layer(text.layer, text.back);
            if text.is_straight() {
                Words {
                    text: &text.text,
                    at: self.at(text.at),
                    degrees: text.rotation.to_degrees(),
                    size: text.size,
                    layer,
                    mirrored: text.back,
                    hidden: false,
                }
                .write(out, "\t", "gr_text")?;
                continue;
            }
            for run in text.strokes() {
                let run = run.placed(|p| self.at(p));
                draw(out, "\t", "gr", &run, text.pen(), layer)?;
            }
        }
        Ok(())
    }

    /// The tracks, their corners rounded where the board has them so.
    fn tracks(&self, out: &mut String) -> Result<()> {
        let limits = NetLimits::new(self.drawing, self.netlist, self.board);
        let rounded = crate::corners::for_board(self.board, &self.copper, &limits)
            .map(|finished| finished.paths)
            .unwrap_or_default();
        let nets = self.copper.net_of_group();
        for (t, track) in self.copper.tracks.iter().enumerate() {
            let group = self.copper.group[self.copper.track_base() + t];
            let rest = format!(
                "(width {}) (layer \"{}\") (net {}))",
                number(track.width),
                layer_name(track.layer),
                self.net(nets.get(&group).copied()),
            );
            let Some(path) = rounded
                .get(&t)
                .cloned()
                .or_else(|| ArcPath::lines(&track.points))
            else {
                continue;
            };
            for (from, piece) in pieces(&path.placed(|p| self.at(p))) {
                let to = pair(piece.end());
                match middle_of(from, piece) {
                    Some(mid) => writeln!(
                        out,
                        "\t(arc (start {}) (mid {}) (end {to}) {rest}",
                        pair(from),
                        pair(mid),
                    )?,
                    None => writeln!(out, "\t(segment (start {}) (end {to}) {rest}", pair(from))?,
                }
            }
        }
        Ok(())
    }

    fn vias(&self, out: &mut String) -> Result<()> {
        let nets = self.copper.net_of_group();
        let base = self.copper.track_base() + self.copper.tracks.len();
        for (v, via) in self.copper.vias.iter().enumerate() {
            let net = nets.get(&self.copper.group[base + v]).copied();
            let (top, bottom) = via.ends(self.board.layer_count.max(2));
            writeln!(
                out,
                "\t(via{} (at {}) (size {}) (drill {}) (layers \"{}\" \"{}\") (net {}))",
                if via.span.is_some() { " blind" } else { "" },
                pair(self.at(via.at)),
                number(via.diameter),
                number(via.drill),
                layer_name(top),
                layer_name(bottom),
                self.net(net.or(self.copper.via_nets[v])),
            )?;
        }
        Ok(())
    }

    /// The pours, filled as eCad fills them.
    fn pours(&self, fills: &[Fill], out: &mut String) -> Result<()> {
        // KiCad wants a priority each where pours meet. Of two alike, eCad
        // fills the earlier first.
        let mut order: Vec<usize> = (0..fills.len()).collect();
        order.sort_by_key(|z| (fills[*z].priority, std::cmp::Reverse(*z)));
        let narrowest = self.board.limits().track;
        for (z, (zone, fill)) in self.board.zones.iter().zip(fills).enumerate() {
            let rank = order.iter().position(|o| *o == z).unwrap_or(0);
            let net = self.copper.zone_nets.get(z).copied().flatten();
            let name = net.map_or("", |n| self.netlist.nets[n].name.as_str());
            let gap = number(zone.gap.unwrap_or(0.0).max(self.board.clearance));
            let neck = zone.neck.unwrap_or(0.0).max(narrowest).max(0.025);
            let outline = outline_of(zone, self.board);
            writeln!(
                out,
                "\t(zone (net {}) (net_name {}) (layer \"{layer}\") (uuid \"{}\") (hatch edge 0.5)\n\
                 \t\t(priority {rank}) (connect_pads (clearance {gap})) (min_thickness {}) \
                 (filled_areas_thickness no)\n\
                 \t\t(fill yes (thermal_gap {gap}) (thermal_bridge_width {}){})\n\
                 \t\t(polygon (pts{}))",
                self.net(net),
                quoted(name),
                zone.id,
                number(neck),
                number(zone.spoke.unwrap_or(crate::pour::SPOKE).max(neck)),
                if zone.keep_islands {
                    " (island_removal_mode 1)"
                } else {
                    ""
                },
                corners(&self.all_at(outline)),
                layer = layer_name(zone.layer),
            )?;
            for shape in &fill.shapes {
                let Some(piece) = in_one_line(shape) else {
                    continue;
                };
                writeln!(
                    out,
                    "\t\t(filled_polygon (layer \"{}\") (pts{}))",
                    layer_name(zone.layer),
                    corners(&self.all_at(&piece))
                )?;
            }
            writeln!(out, "\t)")?;
        }
        Ok(())
    }

    fn keepouts(&self, out: &mut String) -> Result<()> {
        for keepout in self.board.keepouts.iter().filter(|k| k.is_area()) {
            let layers: Vec<String> = match keepout.layer {
                Some(layer) => vec![layer],
                None => CopperLayer::stack(self.board.layer_count.max(2)),
            }
            .into_iter()
            .map(|layer| quoted(&layer_name(layer)))
            .collect();
            let rule = |bars: bool| if bars { "not_allowed" } else { "allowed" };
            writeln!(
                out,
                "\t(zone (net 0) (net_name \"\") (layers {}) (uuid \"{}\") (name {}) (hatch edge 0.5)\n\
                 \t\t(connect_pads (clearance 0)) (min_thickness 0.25) (filled_areas_thickness no)\n\
                 \t\t(keepout (tracks {}) (vias {}) (pads allowed) (copperpour {}) (footprints {}))\n\
                 \t\t(fill (thermal_gap 0.5) (thermal_bridge_width 0.5))\n\
                 \t\t(polygon (pts{})))",
                layers.join(" "),
                keepout.id,
                quoted(&keepout.name),
                rule(keepout.tracks),
                rule(keepout.vias),
                rule(keepout.pours),
                rule(keepout.parts),
                corners(&self.all_at(&keepout.outline)),
            )?;
        }
        Ok(())
    }

    fn all_at(&self, points: &[Pt]) -> Vec<Pt> {
        points.iter().map(|p| self.at(*p)).collect()
    }

    /// Whether a part has pads of one number on a net, which eCad takes as
    /// joined already.
    fn joined_inside(&self) -> bool {
        let mut seen = HashSet::new();
        let mut on_nets = self.copper.pads.iter().filter(|pad| pad.net.is_some());
        on_nets.any(|pad| !seen.insert((pad.placement, pad.number)))
    }

    fn notes(&self) -> Vec<String> {
        let board = self.board;
        let mut notes = Vec::new();
        let missing = board
            .placements
            .iter()
            .filter(|p| !self.footprints.contains_key(&p.footprint))
            .count();
        if missing > 0 {
            notes.push(if missing == 1 {
                "1 part is left out, as its footprint isn't in the library.".to_string()
            } else {
                format!("{missing} parts are left out, as their footprints aren't in the library.")
            });
        }
        if self.joined_inside() {
            notes.push(
                "eCad takes a part's pads of one number as joined inside it. KiCad doesn't, so \
                 it may show connections between them still to route."
                    .to_string(),
            );
        }
        if board.layer_count == 1 {
            notes.push("KiCad has no one-layer boards: it has an empty bottom layer.".to_string());
        }
        if board.teardrops {
            notes.push("Teardrops are left out: KiCad can add its own.".to_string());
        }
        if board.expand_tracks > 0.0 {
            notes.push("Tracks are their own width, not expanded.".to_string());
        }
        if !board.drafts.is_empty() {
            notes.push("Loose pads and drawing for a new footprint are left out.".to_string());
        }
        notes
    }
}

/// A point as the file has it.
fn pair(p: Pt) -> String {
    format!("{} {}", number(p.x), number(p.y))
}

/// Radians as degrees from 0 up to 360.
fn degrees(angle: f64) -> String {
    number(super::turn(angle).to_degrees())
}

/// A `pts` list's corners.
fn corners(points: &[Pt]) -> String {
    points
        .iter()
        .map(|p| format!(" (xy {})", pair(*p)))
        .collect()
}

/// A footprint's name as KiCad takes one: with a library's name in front or
/// any of these in it, it's refused, and the whole board with it.
fn library_name(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or(name);
    name.replace(|c: char| c.is_control() || "%$<>\"\\/:".contains(c), "_")
}

/// KiCad's name for a drawing layer on the board's top or bottom.
fn drawing_layer(layer: FootprintLayer, bottom: bool) -> &'static str {
    match (layer, bottom) {
        (FootprintLayer::Silk, false) => "F.SilkS",
        (FootprintLayer::Silk, true) => "B.SilkS",
        (FootprintLayer::Fab, false) => "F.Fab",
        (FootprintLayer::Fab, true) => "B.Fab",
        (FootprintLayer::Courtyard, false) => "F.CrtYd",
        (FootprintLayer::Courtyard, true) => "B.CrtYd",
        (FootprintLayer::User, _) => "Cmts.User",
    }
}

/// What a pad says of its own mask, paste and clearance.
fn margins(pad: &Pad) -> String {
    let mut out = String::new();
    let mut add = |name: &str, value: Option<f64>| {
        if let Some(value) = value {
            out.push_str(&format!(" ({name} {})", number(value)));
        }
    };
    add("solder_mask_margin", pad.mask_margin);
    add("solder_paste_margin", pad.paste_margin);
    add("solder_paste_margin_ratio", pad.paste_ratio);
    add("clearance", pad.clearance);
    out
}

/// The outline of a pad that's no plain shape, from its centre along its own
/// axes, less its notches: a closed line for each piece.
fn own_shape(pad: &Pad) -> Vec<Vec<Pt>> {
    let outline: Vec<Pt> = pad
        .outline(64)
        .into_iter()
        .map(|p| (p - pad.center).rotated(-pad.rotation, Pt::ORIGIN))
        .collect();
    if pad.cuts.is_empty() {
        return vec![outline];
    }
    let notches: Vec<Vec<Pt>> = pad
        .cuts
        .iter()
        .map(|cut| {
            let at = cut.at.rotated(-pad.rotation, Pt::ORIGIN);
            let round = fine_circle(at, cut.radius);
            round.into_iter().map(|[x, y]| Pt::new(x, y)).collect()
        })
        .collect();
    pad_polygon::less(&[outline], &notches)
}

/// Each piece of `path`, and where it starts.
fn pieces(path: &ArcPath) -> impl Iterator<Item = (Pt, Piece)> + '_ {
    let ends = path.pieces.iter().map(Piece::end);
    std::iter::once(path.start)
        .chain(ends)
        .zip(path.pieces.iter().copied())
}

/// Halfway along an arc from `from`; `None` for a straight piece.
fn middle_of(from: Pt, piece: Piece) -> Option<Pt> {
    let Piece::Arc {
        end,
        center,
        anticlockwise,
    } = piece
    else {
        return None;
    };
    let (a, b) = ((from - center).angle(), (end - center).angle());
    let half = if anticlockwise {
        Geometry::normalize(b - a) / 2.0
    } else {
        -Geometry::normalize(a - b) / 2.0
    };
    Some(center + Pt::polar(from.distance(center), a + half))
}

/// Draw `path`, in the file's coordinates, as lines and arcs (`gr_line`, or
/// `fp_line` in a footprint).
fn draw(
    out: &mut String,
    indent: &str,
    of: &str,
    path: &ArcPath,
    width: f64,
    layer: impl Display,
) -> Result<()> {
    let rest = format!(
        "(stroke (width {}) (type solid)) (layer \"{layer}\"))",
        number(width)
    );
    for (from, piece) in pieces(path) {
        let (start, end) = (pair(from), pair(piece.end()));
        match middle_of(from, piece).map(pair) {
            Some(mid) => writeln!(
                out,
                "{indent}({of}_arc (start {start}) (mid {mid}) (end {end}) {rest}"
            )?,
            None if start == end => {}
            None => writeln!(out, "{indent}({of}_line (start {start}) (end {end}) {rest}")?,
        }
    }
    Ok(())
}

/// A piece of fill (an outline then its holes) as one closed line, going
/// straight left from each hole to what's there and back, as KiCad keeps it.
/// A pour can have hundreds of holes, so each looks for its cut once.
fn in_one_line(shape: &[Vec<Pt>]) -> Option<Vec<Pt>> {
    let (outline, holes) = shape.split_first()?;
    let mut line = outline.clone();
    // The leftmost first, so all that's to a hole's left is in the line.
    let mut holes: Vec<(usize, &Vec<Pt>)> = holes
        .iter()
        .filter_map(|hole| {
            let left = (0..hole.len()).min_by(|a, b| hole[*a].x.total_cmp(&hole[*b].x))?;
            Some((left, hole))
        })
        .collect();
    holes.sort_by(|(a, one), (b, other)| one[*a].x.total_cmp(&other[*b].x));
    for (left, hole) in holes {
        let from = hole[left];
        let hit = (0..line.len())
            .filter_map(|i| {
                let (a, b) = (line[i], line[(i + 1) % line.len()]);
                if (a.y > from.y) == (b.y > from.y) {
                    return None;
                }
                let x = a.x + (b.x - a.x) * (from.y - a.y) / (b.y - a.y);
                (x <= from.x).then_some((i, x))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, x)) = hit else {
            continue;
        };
        let cut = Pt::new(x, from.y);
        let round = hole[left..].iter().chain(&hole[..=left]).copied();
        let detour: Vec<Pt> = std::iter::once(cut)
            .chain(round)
            .chain(std::iter::once(cut))
            .collect();
        line.splice(i + 1..i + 1, detour);
    }
    (line.len() >= 3).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outlines::ring_area;

    #[test]
    fn a_fills_holes_are_cut_open_in_one_line() {
        let square = |x: f64, y: f64, s: f64| {
            vec![
                Pt::new(x, y),
                Pt::new(x + s, y),
                Pt::new(x + s, y + s),
                Pt::new(x, y + s),
            ]
        };
        let hole = |x, y| square(x, y, 2.0).into_iter().rev().collect::<Vec<_>>();
        // One beside another, so the second's cut ends on the first.
        let shape = [square(0.0, 0.0, 10.0), hole(6.0, 4.0), hole(2.0, 4.5)];
        let line = in_one_line(&shape).unwrap();
        assert!((ring_area(&line) - 92.0).abs() < 1e-9);
        assert!(!polygon_contains(&line, Pt::new(7.0, 5.0)));
        assert!(!polygon_contains(&line, Pt::new(3.0, 5.0)));
        assert!(polygon_contains(&line, Pt::new(5.0, 5.0)));
    }

    #[test]
    fn a_footprints_name_is_one_kicad_takes() {
        assert_eq!(library_name("Resistor_SMD:R_0603"), "R_0603");
        assert_eq!(library_name("JST SH 2P side"), "JST SH 2P side");
        assert_eq!(library_name("1/4\" jack"), "1_4_ jack");
    }
}
