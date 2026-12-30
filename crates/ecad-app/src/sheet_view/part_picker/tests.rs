// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use gpui::TestAppContext;

use super::*;

const OLD: &str = "Boards/Seeed XIAO/XIAO-nRF54L15-SMD.ecadpart";
const NEW: &str = "Boards/Seeed XIAO/XIAO-nRF54LM20A-SMD.ecadpart";

#[gpui::test]
fn a_part_is_changed_in_one_undo_step_and_the_sidebar_put_back(cx: &mut TestAppContext) {
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Library");
    let definition = ecad_core::document::load_part(library.join(OLD)).unwrap();
    let link = LibraryLink::new(OLD, Pt::new(100.0, 250.0));
    let items = definition.items.iter().map(|i| link.apply(i)).collect();
    let mut part = Part::new(items, definition.info.clone());
    part.link = Some(link);
    let info = part.info.as_mut().unwrap();
    info.index = Some(1);
    info.swaps = vec![vec![1, 17]];
    let id = part.id;
    let drawing = Drawing {
        pages: vec![Page {
            parts: vec![part],
            ..Page::new("1")
        }],
        ..Drawing::default()
    };
    let view = cx.new(|cx| SheetView::new(drawing.clone(), "xiao".into(), None, cx));
    view.update(cx, |view, cx| {
        let entry = |rel: &str| LibraryEntry {
            rel: rel.into(),
            path: library.join(rel),
        };
        view.ensure_library();
        view.library.entries = Some(vec![entry(OLD), entry(NEW)]);
        view.library.tab = LibraryTab::Footprints;

        // Esc leaves it be, and Enter on the part it is does nothing.
        view.start_part_choice(id, cx);
        assert_eq!(view.library.tab, LibraryTab::Parts);
        assert_eq!(view.library_to_save().1, LibraryTab::Footprints);
        view.part_choice_key("enter", cx);
        assert!(view.library.part_choice.is_some());
        view.part_choice_key("escape", cx);
        assert!(view.library.part_choice.is_none());
        assert_eq!(view.library.tab, LibraryTab::Footprints);
        assert_eq!(*view.drawing, drawing);

        view.start_part_choice(id, cx);
        view.part_choice_key("down", cx);
        assert_eq!(*view.drawing, drawing);
        view.part_choice_key("enter", cx);
        assert_eq!(view.library.tab, LibraryTab::Footprints);
        let info = view.drawing.pages[0].parts[0].info.clone().unwrap();
        assert_eq!(info.reference(), "U1");
        assert_eq!(info.footprint, "XIAO-nRF54LM20A-SMD");
        assert_eq!(info.swaps, [vec![1, 15]]);

        view.undo();
        assert_eq!(*view.drawing, drawing);
        assert!(view.history.undo.is_empty());

        // One that has moved to another folder is found by its name.
        let moved = Arc::make_mut(&mut view.drawing);
        moved.pages[0].parts[0].link.as_mut().unwrap().path =
            "ICs/XIAO-nRF54L15-SMD.ecadpart".into();
        view.start_part_choice(id, cx);
        let choice = view.library.part_choice.as_ref().unwrap();
        let picked = choice.picked.as_ref().unwrap();
        assert_eq!(picked.rel, OLD);
        assert!(matches!(&picked.would, Some(Ok(c)) if c.lost.is_empty()));
    });
}

#[test]
fn what_would_be_lost_is_said() {
    let lost = |pin: &str, wired| Lost {
        pin: pin.into(),
        wired,
        swaps: true,
    };
    let changed = Changed {
        pins: 3,
        matched: 1,
        lost: vec![lost("20 D16", true), lost("21 D17", false)],
        ..Changed::default()
    };
    let (facts, faults) = said(&changed);
    assert_eq!(facts, ["1 of 3 pins match"]);
    assert_eq!(
        faults,
        [
            "Wired pins it doesn't have, left unconnected: 20 D16",
            "Pins it doesn't have, out of their swap sets: 21 D17"
        ]
    );
}
