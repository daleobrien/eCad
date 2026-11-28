//! Adding, naming, removing and reordering the drawing's sheets, the way a
//! spreadsheet's sheet tabs work. Every name is unique and none is empty, so
//! a sheet can be found by its name.

use super::*;

impl Drawing {
    /// The first free name of the form "Sheet 2", counting on from the number
    /// of sheets.
    pub fn new_page_name(&self) -> String {
        (self.pages.len() + 1..)
            .map(|n| format!("Sheet {n}"))
            .find(|name| !self.has_page_named(name, None))
            .unwrap_or_default()
    }

    /// Add an empty sheet just after sheet `after` (at the end if `after` is
    /// past it), with a fresh name. Returns its index.
    pub fn insert_page(&mut self, after: usize) -> usize {
        let index = (after + 1).min(self.pages.len());
        let name = self.new_page_name();
        self.pages.insert(index, Page::new(name));
        index
    }

    /// Rename sheet `index` to `name` (trimmed). Refused, returning false, if
    /// the name is empty, taken by another sheet, or the same as before.
    pub fn rename_page(&mut self, index: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.has_page_named(name, Some(index)) {
            return false;
        }
        match self.pages.get_mut(index) {
            Some(page) if page.name != name => {
                page.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    /// Remove sheet `index`; the last sheet always stays. Returns whether it
    /// was removed.
    pub fn remove_page(&mut self, index: usize) -> bool {
        if self.pages.len() <= 1 || index >= self.pages.len() {
            return false;
        }
        self.pages.remove(index);
        true
    }

    /// Move sheet `from` to position `to`. Returns whether anything moved.
    pub fn move_page(&mut self, from: usize, to: usize) -> bool {
        if from >= self.pages.len() || to >= self.pages.len() || from == to {
            return false;
        }
        let page = self.pages.remove(from);
        self.pages.insert(to, page);
        true
    }

    /// Whether a sheet other than `except` is called `name` (ignoring case,
    /// as two tabs differing only in case would be confusing).
    fn has_page_named(&self, name: &str, except: Option<usize>) -> bool {
        self.pages
            .iter()
            .enumerate()
            .any(|(i, page)| Some(i) != except && page.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(drawing: &Drawing) -> Vec<&str> {
        drawing.pages.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn new_sheets_go_after_the_current_one_with_a_free_name() {
        let mut drawing = Drawing::new_drawing();
        assert_eq!(drawing.insert_page(0), 1);
        assert_eq!(drawing.insert_page(0), 1);
        assert_eq!(names(&drawing), ["Sheet 1", "Sheet 3", "Sheet 2"]);
        assert!(drawing.rename_page(1, "Sheet 4"));
        assert_eq!(drawing.insert_page(99), 3);
        assert_eq!(drawing.pages[3].name, "Sheet 5");
    }

    #[test]
    fn names_are_trimmed_unique_and_never_empty() {
        let mut drawing = Drawing::new_drawing();
        drawing.insert_page(0);
        assert!(drawing.rename_page(1, "  Power  "));
        assert_eq!(drawing.pages[1].name, "Power");
        assert!(!drawing.rename_page(0, "power"));
        assert!(!drawing.rename_page(0, "   "));
        assert!(!drawing.rename_page(1, "Power"));
        assert!(!drawing.rename_page(7, "Elsewhere"));
    }

    #[test]
    fn the_last_sheet_stays_and_sheets_can_be_reordered() {
        let mut drawing = Drawing::new_drawing();
        assert!(!drawing.remove_page(0));
        drawing.insert_page(0);
        drawing.insert_page(1);
        assert!(drawing.move_page(0, 2));
        assert_eq!(names(&drawing), ["Sheet 2", "Sheet 3", "Sheet 1"]);
        assert!(!drawing.move_page(1, 1) && !drawing.move_page(0, 5));
        assert!(drawing.remove_page(1));
        assert_eq!(names(&drawing), ["Sheet 2", "Sheet 1"]);
    }

    #[test]
    fn a_label_on_a_new_sheet_makes_its_net_off_page() {
        let mut drawing = Drawing::new_drawing();
        let label = |name: &str| {
            let mut p = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
            p.text = name.to_string();
            Part::new(vec![p], None)
        };
        drawing.pages[0].parts.push(label("SDA"));
        assert!(drawing.off_page_nets().is_empty());
        let second = drawing.insert_page(0);
        drawing.pages[second].parts.push(label("SDA"));
        assert!(drawing.off_page_nets().contains("SDA"));
    }
}
