//! A part's **Datasheet** card: what its datasheet says matters around it
//! (`ecad_core::knowledge`), one fact a row with Remove, and a box to type
//! or paste more, a line each ("100nF on VDD | Table 8.1"). Design Check
//! holds the schematic to them.

use super::cards::{card, fold_heading, summary};
use super::segmented::action_button_at;
use super::*;
use ecad_core::knowledge;

const QUIET: u32 = palette::TEXT_QUIET;

/// Why a line of the facts last added couldn't be read, if any couldn't.
#[derive(Default)]
pub(crate) struct FactsNote(Option<String>);

impl SheetView {
    /// The Datasheet card for `part` (any of its units).
    pub(crate) fn knowledge_card(
        &self,
        part: &Part,
        info: &PartInfo,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = part.id;
        let headline = match info.facts.len() {
            0 => "Nothing yet".to_string(),
            1 => "1 fact".to_string(),
            n => format!("{n} facts"),
        };
        let mut card = card().child(fold_heading(
            "knows-heading",
            self.open.knows,
            "Datasheet",
            Some(summary(headline)),
            None,
            cx,
            |this| this.open.knows = !this.open.knows,
        ));
        if !self.open.knows {
            return card;
        }
        let quiet = |text: String| div().text_sm().text_color(rgb(QUIET)).child(text);
        let pins = self.pin_names(ecad_core::units::group_id(part), part);
        for (index, fact) in info.facts.iter().enumerate() {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_sm()
                            .child(fact.describe(&pins)),
                    )
                    .child(action_button_at(
                        cx,
                        "fact-remove",
                        index,
                        "Remove",
                        false,
                        move |this, cx| this.remove_fact(id, index, cx),
                    )),
            );
        }
        let target = EditTarget::Facts { part: id };
        card = card.child(self.edit_box(
            "facts-add",
            target,
            "Type or paste a line…".into(),
            cx,
            move |this, cx| this.start_facts_edit(id, cx),
        ));
        let note = self.facts_note.0.clone().unwrap_or_else(|| {
            "One a line: \"100nF on VDD within 2mm\", \"pull-up 10k on RESET\", \
             \"max 3.6V on PA0\", \"supply 1.8..3.6V on VDD\"; the datasheet line after |."
                .into()
        });
        card.child(quiet(note))
    }

    fn start_facts_edit(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.schematic.end_drag();
        self.hand.put_down_wire();
        self.typing
            .begin(EditTarget::Facts { part }, TextEdit::new(String::new()));
        cx.notify();
    }

    /// Add the facts typed or pasted for part `part`, each line one, to
    /// every unit; say which lines couldn't be read. Returns whether any
    /// were added.
    pub(crate) fn commit_facts(&mut self, part: Uuid, text: &str) -> bool {
        let Some(found) = self
            .drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .find(|p| p.id == part)
        else {
            return false;
        };
        let pins = self.pin_names(ecad_core::units::group_id(found), found);
        let (facts, wrong) = knowledge::parse_lines(text, &pins);
        self.facts_note.0 = (!wrong.is_empty()).then(|| wrong.join(" "));
        if facts.is_empty() {
            return false;
        }
        self.change_facts(part, |list| list.extend(facts.iter().cloned()))
    }

    fn remove_fact(&mut self, part: Uuid, index: usize, cx: &mut Context<Self>) {
        self.edit(|this| {
            this.change_facts(part, |list| {
                if index < list.len() {
                    list.remove(index);
                }
            })
        });
        self.facts_note.0 = None;
        cx.notify();
    }

    /// Change the facts of every unit of part `part`. Returns whether any
    /// changed.
    fn change_facts(&mut self, part: Uuid, change: impl Fn(&mut Vec<knowledge::Fact>)) -> bool {
        self.change_part_info(part, |info| {
            let before = info.facts.clone();
            change(&mut info.facts);
            info.facts != before
        })
    }
}
