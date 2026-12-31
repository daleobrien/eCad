//! How the toolbar items are arranged.
//!
//! A layout is a list of [`Slot`]s. Items next to each other are drawn as one
//! rounded group, a [`Slot::Space`] starts a new group, and a
//! [`Slot::FlexibleSpace`] pushes what follows to the right-hand end. The
//! defaults follow the Swift app. A layout can be saved as text, one slot per
//! line, in `toolbar-<context>.txt` in the
//! [state folder](crate::paths::state_dir); a missing or unreadable file means
//! the default.

use ecad_core::PrimitiveKind;

use super::item::{ToolbarContext, ToolbarItem, DRAFT_SHAPES};
use ecad_core::draft::PadKind;

const SPACE: &str = "space";
const FLEXIBLE_SPACE: &str = "flexible-space";

/// One position in a toolbar layout.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Item(ToolbarItem),
    Space,
    FlexibleSpace,
}

/// A run of the toolbar, as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
    /// Items drawn together.
    Group(Vec<ToolbarItem>),
    /// A gap between groups.
    Gap,
    /// Space that grows to fill the row.
    Flexible,
}

/// The arrangement of one toolbar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) slots: Vec<Slot>,
}

impl Layout {
    /// The layout to show for `context`: the saved one if there is one, else
    /// the default.
    pub(crate) fn load(context: ToolbarContext) -> Layout {
        crate::paths::state_dir()
            .map(|dir| dir.join(format!("toolbar-{}.txt", context.name())))
            .and_then(|file| ecad_core::disk::read_to_string(file).ok())
            .map(|text| Layout::parse(&text, context))
            .unwrap_or_else(|| Layout::default_for(context))
    }

    /// The Swift app's default arrangement.
    pub(crate) fn default_for(context: ToolbarContext) -> Layout {
        use ToolbarItem::*;
        let mut slots = vec![Slot::Item(ToggleLibrary), Slot::Space];
        match context {
            ToolbarContext::Schematic => {
                slots.extend(PrimitiveKind::ALL.map(|kind| Slot::Item(Place(kind))));
                slots.push(Slot::Item(NoConnect));
                slots.push(Slot::Space);
                slots.extend([Rotate, Flip, Fill, Group, Explode, SavePart].map(Slot::Item));
                slots.push(Slot::Space);
                slots.extend([LineWidth, LineStyle, Colour].map(Slot::Item));
            }
            ToolbarContext::Pcb => {
                slots.extend([Route, Via, Pour, BoardText].map(Slot::Item));
                slots.push(Slot::Space);
                // Which side is worked on, and which is looked at.
                slots.extend([Layer, ViewFromBelow].map(Slot::Item));
                slots.push(Slot::Space);
                slots.extend(
                    [
                        DraftPad(PadKind::Smd),
                        DraftPad(PadKind::ThroughHole),
                        DraftPad(PadKind::Hole),
                        DraftGrid,
                    ]
                    .map(Slot::Item),
                );
                slots.extend(DRAFT_SHAPES.map(|kind| Slot::Item(DraftShape(kind))));
                slots.push(Slot::Item(SaveFootprint));
                slots.push(Slot::Space);
                slots.extend([Rotate, OtherSide, DeleteCopper].map(Slot::Item));
            }
        }
        slots.push(Slot::Space);
        slots.push(Slot::Item(Check));
        slots.push(Slot::FlexibleSpace);
        slots.extend([ZoomOut, ZoomIn, ZoomToFit].map(Slot::Item));
        slots.push(Slot::Space);
        slots.push(Slot::Item(ToggleInspector));
        Layout { slots }
    }

    /// Read a saved layout: one item id, `space` or `flexible-space` per line.
    /// Unknown names, items that don't belong in `context` and repeated items
    /// are skipped; a layout with no items at all falls back to the default.
    pub(crate) fn parse(text: &str, context: ToolbarContext) -> Layout {
        let mut slots = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let slot = match line {
                SPACE => Slot::Space,
                FLEXIBLE_SPACE => Slot::FlexibleSpace,
                id => match ToolbarItem::from_id(id) {
                    Some(item) if item.fits(context) => Slot::Item(item),
                    _ => continue,
                },
            };
            if matches!(slot, Slot::Item(_)) && slots.contains(&slot) {
                continue;
            }
            slots.push(slot);
        }
        if slots.iter().any(|slot| matches!(slot, Slot::Item(_))) {
            Layout { slots }
        } else {
            Layout::default_for(context)
        }
    }

    /// The layout as drawn: groups of neighbouring items and the gaps between
    /// them. Repeated or leading and trailing gaps are dropped.
    pub(crate) fn segments(&self) -> Vec<Segment> {
        let mut out: Vec<Segment> = Vec::new();
        for slot in &self.slots {
            match slot {
                Slot::Item(item) => match out.last_mut() {
                    Some(Segment::Group(items)) => items.push(*item),
                    _ => out.push(Segment::Group(vec![*item])),
                },
                Slot::Space => {
                    if matches!(out.last(), Some(Segment::Group(_))) {
                        out.push(Segment::Gap);
                    }
                }
                Slot::FlexibleSpace => {
                    if matches!(out.last(), Some(Segment::Gap)) {
                        out.pop();
                    }
                    if !matches!(out.last(), Some(Segment::Flexible)) {
                        out.push(Segment::Flexible);
                    }
                }
            }
        }
        while matches!(out.last(), Some(Segment::Gap)) {
            out.pop();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(layout: &Layout) -> Vec<ToolbarItem> {
        layout
            .slots
            .iter()
            .filter_map(|slot| match slot {
                Slot::Item(item) => Some(*item),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_default_schematic_toolbar_matches_the_swift_app() {
        let layout = Layout::default_for(ToolbarContext::Schematic);
        let items = items(&layout);
        assert_eq!(items.first(), Some(&ToolbarItem::ToggleLibrary));
        assert_eq!(items.last(), Some(&ToolbarItem::ToggleInspector));
        assert!(items.contains(&ToolbarItem::Place(PrimitiveKind::Wire)));
        assert!(items.contains(&ToolbarItem::Colour));
        assert!(items.contains(&ToolbarItem::NoConnect));
        assert!(!items.contains(&ToolbarItem::Route));
    }

    #[test]
    fn both_toolbars_check_connections_in_a_group_of_its_own() {
        for context in [ToolbarContext::Schematic, ToolbarContext::Pcb] {
            let segments = Layout::default_for(context).segments();
            assert!(
                segments.contains(&Segment::Group(vec![ToolbarItem::Check])),
                "{context:?}: {segments:?}"
            );
        }
    }

    #[test]
    fn default_layouts_only_hold_items_that_fit() {
        for context in [ToolbarContext::Schematic, ToolbarContext::Pcb] {
            for item in items(&Layout::default_for(context)) {
                assert!(item.fits(context), "{item:?} in {context:?}");
            }
        }
    }

    #[test]
    fn segments_group_neighbours_and_split_at_spaces() {
        let layout = Layout::default_for(ToolbarContext::Pcb);
        let segments = layout.segments();
        assert_eq!(
            segments[0],
            Segment::Group(vec![ToolbarItem::ToggleLibrary])
        );
        assert_eq!(segments[1], Segment::Gap);
        assert_eq!(
            segments[2],
            Segment::Group(vec![
                ToolbarItem::Route,
                ToolbarItem::Via,
                ToolbarItem::Pour,
                ToolbarItem::BoardText
            ])
        );
        assert_eq!(
            segments[4],
            Segment::Group(vec![ToolbarItem::Layer, ToolbarItem::ViewFromBelow])
        );
        assert!(segments.contains(&Segment::Flexible));
        assert_eq!(
            segments.last(),
            Some(&Segment::Group(vec![ToolbarItem::ToggleInspector]))
        );
    }

    #[test]
    fn stray_spaces_collapse() {
        let layout = Layout {
            slots: vec![
                Slot::Space,
                Slot::Item(ToolbarItem::ZoomIn),
                Slot::Space,
                Slot::Space,
                Slot::FlexibleSpace,
                Slot::FlexibleSpace,
                Slot::Item(ToolbarItem::ZoomOut),
                Slot::Space,
            ],
        };
        assert_eq!(
            layout.segments(),
            vec![
                Segment::Group(vec![ToolbarItem::ZoomIn]),
                Segment::Flexible,
                Segment::Group(vec![ToolbarItem::ZoomOut]),
            ]
        );
    }

    #[test]
    fn parsing_skips_unknown_misplaced_and_repeated_items() {
        let text = "zoom-in\n\nteleport\nroute\nspace\nzoom-in\nplace-line\n";
        let layout = Layout::parse(text, ToolbarContext::Schematic);
        assert_eq!(
            layout.slots,
            vec![
                Slot::Item(ToolbarItem::ZoomIn),
                Slot::Space,
                Slot::Item(ToolbarItem::Place(PrimitiveKind::Line)),
            ]
        );
    }

    #[test]
    fn an_empty_saved_layout_means_the_default() {
        assert_eq!(
            Layout::parse("space\n", ToolbarContext::Pcb),
            Layout::default_for(ToolbarContext::Pcb)
        );
    }
}
