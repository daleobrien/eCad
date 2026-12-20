//! A drawing keeps the footprints its board uses (`Drawing::footprints`):
//! its board is whole without the library, its own copy wins over the
//! library's, and a footprint saved to the library replaces its copy.

use ecad_core::board::Footprint;
use ecad_core::document::read_drawing;
use ecad_core::footprints::{for_board, keeps, kept, look_up, replace, used_names};
use ecad_core::BoardCopper;

fn fixture(name: &str) -> ecad_core::Drawing {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    read_drawing(&std::fs::read(path).unwrap()).unwrap()
}

/// A footprint called `name` with `pads` pads.
fn footprint(name: &str, pads: usize) -> Footprint {
    let mut footprint = fixture("drawing-v2-r22.json").footprints["R_0805"].clone();
    footprint.name = name.to_string();
    footprint.pads.truncate(1);
    while footprint.pads.len() < pads {
        let mut pad = footprint.pads[0].clone();
        pad.number = footprint.pads.len() as i32 + 1;
        footprint.pads.push(pad);
    }
    footprint
}

/// A library folder holding `footprints`, removed when dropped.
struct Library(std::path::PathBuf);

impl Library {
    fn new(tag: &str, footprints: &[Footprint]) -> Self {
        let root = std::env::temp_dir().join(format!("ecad-{tag}-{}", std::process::id()));
        let dir = root.join("Footprints");
        std::fs::create_dir_all(&dir).unwrap();
        for footprint in footprints {
            let path = dir.join(format!("{}.ecadfoot", footprint.name));
            ecad_core::document::save_footprint(footprint, path).unwrap();
        }
        Self(root)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn a_drawing_with_its_footprints_has_every_pad_without_a_library() {
    let drawing = fixture("drawing-v2-r22.json");
    let footprints = for_board(&drawing, None);
    assert_eq!(footprints.len(), 1);
    let copper = BoardCopper::new(&drawing, &footprints);
    assert_eq!(copper.pads.len(), 2);
    // One saved before has none of its own, so no pads without a library.
    let older = fixture("drawing-v2-r21.json");
    assert!(for_board(&older, None).is_empty());
}

#[test]
fn the_drawings_own_copy_wins_over_the_librarys() {
    let drawing = fixture("drawing-v2-r22.json");
    let library = Library::new("own-copy", &[footprint("R_0805", 3), footprint("0603", 2)]);
    let found = look_up(&drawing, Some(&library.0), "R_0805").unwrap();
    assert_eq!(found.pads.len(), 2, "the drawing's copy");
    // A name the drawing doesn't keep comes from the library.
    assert_eq!(
        look_up(&drawing, Some(&library.0), "0603")
            .unwrap()
            .pads
            .len(),
        2
    );
    assert_eq!(
        for_board(&drawing, Some(&library.0))["R_0805"].pads.len(),
        2
    );
}

#[test]
fn an_older_drawing_keeps_its_footprints_when_saved() {
    let mut older = fixture("drawing-v2-r21.json");
    // Its board's placement and its board parts' Footprint fields.
    let used: Vec<String> = used_names(&older).into_iter().collect();
    assert_eq!(used, ["0603", "R_0805", "SOIC-8"]);
    let library = Library::new("older", &[footprint("R_0805", 2)]);
    older.footprints = kept(&older, |name| look_up(&older, Some(&library.0), name));
    // Only what the library has can be kept.
    assert_eq!(older.footprints.keys().collect::<Vec<_>>(), ["R_0805"]);
    // Saved and opened again, it needs the library no more.
    let bytes = ecad_core::document::write_drawing(&older).unwrap();
    let opened = read_drawing(&bytes).unwrap();
    assert_eq!(for_board(&opened, None)["R_0805"].pads.len(), 2);
}

#[test]
fn what_was_loaded_is_kept_and_unused_footprints_are_left_out() {
    let mut drawing = fixture("drawing-v2-r22.json");
    drawing
        .footprints
        .insert("Unused".to_string(), footprint("Unused", 1));
    let newer = footprint("R_0805", 4);
    let saved = kept(&drawing, |name| (name == "R_0805").then(|| newer.clone()));
    assert_eq!(saved.keys().collect::<Vec<_>>(), ["R_0805"]);
    assert_eq!(saved["R_0805"].pads.len(), 4, "the loaded one is newer");
    // Nothing loaded: the drawing's own copy stays.
    assert_eq!(kept(&drawing, |_| None)["R_0805"].pads.len(), 2);
}

#[test]
fn a_footprint_saved_to_the_library_replaces_the_drawings_copy() {
    let mut drawing = fixture("drawing-v2-r22.json");
    drawing
        .footprints
        .insert("Passives:R_0805".to_string(), footprint("R_0805", 2));
    assert!(keeps(&drawing, "R_0805") && keeps(&drawing, "r_0805"));
    assert!(!keeps(&drawing, "0603"));
    let notched = footprint("R_0805", 5);
    assert!(replace(&mut drawing, &notched));
    assert_eq!(drawing.footprints["R_0805"].pads.len(), 5);
    assert_eq!(drawing.footprints["Passives:R_0805"].pads.len(), 5);
    // One the drawing doesn't keep changes nothing.
    assert!(!replace(&mut drawing, &footprint("0603", 2)));
    assert_eq!(drawing.footprints.len(), 2);
}
