//! Changing pours: adding one over the whole board, taking one away, and
//! setting its net, layer, priority, gap, spoke width, least neck and islands. Each
//! change is one undo; the pours refill by themselves (`pours`).

use super::*;
use ecad_core::net_props::parse_amount;
use ecad_core::Zone;

impl SheetView {
    /// Add a pour over the whole board on the active copper layer, on the
    /// ground net if there is one, and pick it.
    pub(crate) fn add_pour(&mut self, cx: &mut Context<Self>) {
        if self.board_ref().is_none() {
            return;
        }
        self.commit_edit(cx);
        let net = self.likely_pour_net();
        let layer = self.routing.layer;
        let zone = Zone::new(&net, layer);
        let id = zone.id;
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.zones.push(zone);
        }
        self.pcb.selection.clear();
        self.show_pour(id);
        self.open.pours = true;
        cx.notify();
    }

    /// The net a new pour most likely wants: one named like ground, else
    /// the first named net.
    pub(crate) fn likely_pour_net(&self) -> String {
        let derived = self.derived();
        let nets = &derived.netlist.nets;
        let ground = nets.iter().find(|net| {
            let name = net.name.to_uppercase();
            net.is_named && (name == "GND" || name.contains("GND") || name.contains("VSS"))
        });
        ground
            .or_else(|| nets.iter().find(|net| net.is_named))
            .map_or_else(|| "GND".to_string(), |net| net.name.clone())
    }

    /// Take pour `id` away.
    pub(crate) fn remove_pour(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| {
            this.board_mut().is_some_and(|board| {
                let before = board.zones.len();
                board.zones.retain(|z| z.id != id);
                board.zones.len() != before
            })
        });
        self.pcb.picked_pour = self.pcb.picked_pour.filter(|picked| *picked != id);
        cx.notify();
    }

    pub(crate) fn set_pour_layer(&mut self, id: Uuid, layer: CopperLayer, cx: &mut Context<Self>) {
        self.update_pour(id, cx, |z| std::mem::replace(&mut z.layer, layer) != layer);
    }

    pub(crate) fn set_pour_islands(&mut self, id: Uuid, keep: bool, cx: &mut Context<Self>) {
        self.update_pour(id, cx, |z| {
            std::mem::replace(&mut z.keep_islands, keep) != keep
        });
    }

    /// Change pour `id`, as one undo (none when `change` says nothing
    /// changed).
    fn update_pour(
        &mut self,
        id: Uuid,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Zone) -> bool,
    ) {
        self.commit_edit(cx);
        self.edit(|this| {
            this.board_mut()
                .and_then(|board| board.zones.iter_mut().find(|z| z.id == id))
                .is_some_and(change)
        });
        cx.notify();
    }

    /// Start typing one of a pour's values.
    pub(super) fn start_pour_edit(&mut self, target: EditTarget, cx: &mut Context<Self>) {
        let EditTarget::Pour { zone, field } = target else {
            return;
        };
        let Some(zone) = self
            .board_ref()
            .and_then(|board| board.zones.iter().find(|z| z.id == zone))
        else {
            return;
        };
        let text = match field {
            PourField::Net => zone.net.clone(),
            PourField::Priority => zone.priority.map(|p| p.to_string()).unwrap_or_default(),
            PourField::Gap => zone.gap.map(super::net_edit::number).unwrap_or_default(),
            PourField::Spoke => zone.spoke.map(super::net_edit::number).unwrap_or_default(),
            PourField::Neck => zone.neck.map(super::net_edit::number).unwrap_or_default(),
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// Write a typed pour value back; empty puts a value back to what the
    /// rules give. Returns whether anything changed.
    pub(crate) fn commit_pour_field(&mut self, zone: Uuid, field: PourField, text: &str) -> bool {
        let Some(board) = self.board_mut() else {
            return false;
        };
        let Some(zone) = board.zones.iter_mut().find(|z| z.id == zone) else {
            return false;
        };
        let before = zone.clone();
        match field {
            PourField::Net if !text.is_empty() => zone.net = text.to_string(),
            PourField::Net => {}
            PourField::Priority if text.is_empty() => zone.priority = None,
            PourField::Priority => {
                if let Ok(p) = text.parse::<i32>() {
                    zone.priority = Some(p);
                }
            }
            PourField::Gap => {
                if let Some(value) = parse_amount(text, "mm") {
                    zone.gap = value;
                }
            }
            PourField::Spoke => {
                if let Some(value) = parse_amount(text, "mm") {
                    zone.spoke = value;
                }
            }
            PourField::Neck => {
                if let Some(value) = parse_amount(text, "mm") {
                    zone.neck = value;
                }
            }
        }
        *zone != before
    }
}
