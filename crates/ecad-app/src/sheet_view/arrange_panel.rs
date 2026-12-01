//! Arrange, folded away at the foot of several parts' details on the
//! schematic, or several footprints' on the PCB: lay them out in a row, a
//! column or a grid of so many across, a gap apart edge to edge or a pitch
//! apart start to start (key switches 19.05 mm apart, say), in reference
//! order (R1, R2 … R10) or in the order they stand now, from where the first
//! of them is. On the schematic, wires on their pins stretch to follow, as
//! when they're dragged. One undo puts it all back.

use super::segmented::{action_button, chooser, Choice};
use super::*;
use crate::toolbar::format_width;
use ecad_core::arrange::{arrange, place_cmp, reference_cmp, Layout, Spacing};
use ecad_core::follow::Follow;
use ecad_core::BoardPlacement;

/// The layouts offered.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ArrangeShape {
    Row,
    Column,
    Grid,
}

/// The orders offered.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ArrangeOrder {
    /// By reference: R1, R2 … R10.
    Reference,
    /// As they stand: top to bottom, then left to right.
    Place,
}

/// The distances offered, in millimetres, for gaps and for pitches.
struct Distances {
    gaps: &'static [f64],
    pitches: &'static [f64],
}

/// On the schematic: multiples of its 2.54 mm grid.
const SCHEMATIC: Distances = Distances {
    gaps: &[0.0, 2.54, 5.08, 7.62, 10.16, 15.24, 25.4],
    pitches: &[5.08, 7.62, 10.16, 12.7, 15.24, 20.32, 25.4],
};

/// On the PCB: small clearances, and common pitches (19.05 mm for keys).
const BOARD: Distances = Distances {
    gaps: &[0.0, 0.5, 1.0, 2.0, 5.0],
    pitches: &[2.54, 5.08, 10.0, 15.0, 19.05, 20.0],
};

/// Arrange's settings, kept while the app runs: one set for the schematic,
/// one for the PCB.
pub(crate) struct ArrangeSettings {
    /// Whether the section is unfolded.
    open: bool,
    shape: ArrangeShape,
    /// How many across, for a grid.
    columns: usize,
    /// Spaced by pitch (start to start) rather than gap (edge to edge).
    by_pitch: bool,
    gap: f64,
    pitch: f64,
    order: ArrangeOrder,
}

impl ArrangeSettings {
    /// For the schematic: a grid step apart, edge to edge.
    pub(crate) fn schematic() -> Self {
        Self {
            open: false,
            shape: ArrangeShape::Grid,
            columns: 4,
            by_pitch: false,
            gap: 2.54,
            pitch: 10.16,
            order: ArrangeOrder::Reference,
        }
    }

    /// For the PCB: key switch pitch.
    pub(crate) fn board() -> Self {
        Self {
            by_pitch: true,
            gap: 1.0,
            pitch: 19.05,
            ..Self::schematic()
        }
    }

    fn layout(&self) -> Layout {
        match self.shape {
            ArrangeShape::Row => Layout::Row,
            ArrangeShape::Column => Layout::Column,
            ArrangeShape::Grid => Layout::Grid(self.columns),
        }
    }

    fn spacing(&self) -> Spacing {
        if self.by_pitch {
            Spacing::Pitch(self.pitch)
        } else {
            Spacing::Gap(self.gap)
        }
    }
}

/// The grid widths offered.
const COLUMNS: [usize; 9] = [2, 3, 4, 5, 6, 8, 10, 12, 16];

/// A labelled row of the section.
fn setting(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(super::panels::field_label(label))
        .child(control)
}

/// Distances as choices, "19.05 mm".
fn distance_choices(values: &[f64]) -> Vec<Choice<f64>> {
    values
        .iter()
        .map(|&v| Choice::text(format!("{} mm", format_width(v)), v))
        .collect()
}

impl SheetView {
    /// Arrange's settings for the schematic, or for the PCB (`board`).
    fn arrange_settings(&mut self, board: bool) -> &mut ArrangeSettings {
        if board {
            &mut self.board_arrange
        } else {
            &mut self.arrange
        }
    }

    /// The Arrange heading, and its settings and button when unfolded: for
    /// the selected parts, or the selected footprints (`board`).
    pub(crate) fn arrange_section(&self, board: bool, cx: &mut Context<Self>) -> Div {
        let settings = if board {
            &self.board_arrange
        } else {
            &self.arrange
        };
        let marker = if settings.open { "▾" } else { "▸" };
        let heading = div()
            .id("arrange-heading")
            .mt(px(6.0))
            .text_sm()
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(format!("{marker} Arrange"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    let settings = this.arrange_settings(board);
                    settings.open = !settings.open;
                    cx.notify();
                }),
            );
        let mut section = div().flex().flex_col().gap(px(4.0)).child(heading);
        if !settings.open {
            return section;
        }
        let shapes = vec![
            Choice::text("Row", ArrangeShape::Row),
            Choice::text("Column", ArrangeShape::Column),
            Choice::text("Grid", ArrangeShape::Grid),
        ];
        section = section.child(setting(
            "Layout",
            chooser(
                cx,
                "arrange-shape",
                shapes,
                settings.shape,
                move |this, shape, _| {
                    this.arrange_settings(board).shape = shape;
                },
            ),
        ));
        if settings.shape == ArrangeShape::Grid {
            let columns = COLUMNS
                .into_iter()
                .map(|n| Choice::text(n.to_string(), n))
                .collect();
            section = section.child(setting(
                "Across",
                chooser(
                    cx,
                    "arrange-columns",
                    columns,
                    settings.columns,
                    move |this, n, _| {
                        this.arrange_settings(board).columns = n;
                    },
                ),
            ));
        }
        let by = vec![Choice::text("Gap", false), Choice::text("Pitch", true)];
        section = section.child(setting(
            "Spacing",
            chooser(
                cx,
                "arrange-by",
                by,
                settings.by_pitch,
                move |this, by_pitch, _| {
                    this.arrange_settings(board).by_pitch = by_pitch;
                },
            ),
        ));
        let distances = if board { &BOARD } else { &SCHEMATIC };
        let (values, current) = if settings.by_pitch {
            (distances.pitches, settings.pitch)
        } else {
            (distances.gaps, settings.gap)
        };
        section = section.child(setting(
            if settings.by_pitch { "Pitch" } else { "Gap" },
            chooser(
                cx,
                "arrange-distance",
                distance_choices(values),
                current,
                move |this, v, _| {
                    let settings = this.arrange_settings(board);
                    if settings.by_pitch {
                        settings.pitch = v;
                    } else {
                        settings.gap = v;
                    }
                },
            ),
        ));
        let orders = vec![
            Choice::text("Reference", ArrangeOrder::Reference),
            Choice::text("Place", ArrangeOrder::Place),
        ];
        section = section.child(setting(
            "Order",
            chooser(
                cx,
                "arrange-order",
                orders,
                settings.order,
                move |this, order, _| {
                    this.arrange_settings(board).order = order;
                },
            ),
        ));
        section.child(div().flex().justify_end().child(action_button(
            cx,
            "arrange-go",
            "Arrange",
            true,
            move |this, cx| {
                if board {
                    this.arrange_placements(cx)
                } else {
                    this.arrange_parts(cx)
                }
            },
        )))
    }

    /// Lay the selected parts out as Arrange's settings say.
    pub(crate) fn arrange_parts(&mut self, cx: &mut Context<Self>) {
        let mut parts: Vec<(Uuid, Rect)> = self
            .selected_parts()
            .iter()
            .map(|part| (part.id, part.bounds()))
            .collect();
        if self.arrange.order == ArrangeOrder::Place {
            parts.sort_by(|a, b| place_cmp(&a.1, &b.1, GRID_PITCH));
        }
        let boxes: Vec<Rect> = parts.iter().map(|(_, b)| *b).collect();
        let moves = arrange(
            &boxes,
            self.arrange.layout(),
            self.arrange.spacing(),
            GRID_PITCH,
        );
        let (width, color) = (self.ink_width, self.ink_color);
        self.push_undo();
        let mut moved = false;
        if let Some(page) = self.page_mut() {
            for ((id, _), d) in parts.iter().zip(moves) {
                if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
                    continue;
                }
                // Each part with its own wiring following, as when dragged.
                let one: HashSet<Uuid> = HashSet::from([*id]);
                let mut follow = Follow::begin(page, &one);
                follow.move_by(page, &one, d, width, color);
                follow.finish(page, &one, 0.0, width, color);
                moved = true;
            }
        }
        if !moved {
            self.undo.pop();
        }
        cx.notify();
    }

    /// The selected footprints on the board, with the bounds of each (board
    /// millimetres), in reference order (R2 before R10).
    pub(crate) fn selected_footprints(&self) -> Vec<(BoardPlacement, Rect)> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let parts = self.drawing.board_parts();
        let reference = |placement: &BoardPlacement| {
            parts
                .iter()
                .find(|part| part.id == placement.part)
                .and_then(|part| part.info.as_ref())
                .map(|info| (info.prefix.clone(), info.index))
                .unwrap_or_default()
        };
        let mut placements: Vec<(BoardPlacement, Rect)> = board
            .placements
            .iter()
            .filter(|p| self.board_selection.contains(&p.id))
            .map(|p| {
                let bounds = match self.footprint_cache.get(&p.footprint) {
                    Some(Some(footprint)) => footprint.placed_bounds(p),
                    _ => p.world_rect(Footprint::MISSING),
                };
                (p.clone(), bounds)
            })
            .collect();
        placements.sort_by(|a, b| {
            let (ra, rb) = (reference(&a.0), reference(&b.0));
            reference_cmp((&ra.0, ra.1), (&rb.0, rb.1))
        });
        placements
    }

    /// Lay the selected footprints out as the PCB's Arrange settings say.
    pub(crate) fn arrange_placements(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let mut placements = self.selected_footprints();
        if self.board_arrange.order == ArrangeOrder::Place {
            placements.sort_by(|a, b| place_cmp(&a.1, &b.1, 1.0));
        }
        let boxes: Vec<Rect> = placements.iter().map(|(_, b)| *b).collect();
        let settings = &self.board_arrange;
        let moves = arrange(&boxes, settings.layout(), settings.spacing(), 0.0);
        self.push_undo();
        let mut moved = false;
        if let Some(board) = self.board_mut() {
            for ((placement, _), d) in placements.iter().zip(moves) {
                if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
                    continue;
                }
                if let Some(p) = board.placements.iter_mut().find(|p| p.id == placement.id) {
                    p.offset = Pt::new(p.offset.x + d.x, p.offset.y + d.y);
                    moved = true;
                }
            }
        }
        if !moved {
            self.undo.pop();
        }
        cx.notify();
    }
}
