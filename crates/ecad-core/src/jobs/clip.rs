//! Parts copied from a sheet, as text for the system's clipboard, so they
//! can be pasted in another drawing, another window or another eCad.
//!
//! The text is a drawing in its text form (`document.rs`), holding only the
//! parts copied and the footprints they use, so anything that reads a
//! drawing reads it, older ones included. It also says which drawing it's
//! from (`FROM`): pasted there, parts keep their references as they are;
//! in any other, a reference already taken is changed for a free one.
//!
//! The app's copy and paste are `sheet_view/clipboard.rs`.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use anyhow::Result;
use uuid::Uuid;

use crate::board::Footprint;
use crate::document::{read_drawing, write_drawing_text, FORMAT_DRAWING};
use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Page, Part, PartInfo};
use crate::primitive::{Extent, Transform};

/// Where the text keeps which drawing it's from, among the drawing's fields.
const FROM: &str = "copiedFrom";

/// A part's reference: its prefix in capitals, and its number.
type Reference = (String, i32);

/// What was copied.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub parts: Vec<Part>,
    pub footprints: BTreeMap<String, Footprint>,
    /// The drawing it's from, as whoever copied it calls it.
    pub from: Option<Uuid>,
}

/// What pasting did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    /// The new parts.
    pub ids: HashSet<Uuid>,
    /// References that were taken, and what they are now.
    pub renumbered: Vec<(String, String)>,
    /// Footprints the drawing had none of, which came with the parts.
    pub footprints: Vec<String>,
    /// Footprints the drawing has its own, different, copy of: it keeps it.
    pub differ: Vec<String>,
}

/// Whether `text` looks like something copied from a sheet, without reading
/// it all.
pub fn is_clip(text: &str) -> bool {
    let head: String = text.trim_start().chars().take(80).collect();
    head.starts_with('{') && head.contains(&format!("\"{FORMAT_DRAWING}\""))
}

impl Clip {
    /// The parts of `page` in `selected`, with the footprints they use, each
    /// from `found` or else the drawing's own copy.
    pub fn of(
        drawing: &Drawing,
        page: usize,
        selected: &HashSet<Uuid>,
        found: impl Fn(&str) -> Option<Footprint>,
        from: Uuid,
    ) -> Clip {
        let parts: Vec<Part> = drawing
            .pages
            .get(page)
            .into_iter()
            .flat_map(|page| &page.parts)
            .filter(|part| selected.contains(&part.id))
            .cloned()
            .collect();
        let mut names = BTreeSet::new();
        for part in &parts {
            each_info(part, &mut |info| {
                names.insert(info.footprint.trim().to_string());
            });
        }
        let footprints = names
            .into_iter()
            .filter_map(|name| {
                let footprint = found(&name).or_else(|| drawing.footprints.get(&name).cloned())?;
                Some((name, footprint))
            })
            .collect();
        Clip {
            parts,
            footprints,
            from: Some(from),
        }
    }

    pub fn to_text(&self) -> Result<String> {
        let mut page = Page::new("");
        page.parts = self.parts.clone();
        let mut drawing = Drawing {
            pages: vec![page],
            footprints: self.footprints.clone(),
            ..Drawing::default()
        };
        if let Some(from) = self.from {
            drawing.extra.insert(FROM.into(), from.to_string().into());
        }
        Ok(String::from_utf8(write_drawing_text(&drawing)?)?)
    }

    /// What `text` ([`is_clip`]) holds: its first sheet's parts.
    pub fn read(text: &str) -> Result<Clip> {
        let mut drawing = read_drawing(text.trim().as_bytes())?;
        let from = drawing.extra.get(FROM).and_then(|from| from.as_str());
        let from = from.and_then(|from| Uuid::parse_str(from).ok());
        let page = drawing.pages.first_mut();
        Ok(Clip {
            parts: page
                .map(|page| std::mem::take(&mut page.parts))
                .unwrap_or_default(),
            footprints: drawing.footprints,
            from,
        })
    }

    /// The box around all of it.
    pub fn bounds(&self) -> Option<Rect> {
        self.parts
            .iter()
            .map(|part| part.bounds())
            .reduce(|a, b| a.union(b))
    }

    /// Put a copy on `page`, moved by `shift`. `here` is what the drawing is
    /// called now, to tell whether this is from it.
    pub fn paste(mut self, drawing: &mut Drawing, page: usize, shift: Pt, here: Uuid) -> Pasted {
        let mut pasted = Pasted::default();
        if page >= drawing.pages.len() || self.parts.is_empty() {
            return pasted;
        }
        if self.from != Some(here) {
            pasted.renumbered = self.renumber(drawing);
        }
        for (name, footprint) in self.footprints {
            match drawing.footprints.get(&name) {
                None => {
                    pasted.footprints.push(name.clone());
                    drawing.footprints.insert(name, footprint);
                }
                Some(own) if *own != footprint => pasted.differ.push(name),
                Some(_) => {}
            }
        }
        // Together, so units of one part stay so.
        Part::reassign_all_ids(&mut self.parts);
        for part in &mut self.parts {
            part.move_by(shift);
            pasted.ids.insert(part.id);
        }
        drawing.pages[page].parts.extend(self.parts);
        pasted
    }

    /// Change each reference `drawing` has already for the lowest free one.
    /// Parts that shared one (a part's units) still do.
    fn renumber(&mut self, drawing: &Drawing) -> Vec<(String, String)> {
        let mut taken = references(drawing.pages.iter().flat_map(|page| &page.parts));
        let copied = references(&self.parts);
        let clash: Vec<Reference> = copied.intersection(&taken).cloned().collect();
        taken.extend(copied);
        let mut changes = BTreeMap::new();
        for (prefix, was) in clash {
            let free = (1..)
                .map(|n| (prefix.clone(), n))
                .find(|reference| !taken.contains(reference));
            if let Some(free) = free {
                taken.insert(free.clone());
                changes.insert((prefix, was), free.1);
            }
        }
        for part in &mut self.parts {
            change_references(part, &changes);
        }
        changes
            .into_iter()
            .map(|((prefix, was), now)| (format!("{prefix}{was}"), format!("{prefix}{now}")))
            .collect()
    }
}

/// `f` on the details of `part`, and of what it's grouped or exploded from.
fn each_info(part: &Part, f: &mut impl FnMut(&PartInfo)) {
    let exploded = part.exploded_from.as_ref();
    let exploded = exploded.and_then(|from| from.info.as_ref());
    part.info.iter().chain(exploded).for_each(&mut *f);
    for member in &part.grouped_from {
        each_info(member, f);
    }
}

fn reference(info: &PartInfo) -> Option<Reference> {
    Some((info.prefix.to_uppercase(), info.index?))
}

fn references<'a>(parts: impl IntoIterator<Item = &'a Part>) -> BTreeSet<Reference> {
    let mut found = BTreeSet::new();
    for part in parts {
        each_info(part, &mut |info| found.extend(reference(info)));
    }
    found
}

fn change_references(part: &mut Part, changes: &BTreeMap<Reference, i32>) {
    let exploded = part.exploded_from.as_mut();
    let exploded = exploded.and_then(|from| from.info.as_mut());
    let mut changed = false;
    for info in part.info.iter_mut().chain(exploded) {
        if let Some(now) = reference(info).and_then(|was| changes.get(&was)) {
            info.index = Some(*now);
            changed = true;
        }
    }
    if changed {
        part.sync_labels();
    }
    for member in &mut part.grouped_from {
        change_references(member, changes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Primitive, PrimitiveKind, Unit};

    fn part(prefix: &str, index: i32, footprint: &str) -> Part {
        let pin = Primitive::new(
            PrimitiveKind::Pin,
            vec![Pt::new(10.0, 10.0), Pt::new(15.0, 10.0)],
        );
        let info = PartInfo {
            prefix: prefix.into(),
            index: Some(index),
            footprint: footprint.into(),
            ..PartInfo::default()
        };
        Part::new(vec![pin], Some(info))
    }

    fn drawing(parts: Vec<Part>) -> Drawing {
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = parts;
        drawing
    }

    fn named(name: &str) -> Footprint {
        Footprint {
            name: name.into(),
            ..Footprint::default()
        }
    }

    /// All of `drawing`, copied, and read back from its text.
    fn copied(drawing: &Drawing, from: Uuid) -> Clip {
        let all = drawing.pages[0].parts.iter().map(|part| part.id).collect();
        let text = Clip::of(drawing, 0, &all, |_| None, from)
            .to_text()
            .unwrap();
        assert!(is_clip(&text));
        Clip::read(&text).unwrap()
    }

    fn numbers(drawing: &Drawing) -> Vec<(String, i32)> {
        let infos = drawing.pages[0].parts.iter().flat_map(|part| &part.info);
        infos.flat_map(reference).collect()
    }

    #[test]
    fn other_text_is_not_a_clip() {
        assert!(!is_clip("1\tVCC\tpower"));
        assert!(!is_clip("{\"format\": \"other\"}"));
        assert!(Clip::read("{\"format\": \"ecad.drawing\", nonsense").is_err());
    }

    #[test]
    fn only_what_is_selected_is_copied() {
        let from = drawing(vec![part("R", 1, "R0603"), part("C", 1, "C0402")]);
        let one = HashSet::from([from.pages[0].parts[0].id]);
        let clip = Clip::of(&from, 0, &one, |name| Some(named(name)), Uuid::new_v4());
        assert_eq!(clip.parts, from.pages[0].parts[..1]);
        assert_eq!(clip.footprints.into_keys().collect::<Vec<_>>(), ["R0603"]);
    }

    #[test]
    fn in_another_drawing_taken_references_are_changed() {
        let from = drawing(vec![part("R", 1, ""), part("R", 2, ""), part("C", 7, "")]);
        let mut to = drawing(vec![part("r", 1, ""), part("R", 3, "")]);
        let shift = Pt::new(5.0, 0.0);
        let clip = copied(&from, Uuid::new_v4());
        let pasted = clip.paste(&mut to, 0, shift, Uuid::new_v4());
        // R2 is free, so it's kept, and R1 passes it and R3 by.
        assert_eq!(pasted.renumbered, [("R1".to_string(), "R4".to_string())]);
        let now: Vec<i32> = numbers(&to).into_iter().map(|(_, n)| n).collect();
        assert_eq!(now, [1, 3, 4, 2, 7]);
        assert_eq!(pasted.ids.len(), 3);
        let new = &to.pages[0].parts[2];
        assert!(pasted.ids.contains(&new.id) && new.id != from.pages[0].parts[0].id);
        assert_eq!(new.items[0].points[0], Pt::new(15.0, 10.0));
    }

    #[test]
    fn in_the_same_drawing_references_are_kept() {
        let here = Uuid::new_v4();
        let mut own = drawing(vec![part("R", 1, "")]);
        let pasted = copied(&own, here).paste(&mut own, 0, Pt::ORIGIN, here);
        assert!(pasted.renumbered.is_empty());
        assert_eq!(numbers(&own), [("R".to_string(), 1), ("R".to_string(), 1)]);
    }

    #[test]
    fn units_of_a_part_stay_together() {
        let group = Uuid::new_v4();
        let unit = |number| {
            let mut part = part("U", 1, "");
            part.unit = Some(Unit {
                group,
                number,
                count: 2,
                name: String::new(),
            });
            part
        };
        let from = drawing(vec![unit(1), unit(2)]);
        let mut to = drawing(vec![part("U", 1, "")]);
        copied(&from, Uuid::new_v4()).paste(&mut to, 0, Pt::ORIGIN, Uuid::new_v4());
        let new = &to.pages[0].parts[1..];
        let groups: Vec<_> = new.iter().flat_map(|p| &p.unit).map(|u| u.group).collect();
        assert!(groups[0] == groups[1] && groups[0] != group);
        assert_eq!(
            numbers(&to)[1..],
            [("U".to_string(), 2), ("U".to_string(), 2)]
        );
    }

    #[test]
    fn footprints_come_too_but_never_replace_the_drawings_own() {
        let mut from = drawing(vec![part("U", 1, "Mine"), part("U", 2, "Both")]);
        let other = Footprint {
            description: "theirs".into(),
            ..named("Both")
        };
        from.footprints = [("Mine".into(), named("Mine")), ("Both".into(), other)].into();
        let mut to = drawing(Vec::new());
        to.footprints = [("Both".into(), named("Both"))].into();
        let pasted = copied(&from, Uuid::new_v4()).paste(&mut to, 0, Pt::ORIGIN, Uuid::new_v4());
        assert_eq!(pasted.footprints, ["Mine"]);
        assert_eq!(pasted.differ, ["Both"]);
        assert_eq!(to.footprints["Mine"], named("Mine"));
        assert_eq!(to.footprints["Both"], named("Both"));
    }
}
