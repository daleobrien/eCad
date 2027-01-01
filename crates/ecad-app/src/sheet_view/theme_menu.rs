//! Choosing a colour theme, the board's (the Layers activity's View card) or
//! the schematic's (the sheet's details): a button naming the one in use,
//! which drops down the themes with, beside them, an info panel on the one
//! pointed at: what it's like and a small board or sheet drawn in it.

use super::cards::option_row;
use super::help::help_tip;
use super::panels::field_label;
use super::segmented::drop_down;
use super::*;
use crate::board_theme::BoardTheme;
use crate::layer_look::LayerLook;
use crate::render::{paint_sheet_sample, paint_theme_sample, CopperLook, SAMPLE_SHAPE};
use crate::sheet_theme::SheetTheme;

/// The themes' names, and the info panel's picture, in pixels.
const NAMES_W: f32 = 100.0;
const PICTURE_W: f32 = 320.0;

/// A menu while it's down, with the theme pointed at (at first the one in
/// use).
#[derive(Copy, Clone, Debug)]
struct ThemeMenu<T> {
    pointed: T,
}

/// The two themes' menus, while they're down.
#[derive(Default)]
pub(crate) struct ThemeMenus {
    board: Option<ThemeMenu<BoardTheme>>,
    sheet: Option<ThemeMenu<SheetTheme>>,
}

type Picture = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App)>;

/// A kind of theme, the board's or the schematic's, as its menu needs it.
trait Theme: Copy + PartialEq + 'static {
    /// The button's id, and its tooltip's name and words.
    const BUTTON: &'static str;
    const TIP: (&'static str, &'static str);
    const CHOICES: &'static [Self];

    fn title(self) -> &'static str;
    fn about(self) -> &'static str;
    fn in_use(view: &SheetView) -> Self;
    fn choose(self, view: &mut SheetView, cx: &mut Context<SheetView>);
    /// Its menu, while it's down.
    fn menu(view: &SheetView) -> Option<ThemeMenu<Self>>;
    fn set_menu(view: &mut SheetView, menu: Option<ThemeMenu<Self>>);
    /// What paints the sample in it.
    fn picture(self, view: &SheetView) -> Picture;
}

impl Theme for BoardTheme {
    const BUTTON: &'static str = "board-theme";
    const TIP: (&'static str, &'static str) = (
        "Colours",
        "The board's colour theme, for every drawing. Point at one in the list to see it.",
    );
    const CHOICES: &'static [Self] = &Self::ALL;

    fn title(self) -> &'static str {
        self.name()
    }

    fn about(self) -> &'static str {
        self.help()
    }

    fn in_use(view: &SheetView) -> Self {
        view.looks.copper().theme
    }

    fn choose(self, view: &mut SheetView, cx: &mut Context<SheetView>) {
        let look = view.looks.copper();
        view.set_layer_look(
            LayerLook {
                theme: self,
                ..look
            },
            cx,
        );
    }

    fn menu(view: &SheetView) -> Option<ThemeMenu<Self>> {
        view.theme_menus.board
    }

    fn set_menu(view: &mut SheetView, menu: Option<ThemeMenu<Self>>) {
        view.theme_menus.board = menu;
    }

    /// The board from above, with copper and pours shown as the user has them.
    fn picture(self, view: &SheetView) -> Picture {
        let look = CopperLook {
            flipped: false,
            opaque: view.looks.copper().opaque,
            theme: self,
        };
        let pours = view.looks.pours().look(false);
        Box::new(move |bounds, window, cx| paint_theme_sample(look, pours, bounds, window, cx))
    }
}

impl Theme for SheetTheme {
    const BUTTON: &'static str = "sheet-theme";
    const TIP: (&'static str, &'static str) = (
        "Theme",
        "The schematic's colour theme, for every drawing. Point at one in the list to see it. \
         Exports stay as they are.",
    );
    const CHOICES: &'static [Self] = &Self::ALL;

    fn title(self) -> &'static str {
        self.name()
    }

    fn about(self) -> &'static str {
        self.help()
    }

    fn in_use(view: &SheetView) -> Self {
        view.looks.sheet()
    }

    fn choose(self, view: &mut SheetView, cx: &mut Context<SheetView>) {
        view.looks.choose_sheet(self);
        cx.notify();
    }

    fn menu(view: &SheetView) -> Option<ThemeMenu<Self>> {
        view.theme_menus.sheet
    }

    fn set_menu(view: &mut SheetView, menu: Option<ThemeMenu<Self>>) {
        view.theme_menus.sheet = menu;
    }

    fn picture(self, _view: &SheetView) -> Picture {
        Box::new(move |bounds, window, cx| paint_sheet_sample(self.colours(), bounds, window, cx))
    }
}

/// The side of its button a menu opens on: away from the window's edge that
/// the button's panel is at.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl SheetView {
    /// The View card's "Colours" row: the board's theme, and its menu when
    /// it's down.
    pub(crate) fn theme_row(&self, cx: &mut Context<Self>) -> Div {
        option_row("Colours", self.theme_pick::<BoardTheme>(Side::Right, cx))
    }

    /// The sheet's details' "Theme" row: the schematic's.
    pub(crate) fn sheet_theme_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label("Theme"))
            .child(self.theme_pick::<SheetTheme>(Side::Left, cx))
    }

    /// The button naming the theme in use, with its menu when it's down.
    fn theme_pick<T: Theme>(&self, side: Side, cx: &mut Context<Self>) -> Div {
        let current = T::in_use(self);
        let menu = T::menu(self);
        let open = menu.is_some();
        let (tip, words) = T::TIP;
        let button = drop_down(T::BUTTON, current.title())
            .tooltip(help_tip(tip, words))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    // By what was drawn: a click here while it's down has
                    // already put it away, as one outside it.
                    T::set_menu(this, (!open).then_some(ThemeMenu { pointed: current }));
                    cx.notify();
                }),
            );
        let menu = menu.map(|menu| self.theme_list(menu, side, cx));
        // Beside the button rather than under it: near the window's foot the
        // menu moves up, and would cover the button. In a box of its own, as
        // what floats takes no place in a row.
        let menu = div().children(menu);
        let pick = div().flex().items_start().gap(px(4.0));
        match side {
            Side::Right => pick.child(button).child(menu),
            Side::Left => pick
                .relative()
                .child(menu.absolute().top_0().left(px(-4.0)))
                .child(button),
        }
    }

    /// The themes to pick from, with the info panel beside them.
    fn theme_list<T: Theme>(
        &self,
        menu: ThemeMenu<T>,
        side: Side,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut names = div().flex_none().w(px(NAMES_W)).flex().flex_col();
        for (row, &theme) in T::CHOICES.iter().enumerate() {
            let mut item = div()
                .id((T::BUTTON, row))
                .px(px(10.0))
                .py(px(3.0))
                .text_sm()
                .child(theme.title())
                .on_mouse_move(cx.listener(move |this, _ev: &MouseMoveEvent, _window, cx| {
                    if T::menu(this).is_some_and(|menu| menu.pointed != theme) {
                        T::set_menu(this, Some(ThemeMenu { pointed: theme }));
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        // The rest of a double click on the button isn't a
                        // choice, should the menu have come up under it.
                        if ev.click_count > 1 {
                            return;
                        }
                        T::set_menu(this, None);
                        theme.choose(this, cx);
                    }),
                );
            if theme == T::in_use(self) {
                item = item.bg(rgb(palette::ACTIVE_BG));
            } else if theme == menu.pointed {
                item = item.bg(rgb(palette::HOVER_BG));
            }
            names = names.child(item);
        }
        let list = div()
            .flex()
            .py(px(4.0))
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .rounded(px(6.0))
            .text_color(rgb(palette::INK))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                T::set_menu(this, None);
                cx.notify();
            }))
            .child(names)
            .child(self.theme_info(menu.pointed));
        let corner = match side {
            Side::Left => gpui::Anchor::TopRight,
            Side::Right => gpui::Anchor::TopLeft,
        };
        deferred(anchored().anchor(corner).snap_to_window().child(list)).with_priority(1)
    }

    /// What `theme` is like: its name, a sentence on it, and the sample.
    fn theme_info<T: Theme>(&self, theme: T) -> Div {
        let picture = theme.picture(self);
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .border_l_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(theme.title()),
            )
            .child(
                canvas(
                    |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| picture(bounds, window, cx),
                )
                .w(px(PICTURE_W))
                .h(px(PICTURE_W * SAMPLE_SHAPE)),
            )
            .child(
                div()
                    .w(px(PICTURE_W))
                    // Room for two lines, so the menu doesn't change size.
                    .min_h(px(34.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_MUTED))
                    .child(theme.about()),
            )
    }
}
