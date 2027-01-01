//! What new lines, shapes and text are drawn with: on the schematic the
//! colour, width and style, on the board the footprint layer and face, and
//! the kind of text and grid of pads placed next.

use ecad_core::board_text::BoardText;
use ecad_core::draft::{PadGrid, PadKind};
use ecad_core::{
    BoardLayer, FootprintLayer, LineStyle, Primitive, PrimitiveKind, Pt, Transform, RGBA,
};

use crate::text_shape::TextShape;

/// What new things are drawn with.
pub(crate) struct Ink {
    color: RGBA,
    width: f64,
    style: LineStyle,
    /// The kind of text the Aa button places.
    text_shape: TextShape,
    /// The drawing layer a footprint tool, or the board's text, draws on.
    layer: FootprintLayer,
    /// Drawing on the back face.
    back: bool,
    /// The grid of pads the grid tool places, and their kind.
    grid: PadGrid,
    grid_kind: PadKind,
}

impl Ink {
    pub(crate) fn new() -> Self {
        Self {
            color: RGBA::INK,
            width: 0.5,
            style: LineStyle::Solid,
            text_shape: match cfg!(test) {
                true => Default::default(),
                false => TextShape::chosen(),
            },
            layer: FootprintLayer::Silk,
            back: false,
            grid: Default::default(),
            grid_kind: PadKind::ThroughHole,
        }
    }

    // MARK: - On the schematic

    pub(crate) fn color(&self) -> RGBA {
        self.color
    }

    pub(crate) fn width(&self) -> f64 {
        self.width
    }

    pub(crate) fn style(&self) -> LineStyle {
        self.style
    }

    /// The width and colour of a wire, such as one put in by a move.
    pub(crate) fn wire(&self) -> (f64, RGBA) {
        (self.width, self.color)
    }

    /// Draw in `color` from now on.
    pub(crate) fn draw_in(&mut self, color: RGBA) {
        self.color = color;
    }

    /// Draw lines `width` wide from now on.
    pub(crate) fn draw_wide(&mut self, width: f64) {
        self.width = width;
    }

    /// Draw lines and shapes in `style` from now on.
    pub(crate) fn draw_styled(&mut self, style: LineStyle) {
        self.style = style;
    }

    /// The kind of text placed next.
    pub(crate) fn text_shape(&self) -> TextShape {
        self.text_shape
    }

    /// Place text of `shape` from now on, in every drawing.
    pub(crate) fn write_in(&mut self, shape: TextShape) {
        self.text_shape = shape;
        shape.remember();
    }

    /// Text for the board that says `words`, at `at`.
    pub(crate) fn board_text(&self, words: &str, at: Pt) -> BoardText {
        let mut text = BoardText::new(words, at);
        text.layer = self.layer;
        text.back = self.back;
        text.set_straight(self.text_shape.is_straight());
        text
    }

    /// A new `kind` of shape, centred on `at`.
    pub(crate) fn shape(&self, kind: PrimitiveKind, at: Pt) -> Primitive {
        let mut item = Primitive::template(kind);
        if kind == PrimitiveKind::Text && self.text_shape.is_straight() {
            item.radius = 0.0;
        }
        item.color = self.color;
        item.line_width = self.width;
        if item.can_style() {
            item.line_style = self.style;
        }
        item.move_by(at);
        item
    }

    // MARK: - On the board

    /// The drawing layer drawn on.
    pub(crate) fn layer(&self) -> FootprintLayer {
        self.layer
    }

    /// Whether that's on the back face.
    pub(crate) fn on_back(&self) -> bool {
        self.back
    }

    /// The layer and face drawn on, as the board has them.
    pub(crate) fn board_layer(&self) -> BoardLayer {
        BoardLayer::of_drawing(self.layer, self.back)
    }

    /// Draw on `layer`, on the back face or the front.
    pub(crate) fn draw_on(&mut self, layer: FootprintLayer, back: bool) {
        self.layer = layer;
        self.back = back;
    }

    /// Draw on the back face, or the front, and on the same layer.
    pub(crate) fn draw_on_face(&mut self, back: bool) {
        self.back = back;
    }

    /// The grid of pads placed next.
    pub(crate) fn grid(&self) -> PadGrid {
        self.grid
    }

    pub(crate) fn grid_kind(&self) -> PadKind {
        self.grid_kind
    }

    /// Place grids as `grid` says from now on.
    pub(crate) fn lay_grid(&mut self, grid: PadGrid) {
        self.grid = grid;
    }

    /// Place grids of `kind` from now on.
    pub(crate) fn lay_grid_of(&mut self, kind: PadKind) {
        self.grid_kind = kind;
    }
}
