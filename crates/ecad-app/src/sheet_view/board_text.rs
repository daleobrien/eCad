//! The user's own text on the board (see [`ecad_core::board_text`]): the Aa
//! tool, which drops one at a click with its words ready to type, picking
//! one, and the details of one picked. Its layer and face are the drawing
//! tools' (`draft.rs`), and whether it's curved the Aa menu's
//! (`text_menu.rs`).

use super::details_card::{detail_row, pair_row, NUMBER_W};
use super::draft::draft_pitch;
use super::draft_panel::{face_choices, layer_choices};
use super::rules_panel::quiet;
use super::segmented::{chooser, stepped, Choice};
use super::*;
use crate::text_shape::TextShape;
use ecad_core::board_text::{BoardText, BoardTextField};
use ecad_core::{Board, BoardLayer};

/// A new text's words, until they're typed over.
const NEW_WORDS: &str = "Text";

fn shape_choices() -> Vec<Choice<TextShape>> {
    TextShape::ALL
        .into_iter()
        .map(|shape| Choice::text(shape.title(), shape))
        .collect()
}

impl SheetView {
    /// Pick up the text tool, or put it away if it's in hand.
    pub(crate) fn toggle_board_text_tool(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_board_text() {
            self.tool = Tool::Select;
        } else {
            self.take_board_text_tool(cx);
        }
        cx.notify();
    }

    pub(crate) fn take_board_text_tool(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_route() {
            self.toggle_routing(cx);
        }
        self.take_up(Tool::BoardText { cursor: None });
        // Where it goes shows in the PCB's details.
        self.show_properties();
    }

    /// The text a click at `at` drops.
    fn new_board_text(&self, at: Pt) -> BoardText {
        let mut text = BoardText::new(NEW_WORDS, at);
        text.layer = self.draft.layer;
        text.back = self.draft.back;
        text.set_straight(self.text_shape.is_straight());
        text
    }

    /// Follow the pointer with the text to drop.
    pub(crate) fn board_text_move(&mut self, sheet: Pt, alt: bool, cx: &mut Context<Self>) {
        let to = self
            .board_point(sheet)
            .map(|bp| bp.snapped(draft_pitch(alt)));
        if let Tool::BoardText { cursor } = &mut self.tool {
            if *cursor != to {
                *cursor = to;
                cx.notify();
            }
        }
    }

    /// The text following the pointer.
    pub(crate) fn board_text_preview(&self) -> Option<BoardText> {
        match self.tool {
            Tool::BoardText { cursor } => Some(self.new_board_text(cursor?)),
            _ => None,
        }
    }

    /// A click on the board with the tool in hand: drop a text there, put
    /// the tool away and start typing its words.
    pub(crate) fn board_text_click(
        &mut self,
        sheet: Pt,
        ev: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        if let Some(bp) = self.board_point(sheet) {
            self.place_board_text(bp.snapped(draft_pitch(ev.modifiers.alt)), cx);
        }
    }

    fn place_board_text(&mut self, at: Pt, cx: &mut Context<Self>) {
        let text = self.new_board_text(at);
        let id = text.id;
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.texts.push(text);
        }
        self.tool = Tool::Select;
        self.pcb.select_only(id);
        self.show_properties();
        self.start_board_text_edit(id, BoardTextField::Words, cx);
        // Typing replaces the words it starts with.
        if let Some(edit) = &mut self.editing {
            edit.buffer.select_all();
        }
    }

    /// The text under `bp` (board millimetres), on a layer that shows. One
    /// on the far face gives way to what's over it.
    pub(crate) fn board_text_at(&self, bp: Pt) -> Option<Uuid> {
        let first = *self.board_texts_at(bp).first()?;
        let texts = &self.board_ref()?.texts;
        let near = texts
            .iter()
            .any(|t| t.id == first && t.back == self.pcb.seen_from_below());
        let covered =
            || self.board_copper_at(bp).is_some() || !self.board_placements_at(bp).is_empty();
        (near || !covered()).then_some(first)
    }

    /// The texts under `bp` on layers that show, those on the face looked at
    /// first.
    pub(crate) fn board_texts_at(&self, bp: Pt) -> Vec<Uuid> {
        let Some(board) = self.board_ref() else {
            return Vec::new();
        };
        let reach = self.board_reach(2.0);
        let shown = self.shown_layers();
        let under = |text: &&BoardText| {
            let layer = BoardLayer::of_drawing(text.layer, text.back);
            shown.alpha(layer).is_some() && text.distance_to(bp) <= reach
        };
        let mut found: Vec<&BoardText> = board.texts.iter().rev().filter(under).collect();
        found.sort_by_key(|text| text.back != self.pcb.seen_from_below());
        found.into_iter().map(|text| text.id).collect()
    }

    /// How many of the selected board items are texts.
    pub(crate) fn selected_board_texts(&self) -> usize {
        self.board_ref().map_or(0, |board| {
            let texts = board.texts.iter();
            texts
                .filter(|t| self.pcb.selection().contains(&t.id))
                .count()
        })
    }

    /// Change text `id` with `change`, as one undo step.
    fn change_board_text(
        &mut self,
        id: Uuid,
        change: impl FnOnce(&mut BoardText),
        cx: &mut Context<Self>,
    ) {
        self.edit(|this| {
            let texts = this.board_mut().map(|board| &mut board.texts);
            let Some(text) = texts.and_then(|texts| texts.iter_mut().find(|t| t.id == id)) else {
                return false;
            };
            let before = text.clone();
            change(text);
            *text != before
        });
        cx.notify();
    }

    /// Where the tool in hand's text goes, and its shape.
    pub(crate) fn board_text_tool_details(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.tool.is_board_text() {
            return None;
        }
        let (content, open) = self.details_card("board-text-tool-card", "New text", None, None, cx);
        if !open {
            return Some(content);
        }
        let shape = chooser(
            cx,
            "new-text-shape",
            shape_choices(),
            self.text_shape,
            |this, shape, cx| {
                this.text_shape = shape;
                shape.remember();
                cx.notify();
            },
        );
        Some(
            self.draw_on_rows(content, cx)
                .child(detail_row("Shape", shape)),
        )
    }

    /// The details of the text selected on its own, if one is.
    pub(crate) fn board_text_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let mut texts = board
            .texts
            .iter()
            .filter(|t| self.pcb.selection().contains(&t.id));
        let text = texts.next().filter(|_| self.pcb.selection().len() == 1)?;
        let id = text.id;
        let (mut content, open) = self.details_card("board-text-card", "Text", None, None, cx);
        if !open {
            return Some(content);
        }
        let layer = stepped(
            cx,
            "board-text-layer",
            layer_choices(),
            text.layer,
            move |this, layer, cx| this.change_board_text(id, |t| t.layer = layer, cx),
        );
        let face = chooser(
            cx,
            "board-text-face",
            face_choices(),
            text.back,
            move |this, back, cx| this.change_board_text(id, |t| t.back = back, cx),
        );
        let current = match text.is_straight() {
            true => TextShape::Straight,
            false => TextShape::Curved,
        };
        let shape = chooser(
            cx,
            "board-text-shape",
            shape_choices(),
            current,
            move |this, shape, cx| {
                this.change_board_text(id, |t| t.set_straight(shape.is_straight()), cx)
            },
        );
        let mut field = |field| self.board_text_box(text, field, cx);
        let words = field(BoardTextField::Words).flex_1();
        let (x, y) = (field(BoardTextField::X), field(BoardTextField::Y));
        let number = |field: Stateful<Div>| field.flex_none().w(px(NUMBER_W));
        let height = number(field(BoardTextField::Height));
        let angle = number(field(BoardTextField::Angle));
        let radius = (!text.is_straight()).then(|| number(field(BoardTextField::Radius)));
        content = content
            .child(detail_row(BoardTextField::Words.label(), words))
            .child(detail_row("Layer", layer))
            .child(detail_row("Face", face))
            .child(pair_row("Position", x, ",", y))
            .child(detail_row(BoardTextField::Height.label(), height).child(quiet("mm".into())))
            .child(detail_row(BoardTextField::Angle.label(), angle).child(quiet("°".into())))
            .child(detail_row("Shape", shape));
        if let Some(radius) = radius {
            let bends = vec![
                Choice::text("Up", false).tip("Arched over the middle of its circle"),
                Choice::text("Down", true).tip("Hung round the bottom of its circle"),
            ];
            let bend = chooser(
                cx,
                "board-text-bend",
                bends,
                text.radius < 0.0,
                move |this, down, cx| {
                    let bend = move |t: &mut BoardText| {
                        t.radius = if down {
                            -t.radius.abs()
                        } else {
                            t.radius.abs()
                        }
                    };
                    this.change_board_text(id, bend, cx)
                },
            );
            content = content
                .child(detail_row(BoardTextField::Radius.label(), radius).child(quiet("mm".into())))
                .child(detail_row("Bend", bend));
        }
        Some(content)
    }

    /// The box `field` of `text` is typed in.
    fn board_text_box(
        &self,
        text: &BoardText,
        field: BoardTextField,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = text.id;
        self.edit_box(
            field.label(),
            EditTarget::BoardText { id, field },
            field.value(text),
            cx,
            move |this, cx| this.start_board_text_edit(id, field, cx),
        )
    }

    /// Start typing `field` of text `id`.
    pub(crate) fn start_board_text_edit(
        &mut self,
        id: Uuid,
        field: BoardTextField,
        cx: &mut Context<Self>,
    ) {
        let texts = self.board_ref().map(|board| &board.texts);
        let Some(text) = texts.and_then(|texts| texts.iter().find(|t| t.id == id)) else {
            return;
        };
        let value = field.value(text);
        self.drag = Drag::Idle;
        self.pcb.end_drag();
        self.editing = Some(EditState {
            target: EditTarget::BoardText { id, field },
            buffer: TextEdit::new(value),
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use gpui::{Entity, TestAppContext};

    use super::*;
    use crate::toolbar::ToolbarItem;

    fn view(cx: &mut TestAppContext) -> Entity<SheetView> {
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].board = Some(Board::default());
        cx.new(|cx| {
            let mut view = SheetView::new(drawing, "text".into(), None, cx);
            view.in_pcb = true;
            view.viewport.zoom = 4.0;
            view
        })
    }

    fn texts(view: &SheetView) -> &[BoardText] {
        &view.board_ref().unwrap().texts
    }

    #[gpui::test]
    fn text_is_dropped_typed_moved_turned_and_undone(cx: &mut TestAppContext) {
        let view = view(cx);
        view.update(cx, |view, cx| {
            view.text_shape = TextShape::Straight;
            view.draft.back = true;
            view.perform(ToolbarItem::BoardText, cx);
            assert!(view.tool.is_board_text());
            view.place_board_text(Pt::new(10.0, 10.0), cx);
            // Its words are ready to type, and the tool is put away.
            assert_eq!(view.tool, Tool::Select);
            let editing = view.editing.as_mut().unwrap();
            editing.buffer.insert("Hello");
            view.commit_edit(cx);
            let text = &texts(view)[0];
            assert_eq!((text.text.as_str(), text.back), ("Hello", true));
            assert!(text.is_straight());
            let id = text.id;
            assert_eq!(*view.pcb.selection(), HashSet::from([id]));

            // Seen from above, it's found where nothing covers it.
            assert_eq!(view.board_text_at(Pt::new(10.5, 10.0)), Some(id));
            assert_eq!(view.board_text_at(Pt::new(10.0, 30.0)), None);

            let placed = view.drawing.clone();
            view.nudge_board_selection(Pt::new(1.0, 0.0), cx);
            view.rotate_board_selection(cx);
            view.flip_board_selection(cx);
            let text = &texts(view)[0];
            assert_eq!((text.at, text.back), (Pt::new(11.0, 10.0), false));
            assert_eq!(text.rotation, std::f64::consts::FRAC_PI_2);
            for _ in 0..3 {
                view.undo();
            }
            assert_eq!(view.drawing, placed);

            view.pcb.select(HashSet::from([id]));
            view.delete_board_selection(cx);
            assert!(texts(view).is_empty());
        });
    }

    #[gpui::test]
    fn the_menu_on_the_board_places_what_it_picks(cx: &mut TestAppContext) {
        let view = view(cx);
        view.update(cx, |view, cx| {
            for shape in TextShape::ALL {
                view.open_text_menu(cx);
                assert_eq!(view.tool, Tool::Select);
                view.choose_text_shape(shape, cx);
                assert!(view.tool.is_board_text());
                view.place_board_text(Pt::new(5.0, 5.0), cx);
                let text = texts(view).last().unwrap();
                assert_eq!(text.is_straight(), shape.is_straight());
            }
            // Changing nothing takes no undo step.
            let id = texts(view)[0].id;
            let steps = view.history.undo.len();
            view.change_board_text(id, |t| t.set_straight(true), cx);
            assert_eq!(view.history.undo.len(), steps);
            view.change_board_text(id, |t| t.set_straight(false), cx);
            assert_eq!(view.history.undo.len(), steps + 1);
        });
    }
}
