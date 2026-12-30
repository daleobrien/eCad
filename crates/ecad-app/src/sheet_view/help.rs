//! Help in tooltips: resting the pointer on a toolbar button, a layer, a pin
//! type or a details field shows its name in bold and a sentence or two on
//! what it is. The words live beside what they describe (for the toolbar,
//! [`ToolbarItem::help`](crate::toolbar::ToolbarItem)); this draws them.

use super::panels::field_label;
use super::*;

/// The width of a help tooltip, its text wrapping within it.
const HELP_WIDTH: f32 = 280.0;

/// A tooltip with a name and, under it, what it is.
pub(crate) struct HelpTip {
    title: SharedString,
    help: SharedString,
}

impl Render for HelpTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut tip = div()
            .font_family(crate::fonts::SANS)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .bg(rgb(palette::TOOLTIP_BG))
            .text_color(rgb(palette::WHITE))
            .text_sm()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            );
        if !self.help.is_empty() {
            // A set width, not just a greatest one: text only wraps to a
            // width it's given, and the tooltip is measured as it wraps.
            tip = tip.w(px(HELP_WIDTH)).child(
                div()
                    .text_xs()
                    .text_color(rgb(palette::HELP_TEXT))
                    .child(self.help.clone()),
            );
        }
        tip
    }
}

/// What a part's details field holds, for its label's tooltip.
pub(crate) fn part_field_help(field: InspectorField) -> &'static str {
    match field {
        InspectorField::Prefix => {
            "The letters before the number in the reference: R for resistors, U for chips."
        }
        InspectorField::Reference => {
            "Its name on the drawing: letters and a number, like R12. Type R? to number it later."
        }
        InspectorField::Name => "What the part is, as the library names it.",
        InspectorField::Value => {
            "What's printed by the part and listed in the BOM: 10k, 100nF, or a part number."
        }
        InspectorField::Footprint => {
            "Its pads and outline on the PCB. Click to choose another from the library."
        }
        InspectorField::Manufacturer => "Who makes it, for the BOM.",
        InspectorField::Description => "A line on what it is, for the BOM.",
        InspectorField::Datasheet => "Where its datasheet is: a link, or the full path of a PDF.",
    }
}

/// A field's label in a details panel, like [`field_label`], with a tooltip
/// saying what the field holds.
pub(crate) fn field_label_help(label: &'static str, help: &'static str) -> Stateful<Div> {
    div()
        .id(ElementId::Name(format!("field-label-{label}").into()))
        .flex_none()
        .child(field_label(label))
        .tooltip(help_tip(label, help))
}

/// A tooltip showing `title`, and `help` under it (none if it's empty), for
/// an element's `.tooltip(…)`.
pub(crate) fn help_tip(
    title: impl Into<SharedString>,
    help: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (title, help) = (title.into(), help.into());
    move |_window, cx| {
        let (title, help) = (title.clone(), help.clone());
        cx.new(|_cx| HelpTip { title, help }).into()
    }
}
