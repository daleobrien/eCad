//! Changing the board's rules from the Rules card: who makes the board, the
//! drawing's own classes, and values set by hand on nets and classes.

use super::net_edit::{number, parse_amount, ClassPick};
use super::*;
use ecad_core::band::Style;
use ecad_core::net_props::{BaseClass, ClassValue};
use ecad_core::rules::{class_narrow_ends, class_style, guessed_base, Fab, FabLimits};

impl SheetView {
    /// The named nets (and any with properties), in name order: the rows of
    /// the Rules table.
    pub(super) fn rule_nets(&self) -> Vec<(String, BaseClass)> {
        let derived = self.derived();
        let mut nets: Vec<(String, BaseClass)> = derived
            .netlist
            .nets
            .iter()
            .filter(|net| net.is_named || self.drawing.nets.contains_key(&net.name))
            .map(|net| (net.name.clone(), guessed_base(&self.drawing, net)))
            .collect();
        nets.sort_by(|a, b| a.0.cmp(&b.0));
        nets.dedup_by(|a, b| a.0 == b.0);
        nets
    }

    /// Choose who makes the board (one undo). Custom starts from the
    /// minimums in use.
    pub(super) fn set_fab(&mut self, fab: Fab) {
        let Some(board) = self.board_ref() else {
            return;
        };
        if board.fab == fab {
            return;
        }
        let limits = board.limits();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            if fab == Fab::Custom {
                board.fab_limits = limits;
            }
            board.fab = fab;
        }
    }

    /// Add a class of the drawing's own, based on Signal (one undo).
    pub(super) fn add_net_class(&mut self) {
        self.push_undo();
        Arc::make_mut(&mut self.drawing).add_net_class(BaseClass::Signal);
        self.file.mark_dirty();
    }

    /// Remove the drawing's own class `index`; its nets go back to the class
    /// they'd take anyway (one undo).
    pub(super) fn remove_net_class(&mut self, index: usize) {
        let Some(name) = self
            .drawing
            .net_classes
            .get(index)
            .map(|class| class.name.clone())
        else {
            return;
        };
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        drawing.net_classes.remove(index);
        let nets: Vec<String> = drawing.nets.keys().cloned().collect();
        for net in nets {
            let mut props = drawing.net_props(&net);
            if props.class.as_deref() == Some(name.as_str()) {
                props.class = None;
                drawing.set_net_props(&net, props);
            }
        }
        self.file.mark_dirty();
    }

    pub(super) fn set_class_base(&mut self, index: usize, base: BaseClass) {
        if self.drawing.net_classes.get(index).map(|c| c.base) == Some(base) {
            return;
        }
        self.push_undo();
        if let Some(class) = Arc::make_mut(&mut self.drawing).net_classes.get_mut(index) {
            class.base = base;
        }
        self.file.mark_dirty();
    }

    /// Switch class `row` (the built-in ones, then the drawing's own)
    /// to the next of the new router's styles. A built-in class at 45°, or an own
    /// class matching its base, saves nothing.
    pub(super) fn toggle_class_style(&mut self, row: usize) {
        let builtin = BaseClass::ALL.len();
        let Some(name) = self.class_name(row) else {
            return;
        };
        let next = class_style(&self.drawing, &name).next();
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        if let Some(&base) = BaseClass::ALL.get(row) {
            let mut rules = drawing.class_rules.get(&base).copied().unwrap_or_default();
            rules.style = (next != Style::default()).then_some(next);
            drawing.set_class_rules(base, rules);
        } else {
            let base = drawing.net_classes[row - builtin].base;
            let base_style = class_style(drawing, base.name());
            drawing.net_classes[row - builtin].style = (next != base_style).then_some(next);
        }
        self.file.mark_dirty();
    }

    /// Switch whether class `row`'s tracks may be narrow at tight pads. A
    /// built-in class that may, or an own class matching its base, saves
    /// nothing.
    pub(super) fn toggle_class_narrow_ends(&mut self, row: usize) {
        let Some(name) = self.class_name(row) else {
            return;
        };
        let next = !class_narrow_ends(&self.drawing, &name);
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        let (pick, usual) = match BaseClass::ALL.get(row) {
            Some(&base) => (ClassPick::Base(base), true),
            None => {
                let own = row - BaseClass::ALL.len();
                let base = drawing.net_classes[own].base;
                (ClassPick::Own(own), class_narrow_ends(drawing, base.name()))
            }
        };
        drawing.set_class_narrow_ends(pick, (next != usual).then_some(next));
        self.file.mark_dirty();
    }

    /// Start typing a value of the Rules card.
    pub(super) fn start_rule_edit(&mut self, target: EditTarget, cx: &mut Context<Self>) {
        let text = self.rule_value_text(target);
        self.drag = Drag::Idle;
        self.put_down_wire();
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// What a Rules value is typed over: the value set by hand (empty when
    /// worked out), a class's name or numbers, or a fab minimum.
    pub(super) fn rule_value_text(&self, target: EditTarget) -> String {
        let board = self.board_ref().cloned().unwrap_or_default();
        match target {
            EditTarget::RuleNet { row, gap } => self
                .rule_nets()
                .get(row)
                .and_then(|(name, _)| {
                    let props = self.drawing.net_props(name);
                    if gap {
                        props.clearance
                    } else {
                        props.track_width
                    }
                })
                .map(number)
                .unwrap_or_default(),
            EditTarget::RuleClass { row, field } => match row.checked_sub(BaseClass::ALL.len()) {
                // A built-in class's own value (empty while it follows the
                // board's).
                None => {
                    let own = BaseClass::ALL
                        .get(row)
                        .and_then(|base| self.drawing.class_rules.get(base))
                        .copied()
                        .unwrap_or_default();
                    match field {
                        ClassField::Track => own.track_width,
                        ClassField::Gap => own.clearance,
                        ClassField::Name => None,
                    }
                    .map(number)
                    .unwrap_or_default()
                }
                Some(own) => self
                    .drawing
                    .net_classes
                    .get(own)
                    .map(|class| match field {
                        ClassField::Name => class.name.clone(),
                        ClassField::Track => class.track_width.map(number).unwrap_or_default(),
                        ClassField::Gap => class.clearance.map(number).unwrap_or_default(),
                    })
                    .unwrap_or_default(),
            },
            EditTarget::FabLimit(field) => number(field.get(&board.limits())),
            _ => String::new(),
        }
    }

    /// Write a typed Rules value back. Returns whether anything changed.
    pub(crate) fn commit_rule_value(&mut self, target: EditTarget, text: &str) -> bool {
        match target {
            EditTarget::RuleNet { row, gap } => {
                let Some((name, _)) = self.rule_nets().into_iter().nth(row) else {
                    return false;
                };
                let Some(value) = parse_amount(text, "mm") else {
                    return false;
                };
                let mut props = self.drawing.net_props(&name);
                if gap {
                    props.clearance = value;
                } else {
                    props.track_width = value;
                }
                self.file.mark_dirty();
                Arc::make_mut(&mut self.drawing).set_net_props(&name, props)
            }
            EditTarget::RuleClass { row, field } => self.commit_class_value(row, field, text),
            EditTarget::FabLimit(field) => {
                let Some(Some(value)) = parse_amount(text, "mm") else {
                    return false;
                };
                match self.board_mut() {
                    Some(board) if board.fab == Fab::Custom => {
                        let slot = field.slot(&mut board.fab_limits);
                        let changed = (*slot - value).abs() > 1e-9;
                        *slot = value;
                        changed
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Write a class's typed name, width or gap back, by its row in the
    /// table: the built-in ones, then the drawing's own.
    pub(super) fn commit_class_value(&mut self, row: usize, field: ClassField, text: &str) -> bool {
        let own = row.checked_sub(BaseClass::ALL.len());
        let value = match field {
            ClassField::Name => return own.is_some_and(|own| self.rename_class(own, text.trim())),
            ClassField::Track => ClassValue::TrackWidth,
            ClassField::Gap => ClassValue::Clearance,
        };
        let pick = match own {
            Some(own) => ClassPick::Own(own),
            None => ClassPick::Base(BaseClass::ALL[row]),
        };
        // Empty follows the board's, or the base class's, again.
        let Some(to) = parse_amount(text, "mm") else {
            return false;
        };
        Arc::make_mut(&mut self.drawing).set_class_value(pick, value, to)
    }

    /// Rename the drawing's own class `own`; its nets keep it under the new
    /// name.
    fn rename_class(&mut self, own: usize, name: &str) -> bool {
        let Some(old) = self.drawing.net_classes.get(own).map(|c| c.name.clone()) else {
            return false;
        };
        let drawing = Arc::make_mut(&mut self.drawing);
        let taken = drawing.net_class(name).is_some_and(|c| c.name != old);
        if name.is_empty() || taken || BaseClass::named(name).is_some() || name == old {
            return false;
        }
        let nets: Vec<String> = drawing.nets.keys().cloned().collect();
        for net in nets {
            let mut props = drawing.net_props(&net);
            if props.class.as_deref() == Some(old.as_str()) {
                props.class = Some(name.to_string());
                drawing.set_net_props(&net, props);
            }
        }
        drawing.net_classes[own].name = name.to_string();
        true
    }
}

impl FabField {
    pub(super) const ALL: [FabField; 12] = [
        FabField::Track,
        FabField::Gap,
        FabField::Drill,
        FabField::ViaDiameter,
        FabField::Ring,
        FabField::HoleGap,
        FabField::PadGap,
        FabField::ViaGap,
        FabField::HoleTrack,
        FabField::BareHole,
        FabField::PlatedHole,
        FabField::Edge,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            FabField::Track => "Narrowest track",
            FabField::Gap => "Least gap",
            FabField::Drill => "Smallest hole",
            FabField::ViaDiameter => "Smallest via",
            FabField::Ring => "Least ring",
            FabField::HoleGap => "Hole to hole",
            FabField::PadGap => "Pad to pad",
            FabField::ViaGap => "Via to track",
            FabField::HoleTrack => "Plated hole to track",
            FabField::BareHole => "Bare hole to copper",
            FabField::PlatedHole => "Hole edge to copper",
            FabField::Edge => "Copper to edge",
        }
    }

    pub(super) fn get(self, limits: &FabLimits) -> f64 {
        let mut copy = *limits;
        *self.slot(&mut copy)
    }

    pub(super) fn slot(self, limits: &mut FabLimits) -> &mut f64 {
        match self {
            FabField::Track => &mut limits.track,
            FabField::Gap => &mut limits.gap,
            FabField::Drill => &mut limits.drill,
            FabField::ViaDiameter => &mut limits.via_diameter,
            FabField::Ring => &mut limits.ring,
            FabField::HoleGap => &mut limits.hole_gap,
            FabField::PadGap => &mut limits.pad_gap,
            FabField::ViaGap => &mut limits.via_gap,
            FabField::HoleTrack => &mut limits.hole_track,
            FabField::BareHole => limits.bare_hole.get_or_insert(limits.hole_track),
            FabField::PlatedHole => limits.plated_hole.get_or_insert(0.0),
            FabField::Edge => &mut limits.edge,
        }
    }
}
