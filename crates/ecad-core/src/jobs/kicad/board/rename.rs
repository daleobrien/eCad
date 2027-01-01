//! Naming a board's footprints after the board, so saving them into the
//! library (the app's import, K4) never overwrites the user's own.

use std::collections::HashMap;

use super::BoardImport;

impl BoardImport {
    /// Rename every footprint `<board> <name>`, in the footprints, the
    /// board's placements and the stand-in parts' Footprint fields. Path
    /// separators in the new names become `-`, so each is a plain file name.
    pub fn name_footprints_after(&mut self, board: &str) {
        let renamed: HashMap<String, String> = self
            .footprints
            .keys()
            .map(|old| {
                let new = format!("{board} {old}").replace(['/', '\\', ':'], "-");
                (old.clone(), new)
            })
            .collect();
        self.footprints = std::mem::take(&mut self.footprints)
            .into_iter()
            .map(|(old, mut footprint)| {
                let new = renamed[&old].clone();
                footprint.name = new.clone();
                (new, footprint)
            })
            .collect();
        for page in &mut self.drawing.pages {
            for part in &mut page.parts {
                if let Some(info) = part.info.as_mut() {
                    if let Some(new) = renamed.get(&info.footprint) {
                        info.footprint = new.clone();
                    }
                }
                part.sync_labels();
            }
            if let Some(board) = page.board.as_mut() {
                for placement in &mut board.placements {
                    if let Some(new) = renamed.get(&placement.footprint) {
                        placement.footprint = new.clone();
                    }
                }
            }
        }
    }
}
