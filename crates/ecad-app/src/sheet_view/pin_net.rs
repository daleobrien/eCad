//! Connect by name, in the app: double-click a free pin end and type a net
//! name there (the nets with names like it listed underneath to pick), or
//! type it in the pin's Net box in the part's Pins card. A free pin gets a
//! stub and a label ([`ecad_core::pin_net`]); a pin already on a net
//! renames that net, as the net card does.

use super::*;
use ecad_core::pin_net::{connect_pin, label_style};

/// Most nets listed under the box.
const MOST_LISTED: usize = 6;

impl SheetView {
    /// The pin (part and item) whose end is at `p`, if it's joined to
    /// nothing.
    pub(crate) fn free_pin_at(&self, p: Pt) -> Option<(Uuid, usize)> {
        let reach = f64::from(PICK_PIXELS / self.viewport.zoom.max(0.0001));
        let derived = self.derived();
        let page = self.drawing.pages.get(self.page_index)?;
        let hidden = self.hidden_parts();
        page.parts
            .iter()
            .filter(|part| !hidden.contains(&part.id))
            .find_map(|part| {
                part.items.iter().enumerate().find_map(|(item, pin)| {
                    let end = *pin.points.first()?;
                    let free = pin.kind == PrimitiveKind::Pin
                        && end.distance(p) <= reach
                        && !derived.netlist.net_of.contains_key(&ItemRef {
                            part: part.id,
                            item,
                        });
                    free.then_some((part.id, item))
                })
            })
    }

    /// Start typing a net name for pin `item` of `part`, on the sheet or
    /// in its Pins card.
    pub(crate) fn start_pin_net(
        &mut self,
        part: Uuid,
        item: usize,
        on_sheet: bool,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        let name = self.pin_net_name(part, item).unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PinNet {
                part,
                item,
                on_sheet,
            },
            buffer: TextEdit::new(name),
        });
        cx.notify();
    }

    /// The name of the net pin `item` of `part` is on, if it's on one.
    pub(crate) fn pin_net_name(&self, part: Uuid, item: usize) -> Option<String> {
        let derived = self.derived();
        let net = derived.netlist.net_of.get(&ItemRef { part, item })?;
        derived.netlist.nets.get(*net).map(|net| net.name.clone())
    }

    /// Join pin `item` of `part` to net `name`: a stub and label on a free
    /// pin; a pin on a net renames the net. Returns whether anything
    /// changed.
    pub(crate) fn commit_pin_net(&mut self, part: Uuid, item: usize, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        let derived = self.derived();
        if let Some(&net) = derived.netlist.net_of.get(&ItemRef { part, item }) {
            // Rename the net through one of its wires or labels.
            let net = &derived.netlist.nets[net];
            let through = net.wires.first().or(net.labels.first()).map(|r| r.part);
            return through.is_some_and(|wire| self.commit_net_name(wire, name));
        }
        let style = label_style(&self.drawing, name);
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing)
            .pages
            .get_mut(index)
            .is_some_and(|page| connect_pin(page, part, item, name, style))
    }

    /// The box over a pin's end while its net name is typed there.
    pub(crate) fn pin_net_overlay(&self, part: Uuid, item: usize) -> Option<EditOverlay> {
        let state = self.editing.as_ref()?;
        let pin = self
            .drawing
            .pages
            .get(self.page_index)?
            .parts
            .iter()
            .find(|p| p.id == part)?
            .items
            .get(item)?;
        let end = self.view().sp(*pin.points.first()?);
        let x: f32 = end.x.into();
        let y: f32 = end.y.into();
        Some(EditOverlay {
            x: x + 6.0,
            y: y - 11.0,
            w: 140.0,
            h: 22.0,
            text: state.buffer.text().to_string(),
            caret: state.buffer.caret(),
            selection: state.buffer.selection(),
            caret_on: self.caret_on,
            size_px: 12.0,
            boxed: true,
        })
    }

    /// Named nets like what's typed, to pick from under the box on the
    /// sheet.
    pub(crate) fn pin_net_suggestions(&self, cx: &mut Context<Self>) -> AnyElement {
        let none = || div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        let Some(state) = self.editing.as_ref() else {
            return none();
        };
        let EditTarget::PinNet {
            part,
            item,
            on_sheet: true,
        } = state.target
        else {
            return none();
        };
        let Some(overlay) = self.pin_net_overlay(part, item) else {
            return none();
        };
        let typed = state.buffer.text().trim().to_lowercase();
        let derived = self.derived();
        let mut names: Vec<String> = derived
            .netlist
            .nets
            .iter()
            .filter(|net| net.is_named && net.name.to_lowercase().contains(&typed))
            .map(|net| net.name.clone())
            .collect();
        names.sort();
        names.dedup();
        names.truncate(MOST_LISTED);
        if names.is_empty() {
            return none();
        }
        let mut list = div()
            .id("pin-net-names")
            .absolute()
            .left(px(overlay.x))
            .top(px(overlay.y + overlay.h + 2.0))
            .w(px(overlay.w))
            .flex()
            .flex_col()
            .py(px(2.0))
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(6.0))
            .text_sm()
            .occlude();
        for (row, name) in names.into_iter().enumerate() {
            let picked = name.clone();
            list = list.child(
                div()
                    .id(("pin-net-name", row))
                    .px(px(8.0))
                    .py(px(1.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                    .child(name)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            if let Some(state) = this.editing.as_mut() {
                                state.buffer = TextEdit::new(picked.clone());
                            }
                            this.commit_edit(cx);
                        }),
                    ),
            );
        }
        list.into_any_element()
    }

    /// A pin's Net box in its part's Pins card.
    pub(crate) fn pin_net_box(&self, part: Uuid, item: usize, cx: &mut Context<Self>) -> Div {
        let target = EditTarget::PinNet {
            part,
            item,
            on_sheet: false,
        };
        let name = self.pin_net_name(part, item).unwrap_or_default();
        div().flex_none().w(px(72.0)).child(self.edit_box(
            "pin-net",
            target,
            name,
            cx,
            move |this, cx| this.start_pin_net(part, item, false, cx),
        ))
    }
}
