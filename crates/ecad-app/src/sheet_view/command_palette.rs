//! The command palette (Cmd-K): a panel near the top of the window with a
//! text box and the commands that match it (see
//! [`crate::commands_index`]). ↑ ↓ pick, Return runs, Esc or a click outside
//! closes. Each command does what its menu item or button does: it
//! dispatches the same action, or calls the same method. One that doesn't
//! suit the focus hands the focus over first. The last few run are kept in
//! the state folder, and head the list while the box is empty.

use super::caret::{clipboard_key, key_mods};
use super::*;
use crate::commands_index::{self as index, Command};
use crate::toolbar::ToolbarItem;
use ecad_core::disk;

/// How many matches show.
const ROWS: usize = 12;
/// How many recent commands are kept.
const RECENT: usize = 8;
const WIDTH: f32 = 520.0;
const ROW_H: f32 = 26.0;
/// The file in the state folder that lists the commands run last.
const RECENT_FILE: &str = "recent-commands.txt";

/// The open palette.
pub(crate) struct CommandPalette {
    pub(crate) edit: TextEdit,
    /// The row picked, among those showing.
    pub(crate) selected: usize,
}

/// How a command is carried out.
enum Run {
    /// Dispatch the action its menu item has.
    Action(Box<dyn Action>),
    /// Show an activity, handing the focus over if it needs to.
    Activity(Activity),
    /// What a toolbar button does.
    Tool(ToolbarItem),
    /// Call what the activity's button calls.
    Method(fn(&mut SheetView, &mut Context<SheetView>)),
}

/// What command `id` runs.
fn run_for(id: &str) -> Option<Run> {
    if let Some(activity) = index::activity_of(id) {
        return Some(Run::Activity(activity));
    }
    let action = |a: Box<dyn Action>| Some(Run::Action(a));
    match id {
        "new-drawing" => action(Box::new(crate::NewDrawing)),
        "new-window" => action(Box::new(crate::NewWindow)),
        "open" => action(Box::new(crate::Open)),
        "examples" => action(Box::new(crate::Examples)),
        "save" => action(Box::new(crate::Save)),
        "save-as" => action(Box::new(crate::SaveAs)),
        "save-text" => action(Box::new(crate::SaveAsText)),
        "save-compressed" => action(Box::new(crate::SaveCompressed)),
        "compare" => action(Box::new(crate::CompareVersions)),
        "export-bom" => action(Box::new(crate::ExportBom)),
        "export-netlist" => action(Box::new(crate::ExportNetlist)),
        "export-svg" => action(Box::new(crate::ExportSvg)),
        "export-pdf" => action(Box::new(crate::ExportPdf)),
        "export-manufacturing" => action(Box::new(crate::ExportManufacturing)),
        "export-step" => action(Box::new(crate::ExportStep)),
        "export-kicad-board" => action(Box::new(crate::ExportKicadBoard)),
        "print" => action(Box::new(crate::Print)),
        "library-folder" => action(Box::new(crate::ChooseLibraryFolder)),
        "show-library-folder" => action(Box::new(crate::ShowLibraryFolder)),
        "quit" => action(Box::new(crate::Quit)),
        "undo" => action(Box::new(crate::Undo)),
        "redo" => action(Box::new(crate::Redo)),
        "history" => action(Box::new(crate::ShowHistory)),
        "find" => action(Box::new(crate::Find)),
        "replace" => action(Box::new(crate::FindReplace)),
        "change-part" => Some(Run::Method(SheetView::change_selected_part)),
        "annotate" => action(Box::new(crate::Annotate)),
        "tidy" => action(Box::new(crate::TidySheet)),
        "pin-table" => action(Box::new(crate::PartFromPinTable)),
        "route-tracks" => action(Box::new(crate::Route)),
        "add-pour" => action(Box::new(crate::AddPour)),
        "keepout" => action(Box::new(crate::DrawKeepout)),
        "cutout" => action(Box::new(crate::DrawCutout)),
        "trim-copper" => action(Box::new(crate::TrimDeadCopper)),
        "shorten-tracks" => action(Box::new(crate::ShortenTracks)),
        "delete-all-tracks" => action(Box::new(crate::DeleteAllTracks)),
        "upgrade" => action(Box::new(crate::Upgrade)),
        "import-footprint" => action(Box::new(crate::ImportKicadFootprint)),
        "import-symbols" => action(Box::new(crate::ImportKicadSymbols)),
        "import-schematic" => action(Box::new(crate::ImportKicadSchematic)),
        "import-board" => action(Box::new(crate::ImportKicadBoard)),
        "import-outline" => action(Box::new(crate::ImportBoardOutline)),
        "zoom-in" => action(Box::new(crate::ZoomIn)),
        "zoom-out" => action(Box::new(crate::ZoomOut)),
        "zoom-fit" => action(Box::new(crate::ZoomToFit)),
        "toggle-left" => Some(Run::Tool(ToolbarItem::ToggleLibrary)),
        "toggle-properties" => Some(Run::Tool(ToolbarItem::ToggleInspector)),
        "toggle-mini-toolbar" => Some(Run::Method(SheetView::toggle_mini_toolbar)),
        "toggle-opaque-layers" => Some(Run::Method(SheetView::toggle_opaque_layers)),
        "toggle-keep-colours" => Some(Run::Method(SheetView::toggle_keep_colours)),
        "switch-focus" => Some(Run::Method(SheetView::toggle_focus)),
        "route-all" => Some(Run::Method(SheetView::start_route)),
        "improve" => Some(Run::Method(SheetView::start_improve)),
        "route-stop-after" => Some(Run::Method(SheetView::step_route_until)),
        "toggle-route-laid" => Some(Run::Method(SheetView::toggle_route_laid)),
        "toggle-route-pins" => Some(Run::Method(SheetView::toggle_route_pins)),
        "toggle-route-neater" => Some(Run::Method(SheetView::toggle_route_neater)),
        "toggle-route-small-vias" => Some(Run::Method(SheetView::toggle_route_small_vias)),
        "swap-all" => Some(Run::Method(SheetView::start_swap_all)),
        "suggest" => Some(Run::Method(SheetView::start_suggest)),
        "reroute-to-match" => Some(Run::Method(SheetView::reroute_to_match)),
        "fix-faulty" => Some(Run::Method(SheetView::fix_faulty)),
        "sketch" => Some(Run::Method(SheetView::toggle_sketch)),
        "paint" => Some(Run::Method(SheetView::toggle_paint)),
        "toggle-lay-when-done" => Some(Run::Method(SheetView::toggle_lay_when_done)),
        "toggle-vias-in-pads" => Some(Run::Method(SheetView::toggle_vias_in_pads)),
        "toggle-push-aside" => Some(Run::Method(SheetView::toggle_push_aside)),
        "draw-pour" => Some(Run::Tool(ToolbarItem::Pour)),
        "run-check" => Some(Run::Activity(Activity::Check)),
        _ => None,
    }
}

/// The ids of the commands run last, latest first.
pub(crate) struct RecentCommands(Vec<String>);

impl RecentCommands {
    /// As kept last time.
    pub(crate) fn load() -> Self {
        let kept = crate::paths::state_dir()
            .and_then(|dir| disk::read_to_string(dir.join(RECENT_FILE)).ok())
            .map(|text| index::recent_from_text(&text, RECENT));
        Self(kept.unwrap_or_default())
    }

    /// Command `id` was run: put it first, and keep the list for next time.
    /// Not being able to is no matter.
    fn ran(&mut self, id: &str) {
        index::remember(&mut self.0, id, RECENT);
        if let Some(dir) = crate::paths::state_dir() {
            if disk::create_dir_all(&dir).is_ok() {
                let _ = disk::write(dir.join(RECENT_FILE), index::recent_to_text(&self.0));
            }
        }
    }
}

impl SheetView {
    /// Open the palette, or close it if it's open.
    pub(crate) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.command_palette.is_some() {
            self.command_palette = None;
        } else {
            self.commit_edit(cx);
            self.command_palette = Some(CommandPalette {
                edit: TextEdit::default(),
                selected: 0,
            });
            window.focus(&self.focus, cx);
        }
        self.typing.show_caret();
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// The commands showing for what's typed.
    fn palette_matches(&self) -> Vec<&'static Command> {
        let Some(palette) = self.command_palette.as_ref() else {
            return Vec::new();
        };
        let recent: Vec<&str> = self.recent_commands.0.iter().map(String::as_str).collect();
        let mut list = index::matches(palette.edit.text(), self.focus(), &recent);
        list.truncate(ROWS);
        list
    }

    /// A key press while the palette is open.
    pub(crate) fn command_palette_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        let shown = self.palette_matches().len();
        match key.as_str() {
            "escape" => self.command_palette = None,
            "up" | "down" => {
                if let Some(palette) = self.command_palette.as_mut() {
                    palette.selected = if key == "up" {
                        palette.selected.saturating_sub(1)
                    } else {
                        (palette.selected + 1).min(shown.saturating_sub(1))
                    };
                }
            }
            "enter" | "return" => {
                let selected = self.command_palette.as_ref().map_or(0, |p| p.selected);
                self.run_palette_row(selected, window, cx);
                return;
            }
            _ => {
                if let Some(palette) = self.command_palette.as_mut() {
                    if !clipboard_key(&key, modifiers.secondary(cx), &mut palette.edit, cx) {
                        let typed = ev.keystroke.key_char.as_deref();
                        palette.edit.key(&key, typed, key_mods(modifiers, cx));
                    }
                    // The list changed under it: start from the best.
                    palette.selected = 0;
                }
            }
        }
        self.typing.show_caret();
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// Run the command in row `row`, and close the palette.
    fn run_palette_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = self.palette_matches().get(row).copied() else {
            return;
        };
        self.command_palette = None;
        self.update_caret_blink(cx);
        self.run_command(command, window, cx);
        self.recent_commands.ran(command.id);
        cx.notify();
    }

    /// Carry out `command`: switch the focus if it doesn't suit it, then do
    /// what its menu item or button does. A board command does nothing on a
    /// drawing without a board.
    fn run_command(&mut self, command: &Command, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = run_for(command.id) else {
            return;
        };
        if command.suits == index::Suits::Board && self.board_ref().is_none() {
            return;
        }
        if !command.suits.fits(self.focus()) && !matches!(run, Run::Activity(_)) {
            self.toggle_focus(cx);
        }
        match run {
            Run::Action(action) => window.dispatch_action(action, cx),
            Run::Activity(activity) => self.show_activity(activity, cx),
            Run::Tool(item) => self.perform(item, cx),
            Run::Method(method) => method(self, cx),
        }
    }

    /// The palette over the window, while it's open: a clear sheet that
    /// closes it when clicked, and the panel on it.
    pub(crate) fn command_palette_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.command_palette.as_ref()?.selected;
        let mac = cx.platform_info().is_mac();
        let focus = self.focus();
        let list = self.palette_matches();
        let palette = self.command_palette.as_ref()?;
        let field = self.overlay_field(
            &palette.edit,
            "Type a command",
            |view| view.command_palette.as_mut().map(|p| &mut p.edit),
            cx,
        );

        let mut rows = div().flex().flex_col().mt(px(4.0));
        if list.is_empty() {
            rows = rows.child(
                div()
                    .px(px(8.0))
                    .h(px(ROW_H))
                    .flex()
                    .items_center()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("No command matches"),
            );
        }
        for (i, command) in list.into_iter().enumerate() {
            let mut row = div()
                .id(("command", i))
                .h(px(ROW_H))
                .px(px(8.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(14.0))
                .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                .child(div().flex_1().truncate().child(command.name))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.0))
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(if command.suits.fits(focus) {
                            command.group.to_string()
                        } else {
                            // Running it hands the focus over.
                            format!("{} · other side", command.group)
                        }),
                )
                .children(command.shortcut.map(|keys| {
                    div()
                        .flex_none()
                        .min_w(px(36.0))
                        .text_size(px(12.0))
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(index::keys_shown(keys, mac))
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.run_palette_row(i, window, cx);
                    }),
                );
            if i == selected {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            rows = rows.child(row);
        }

        let panel = self.overlay_panel(WIDTH, Self::close_palette, cx, |panel| {
            panel.child(field).child(rows)
        });
        Some(panel)
    }

    /// Put the palette away.
    fn close_palette(&mut self, cx: &mut Context<Self>) {
        self.command_palette = None;
        self.update_caret_blink(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::run_for;
    use crate::commands_index::COMMANDS;

    #[test]
    fn every_command_runs_something() {
        for command in COMMANDS {
            assert!(run_for(command.id).is_some(), "{}", command.id);
        }
        assert!(run_for("nonsense").is_none());
    }
}
