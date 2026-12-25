//! Putting imported files in the library, on GPUI's test platform.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};

use super::*;

fn file(dir: &Path, name: &str, text: &str) -> NewFile {
    NewFile {
        path: dir.join(name),
        bytes: text.into(),
    }
}

/// Put `new`, and one that isn't there yet, over a folder with `old`;
/// answer with `answer` if asked. What became of them, and what's there.
fn put(answer: Option<&str>, new: &str, cx: &mut VisualTestContext) -> (Option<Vec<Put>>, String) {
    let dir = std::env::temp_dir().join(format!("ecad_import_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("r.ecadpart");
    std::fs::write(&old, "old").unwrap();
    let files = [file(&dir, "r.ecadpart", new), file(&dir, "c.ecadpart", "c")];
    let place = dir.clone();
    let done = cx.update(|window, cx| {
        window.spawn(cx, async move |cx| put_in_library(&place, &files, cx).await)
    });
    cx.run_until_parked();
    assert_eq!(cx.has_pending_prompt(), answer.is_some());
    if let Some(answer) = answer {
        cx.simulate_prompt_answer(answer);
    }
    let put = cx.foreground_executor().block_test(done);
    let now = std::fs::read_to_string(&old).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    (put, now)
}

#[gpui::test]
fn a_file_in_the_library_is_replaced_only_when_asked(cx: &mut TestAppContext) {
    use Put::*;
    let cx = cx.add_empty_window();
    let (done, now) = put(Some("Replace"), "new", cx);
    assert_eq!((done, &*now), (Some(vec![Written, Written]), "new"));
    let (done, now) = put(Some("Keep What's There"), "new", cx);
    assert_eq!((done, &*now), (Some(vec![Kept, Written]), "old"));
    let (done, now) = put(Some("Cancel"), "new", cx);
    assert_eq!((done, &*now), (None, "old"));
    // The same again: there's nothing to ask.
    let (done, _) = put(None, "old", cx);
    assert_eq!(done, Some(vec![Written, Written]));
}

#[test]
fn a_name_stays_in_its_folder() {
    assert_eq!(plain("../R:0402\\x"), "..-R-0402-x");
}
