//! Arrange, folded away at the foot of several parts' details on the
//! schematic, or several footprints' on the PCB: lay them out in a row, a
//! column or a grid so many across (filling rows or columns first), in
//! reference order (R1, R2 … R10) or the order they stand in now, from where
//! the first of them is. Below the settings a sketch shows the result to
//! scale, each part drawn and labelled, with the spacing across and down
//! marked on it:
//! a gap (edge to edge) or a pitch (start to start, like key switches
//! 19.05 mm apart), typed straight onto the sketch. On the schematic, wires
//! on the parts' pins stretch to follow, as when they're dragged. One undo
//! puts it all back. While Arrange is open, the drawing shows each part
//! faintly where it would go, with a dashed line from where it is now.

use super::caret::{edit_text, FieldSpot};
use super::segmented::{action_button, chooser, Choice};
use super::*;
use crate::focus::Focus;
use crate::render::{paint_drawn, BoardToSheet, CopperLook, Drawn, Ghost, Look};
use crate::toolbar::format_width;
use ecad_core::arrange::{arrange, place_cmp, reference_cmp, Fill, Layout, Spacing};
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

/// A number of Arrange's that is typed in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ArrangeValue {
    /// How many across, for a grid.
    Across,
    /// The spacing across, and down, in millimetres.
    H,
    V,
}

/// Arrange's settings, kept while the app runs: one set for the schematic,
/// one for the PCB.
pub(crate) struct ArrangeSettings {
    /// Whether the section is unfolded.
    open: bool,
    shape: ArrangeShape,
    across: usize,
    fill: Fill,
    /// Spaced by pitch (start to start) rather than gap (edge to edge).
    by_pitch: bool,
    /// The gap and the pitch, each across and down, in millimetres.
    gap: (f64, f64),
    pitch: (f64, f64),
    order: ArrangeOrder,
}

impl ArrangeSettings {
    /// For the schematic: a grid step apart, edge to edge.
    pub(crate) fn schematic() -> Self {
        Self {
            open: false,
            shape: ArrangeShape::Grid,
            across: 4,
            fill: Fill::Across,
            by_pitch: false,
            gap: (2.54, 2.54),
            pitch: (10.16, 10.16),
            order: ArrangeOrder::Reference,
        }
    }

    /// For the PCB: key switch pitch.
    pub(crate) fn board() -> Self {
        Self {
            by_pitch: true,
            gap: (1.0, 1.0),
            pitch: (19.05, 19.05),
            ..Self::schematic()
        }
    }

    fn layout(&self) -> Layout {
        match self.shape {
            ArrangeShape::Row => Layout::Row,
            ArrangeShape::Column => Layout::Column,
            ArrangeShape::Grid => Layout::Grid(self.across),
        }
    }

    /// The spacing across and down, as now chosen.
    fn spaced(&self) -> (f64, f64) {
        if self.by_pitch {
            self.pitch
        } else {
            self.gap
        }
    }

    fn spacing(&self) -> Spacing {
        let (h, v) = self.spaced();
        if self.by_pitch {
            Spacing::Pitch { h, v }
        } else {
            Spacing::Gap { h, v }
        }
    }

    /// `value` as typed into its box.
    fn shown(&self, value: ArrangeValue) -> String {
        match value {
            ArrangeValue::Across => self.across.to_string(),
            ArrangeValue::H => format_width(self.spaced().0),
            ArrangeValue::V => format_width(self.spaced().1),
        }
    }

    /// Take `typed` as `value`; text that isn't a sensible number is ignored.
    fn set(&mut self, value: ArrangeValue, typed: &str) {
        match value {
            ArrangeValue::Across => {
                if let Ok(n) = typed.parse::<usize>() {
                    self.across = n.clamp(1, 999);
                }
            }
            ArrangeValue::H | ArrangeValue::V => {
                let Some(mm) = typed
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                else {
                    return;
                };
                let pair = if self.by_pitch {
                    &mut self.pitch
                } else {
                    &mut self.gap
                };
                if value == ArrangeValue::H {
                    pair.0 = mm;
                } else {
                    pair.1 = mm;
                }
            }
        }
    }
}

/// One part (or footprint) of an arrangement: what to call it, where it is,
/// and how far it moves.
pub(crate) struct ArrangeItem {
    id: Uuid,
    label: String,
    bounds: Rect,
    to: Pt,
    drawn: Drawn,
}

impl ArrangeItem {
    /// Where it ends up.
    fn placed(&self) -> Rect {
        Rect::new(
            self.bounds.x + self.to.x,
            self.bounds.y + self.to.y,
            self.bounds.w,
            self.bounds.h,
        )
    }
}

/// The sketch's width, the most of its height the parts take, and the room
/// kept for the spacing marked across (above) and down (at the left).
const SKETCH_W: f32 = 240.0;
const SKETCH_MAX_H: f32 = 150.0;
const ROOM_TOP: f32 = 24.0;
const ROOM_LEFT: f32 = 40.0;
const ACCENT: u32 = palette::ACCENT;

/// A labelled row of the section.
fn setting(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(super::panels::field_label(label))
        .child(control)
}

/// The distinct values of `values`, in order, within a hair of each other.
fn distinct(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    values
}

impl SheetView {
    /// Arrange's settings for the schematic, or for the PCB (`board`).
    fn arrange_settings_mut(&mut self, board: bool) -> &mut ArrangeSettings {
        if board {
            &mut self.board_arrange
        } else {
            &mut self.arrange
        }
    }

    fn arrange_settings(&self, board: bool) -> &ArrangeSettings {
        if board {
            &self.board_arrange
        } else {
            &self.arrange
        }
    }

    /// Start typing Arrange's `value`.
    pub(crate) fn start_arrange_edit(
        &mut self,
        board: bool,
        value: ArrangeValue,
        cx: &mut Context<Self>,
    ) {
        let shown = self.arrange_settings(board).shown(value);
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::Arrange { board, value },
            buffer: TextEdit::new(shown),
        });
        cx.notify();
    }

    /// Take a typed Arrange `value`. It's a setting, not a change to the
    /// drawing.
    pub(crate) fn commit_arrange_value(&mut self, board: bool, value: ArrangeValue, typed: &str) {
        self.arrange_settings_mut(board).set(value, typed);
    }

    /// The selection as it would be arranged now: each part (or footprint,
    /// for the `board`) in order, labelled, with the move that puts it in
    /// place.
    pub(crate) fn arrange_plan(&self, board: bool) -> Vec<ArrangeItem> {
        let settings = self.arrange_settings(board);
        let mut items: Vec<ArrangeItem> = if board {
            self.selected_footprints()
                .into_iter()
                .map(|(placement, bounds)| ArrangeItem {
                    id: placement.id,
                    label: self
                        .drawing
                        .placement_part(&placement)
                        .and_then(|part| part.info.as_ref())
                        .map(|info| info.reference())
                        .unwrap_or_default(),
                    drawn: Drawn::Footprint(
                        self.footprint_cache
                            .get(&placement.footprint)
                            .cloned()
                            .flatten()
                            .map(Box::new),
                        Box::new(placement.clone()),
                    ),
                    bounds,
                    to: Pt::ORIGIN,
                })
                .collect()
        } else {
            self.selected_parts()
                .into_iter()
                .map(|part| ArrangeItem {
                    id: part.id,
                    label: part
                        .info
                        .as_ref()
                        .map(|_| part.reference_text())
                        .unwrap_or_default(),
                    bounds: part.bounds(),
                    to: Pt::ORIGIN,
                    drawn: Drawn::Part(Box::new(part.clone())),
                })
                .collect()
        };
        let grid = if board { 0.0 } else { GRID_PITCH };
        if settings.order == ArrangeOrder::Place {
            items.sort_by(|a, b| place_cmp(&a.bounds, &b.bounds, grid.max(1.0)));
        }
        let boxes: Vec<Rect> = items.iter().map(|item| item.bounds).collect();
        let moves = arrange(
            &boxes,
            settings.layout(),
            settings.fill,
            settings.spacing(),
            grid,
        );
        for (item, to) in items.iter_mut().zip(moves) {
            item.to = to;
        }
        items
    }

    /// The Arrange heading, and when unfolded its settings, the sketch and
    /// the button: for the selected parts, or footprints (`board`).
    pub(crate) fn arrange_section(&self, board: bool, cx: &mut Context<Self>) -> Div {
        let settings = self.arrange_settings(board);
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
                    let settings = this.arrange_settings_mut(board);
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
        let shape = chooser(
            cx,
            "arrange-shape",
            shapes,
            settings.shape,
            move |this, s, _| {
                this.arrange_settings_mut(board).shape = s;
            },
        );
        section = section.child(setting("Layout", shape));
        if settings.shape == ArrangeShape::Grid {
            let across = self.arrange_number(board, ArrangeValue::Across, cx);
            section = section.child(setting("Across", across));
        }
        let by = vec![Choice::text("Gap", false), Choice::text("Pitch", true)];
        section = section.child(setting(
            "Spacing",
            chooser(
                cx,
                "arrange-by",
                by,
                settings.by_pitch,
                move |this, p, _| {
                    this.arrange_settings_mut(board).by_pitch = p;
                },
            ),
        ));
        if settings.shape == ArrangeShape::Grid {
            let fills = vec![
                Choice::text("Across", Fill::Across),
                Choice::text("Down", Fill::Down),
            ];
            section = section.child(setting(
                "Fill",
                chooser(
                    cx,
                    "arrange-fill",
                    fills,
                    settings.fill,
                    move |this, f, _| {
                        this.arrange_settings_mut(board).fill = f;
                    },
                ),
            ));
        }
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
                move |this, o, _| {
                    this.arrange_settings_mut(board).order = o;
                },
            ),
        ));
        let plan = self.arrange_plan(board);
        section
            .children(self.arrange_sketch(board, &plan, cx))
            .child(div().flex().justify_end().child(action_button(
                cx,
                "arrange-go",
                "Arrange",
                true,
                move |this, cx| this.apply_arrange(board, cx),
            )))
    }

    /// A small box for typing Arrange's `value`, showing it meanwhile.
    fn arrange_number(&self, board: bool, value: ArrangeValue, cx: &mut Context<Self>) -> Div {
        let target = EditTarget::Arrange { board, value };
        self.tab_stop(target, move |this, cx| {
            this.start_arrange_edit(board, value, cx)
        });
        let editing = self.editing.as_ref().filter(|state| state.target == target);
        let spot = FieldSpot::with_inset(3.0);
        let shown = edit_text(
            editing.map(|state| &state.buffer),
            self.arrange_settings(board).shown(value),
            self.caret_on,
            &spot,
        );
        div()
            .relative()
            .flex_none()
            .min_w(px(30.0))
            .px(px(2.0))
            .border_1()
            .border_color(rgb(ACCENT))
            .rounded(px(FIELD_RADIUS))
            .bg(if editing.is_some() {
                rgb(palette::EDITING_BG)
            } else {
                rgb(palette::WHITE)
            })
            .text_xs()
            .child(shown)
            .child(spot.tracker())
            .on_mouse_move({
                let spot = spot.clone();
                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.click_field(target, &spot, ev, window, cx, |this, cx| {
                        this.start_arrange_edit(board, value, cx)
                    })
                }),
            )
    }

    /// The arrangement drawn small and to scale, each part labelled, with
    /// the spacing across and down marked and typed into on it.
    fn arrange_sketch(
        &self,
        board: bool,
        plan: &[ArrangeItem],
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let placed: Vec<Rect> = plan.iter().map(ArrangeItem::placed).collect();
        let extent = placed.iter().copied().reduce(|a, b| a.union(b))?;
        let settings = self.arrange_settings(board);
        let room_w = SKETCH_W - ROOM_LEFT - 4.0;
        let scale =
            (room_w / extent.w.max(1e-6) as f32).min(SKETCH_MAX_H / extent.h.max(1e-6) as f32);
        let x_of = |x: f64| ROOM_LEFT + (x - extent.x) as f32 * scale;
        let y_of = |y: f64| ROOM_TOP + (extent.max_y() - y) as f32 * scale;
        let height = ROOM_TOP + extent.h as f32 * scale + 4.0;
        let theme = self.layer_look.theme;
        let mut sketch = div()
            .relative()
            .w(px(SKETCH_W))
            .h(px(height))
            .border_1()
            .border_color(rgb(palette::BORDER_PALE))
            .rounded(px(4.0))
            .overflow_hidden()
            .bg(if board {
                theme.colours().board
            } else {
                rgb(palette::WHITE)
            });
        let drawn: Vec<(Drawn, Pt)> = plan.iter().map(|i| (i.drawn.clone(), i.to)).collect();
        // Where the sheet's (0, 0) falls in the sketch, as `x_of` and `y_of`.
        let left = ROOM_LEFT - extent.x as f32 * scale;
        let top = ROOM_TOP + extent.max_y() as f32 * scale;
        sketch = sketch.child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| {
                    let x: f32 = bounds.origin.x.into();
                    let y: f32 = bounds.origin.y.into();
                    let view = View {
                        zoom: scale,
                        ox: x + left,
                        oy: y + top,
                        sheet_h: 0.0,
                    };
                    // Footprints are drawn in board millimetres as they are.
                    let unit = ecad_core::Board {
                        scale: 1.0,
                        origin: Pt::ORIGIN,
                        ..ecad_core::Board::default()
                    };
                    let bs = Some(BoardToSheet::new(&unit, false, CopperLook::in_theme(theme)));
                    for (drawn, to) in &drawn {
                        paint_drawn(drawn, *to, bs, &view, Look::Sketch, window, cx);
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (item, r) in plan.iter().zip(&placed) {
            sketch = sketch.child(
                div()
                    .absolute()
                    .left(px(x_of(r.x)))
                    .top(px(y_of(r.max_y())))
                    .px(px(2.0))
                    .rounded(px(2.0))
                    .bg(rgba(palette::WHITE_ALPHA_69))
                    .text_size(px(8.0))
                    .text_color(rgb(palette::INK_SOFT))
                    .child(item.label.clone()),
            );
        }
        let (h, v) = settings.spaced();
        // Across: from the second column's start back by the spacing.
        let lefts = distinct(placed.iter().map(|r| r.x).collect());
        if settings.shape != ArrangeShape::Column && lefts.len() >= 2 {
            let (x1, x2) = (x_of(lefts[1] - h), x_of(lefts[1]));
            let y = ROOM_TOP - 6.0;
            sketch = sketch
                .child(
                    div()
                        .absolute()
                        .left(px(x1.min(x2)))
                        .top(px(y))
                        .w(px((x2 - x1).abs().max(1.0)))
                        .h(px(1.0))
                        .bg(rgb(ACCENT)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(((x1 + x2) / 2.0 - 16.0).max(0.0)))
                        .top(px(1.0))
                        .child(self.arrange_number(board, ArrangeValue::H, cx)),
                );
        }
        // Down: from the second row's top up by the spacing.
        let tops = distinct(placed.iter().map(|r| -r.max_y()).collect());
        if settings.shape != ArrangeShape::Row && tops.len() >= 2 {
            let top = -tops[1];
            let (y1, y2) = (y_of(top + v), y_of(top));
            let x = ROOM_LEFT - 6.0;
            sketch = sketch
                .child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y1.min(y2)))
                        .w(px(1.0))
                        .h(px((y2 - y1).abs().max(1.0)))
                        .bg(rgb(ACCENT)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(1.0))
                        .top(px(((y1 + y2) / 2.0 - 8.0).max(0.0)))
                        .child(self.arrange_number(board, ArrangeValue::V, cx)),
                );
        }
        Some(sketch)
    }

    /// The selection drawn where Arrange would put it, while Arrange is open
    /// in the details showing: the parts on the schematic, or the footprints
    /// (`board`) on the PCB.
    pub(crate) fn arrange_ghosts(&self) -> Option<(bool, Vec<Ghost>)> {
        if !self.show_right {
            return None;
        }
        let board = match self.focus() {
            Focus::Schematic if self.arrange.open && self.selected_parts().len() >= 2 => false,
            Focus::Board if self.board_arrange.open && self.board_selection.len() >= 2 => true,
            _ => return None,
        };
        let ghosts = self
            .arrange_plan(board)
            .into_iter()
            .map(|item| Ghost {
                drawn: item.drawn,
                bounds: item.bounds,
                to: item.to,
                in_place: false,
            })
            .collect();
        Some((board, ghosts))
    }

    /// Arrange the selected parts, or footprints (`board`), as planned.
    pub(crate) fn apply_arrange(&mut self, board: bool, cx: &mut Context<Self>) {
        if board {
            self.ensure_board_footprints();
        }
        let plan = self.arrange_plan(board);
        let (width, color) = (self.ink_width, self.ink_color);
        self.edit(|this| {
            let mut moved = false;
            for item in plan {
                let d = item.to;
                if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
                    continue;
                }
                if board {
                    if let Some(p) = this
                        .board_mut()
                        .and_then(|b| b.placements.iter_mut().find(|p| p.id == item.id))
                    {
                        p.offset = Pt::new(p.offset.x + d.x, p.offset.y + d.y);
                        moved = true;
                    }
                } else if let Some(page) = this.page_mut() {
                    // Each part with its own wiring following, as when dragged.
                    let one: HashSet<Uuid> = HashSet::from([item.id]);
                    let mut follow = Follow::begin(page, &one);
                    follow.move_by(page, &one, d, width, color);
                    follow.finish(page, &one, 0.0, width, color);
                    moved = true;
                }
            }
            moved
        });
        cx.notify();
    }

    /// The selected footprints on the board, with the bounds of each (board
    /// millimetres), in reference order (R2 before R10).
    pub(crate) fn selected_footprints(&self) -> Vec<(BoardPlacement, Rect)> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let reference = |placement: &BoardPlacement| {
            self.drawing
                .placement_part(placement)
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
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{distinct, ArrangeSettings, ArrangeValue};

    #[test]
    fn typed_values_set_the_spacing_in_use() {
        let mut settings = ArrangeSettings::board();
        settings.set(ArrangeValue::H, "20");
        settings.set(ArrangeValue::V, "nonsense");
        assert_eq!(settings.pitch, (20.0, 19.05));
        settings.by_pitch = false;
        settings.set(ArrangeValue::V, "0.5");
        assert_eq!(settings.gap, (1.0, 0.5));
        settings.set(ArrangeValue::Across, "0");
        assert_eq!(settings.across, 1);
        assert_eq!(settings.shown(ArrangeValue::V), "0.5");
    }

    #[test]
    fn distinct_values_ignore_rounding() {
        assert_eq!(
            distinct(vec![3.0, 1.0, 1.0 + 1e-9, 2.0]),
            vec![1.0, 2.0, 3.0]
        );
    }
}
