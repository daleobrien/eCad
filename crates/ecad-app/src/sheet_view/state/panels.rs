//! Which panels are out round the drawing: the activities, in the left panel
//! or as palettes over the canvas, and Properties at the right. The palettes'
//! layout is kept in the state folder for each side of the drawing
//! ([`crate::workspace`]).

use crate::activity::{Activity, ALL};
use crate::focus::Focus;
use crate::palettes::{self, Palettes};
use crate::settings::ui::{
    ACTIVITY_BAR_WIDTH, BOTTOM_CHROME, INSPECTOR_WIDTH, LEFT_PANEL_WIDTH, TOOLBAR_HEIGHT,
};
use crate::sheet_view::types::PaletteDrag;
use crate::workspace;

/// A parked tab's height, and the gap around the row.
const TAB_H: f32 = 22.0;
const TAB_GAP: f32 = 6.0;

/// Which panels are out, and where the palettes are.
pub(crate) struct Panels {
    /// The left panel is out, unless its activity floats.
    left: bool,
    /// The activity the left panel shows (when it's docked).
    activity: Activity,
    /// Properties, at the right, is out.
    properties: bool,
    /// Where each activity is: docked, or floating over the canvas.
    palettes: Palettes,
    /// A palette being moved, resized or torn off the left panel.
    drag: Option<PaletteDrag>,
    /// The focus the palettes' layout was last worked out for (none before
    /// the first render), and the layout as last kept in the state folder.
    focus: Option<Focus>,
    kept: Palettes,
}

impl Panels {
    /// Properties out, and every activity docked.
    pub(crate) fn new() -> Self {
        Self {
            left: false,
            activity: Activity::Library,
            properties: true,
            palettes: Palettes::default(),
            drag: None,
            focus: None,
            kept: Palettes::default(),
        }
    }

    /// As a drawing was saved with them, the palettes as they are.
    pub(crate) fn show_as_saved(&mut self, left: bool, activity: Activity, properties: bool) {
        self.put_left_back(left, activity);
        self.properties = properties;
    }

    /// The margins (left, top, right, bottom) in window pixels between the
    /// window's edges and the area the sheet is drawn in, allowing for the
    /// toolbar, the page tabs and any open panels.
    pub(crate) fn insets(&self) -> (f32, f32, f32, f32) {
        let left = if self.left_shown() {
            ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH
        } else {
            ACTIVITY_BAR_WIDTH + 24.0
        };
        let right = if self.properties_shown() {
            INSPECTOR_WIDTH
        } else {
            24.0
        };
        (left, TOOLBAR_HEIGHT + 8.0, right, BOTTOM_CHROME + 10.0)
    }

    // MARK: - Properties

    pub(crate) fn properties_shown(&self) -> bool {
        self.properties
    }

    /// Put Properties out, if it's away.
    pub(crate) fn show_properties(&mut self) {
        self.properties = true;
    }

    pub(crate) fn toggle_properties(&mut self) {
        self.properties = !self.properties;
    }

    // MARK: - Activities

    /// Whether the left panel is showing: put out, with a docked activity.
    pub(crate) fn left_shown(&self) -> bool {
        self.left && self.palettes.is_docked(self.activity)
    }

    /// Whether the left panel is put out, and the activity it has, though
    /// that may float.
    pub(crate) fn left(&self) -> (bool, Activity) {
        (self.left, self.activity)
    }

    /// The left panel as [`left`](Self::left) gave it.
    pub(crate) fn put_left_back(&mut self, out: bool, activity: Activity) {
        self.left = out;
        self.activity = activity;
    }

    /// The left panel's activity.
    pub(crate) fn activity(&self) -> Activity {
        self.activity
    }

    /// Whether the left panel shows activity `a`.
    pub(crate) fn left_shows(&self, a: Activity) -> bool {
        self.left_shown() && self.activity == a
    }

    /// Whether activity `a` is open: in the left panel, or floating.
    pub(crate) fn is_open(&self, a: Activity) -> bool {
        self.left_shows(a) || self.palettes.is_floating(a)
    }

    /// Put the left panel out or away. Put out while its activity floats,
    /// it shows the first docked one instead.
    pub(crate) fn toggle_left(&mut self) {
        if self.left_shown() {
            self.left = false;
        } else {
            if !self.palettes.is_docked(self.activity) {
                if let Some(&a) = ALL.iter().find(|&&a| self.palettes.is_docked(a)) {
                    self.activity = a;
                }
            }
            self.left = true;
        }
    }

    /// Put the left panel away.
    pub(crate) fn hide_left(&mut self) {
        self.left = false;
    }

    /// Show activity `a` in the left panel; if it floats, raise its palette
    /// (rolled down) instead.
    pub(crate) fn open(&mut self, a: Activity) {
        if self.palettes.is_floating(a) {
            self.palettes.show(a);
            return;
        }
        if self.palettes.is_parked(a) {
            self.palettes.unpark(a);
            return;
        }
        self.activity = a;
        self.left = true;
    }

    // MARK: - Palettes

    /// Where each activity is.
    pub(crate) fn palettes(&self) -> &Palettes {
        &self.palettes
    }

    /// Where each parked palette's tab is: a row along the canvas's top
    /// edge, after the activity bar and the left panel.
    pub(crate) fn parked_tabs(&self) -> Vec<(Activity, palettes::Rect)> {
        let mut x = ACTIVITY_BAR_WIDTH
            + if self.left_shown() {
                LEFT_PANEL_WIDTH
            } else {
                0.0
            };
        x += TAB_GAP;
        self.palettes
            .parked()
            .into_iter()
            .map(|a| {
                // Room for the name and a count.
                let w = a.name().chars().count() as f32 * 7.0 + 32.0;
                let rect = palettes::Rect::new(x, TOOLBAR_HEIGHT + TAB_GAP, w, TAB_H);
                x += w + TAB_GAP;
                (a, rect)
            })
            .collect()
    }

    /// Whether a window point is over a floating palette or a parked tab.
    pub(crate) fn over_palette(&self, x: f32, y: f32) -> bool {
        self.palettes.hit(x, y).is_some()
            || self.parked_tabs().iter().any(|(_, r)| r.contains(x, y))
    }

    /// Show parked palette `a` for now.
    pub(crate) fn unpark(&mut self, a: Activity) {
        self.palettes.unpark(a);
    }

    /// Bring palette `a` to the front.
    pub(crate) fn raise(&mut self, a: Activity) {
        self.palettes.raise(a);
    }

    /// Roll palette `a` up or down, and bring it to the front.
    pub(crate) fn roll(&mut self, a: Activity) {
        self.palettes.roll(a);
        self.palettes.raise(a);
    }

    pub(crate) fn close(&mut self, a: Activity) {
        self.palettes.close(a);
    }

    /// Put palette `a` back into the left panel, shown there.
    pub(crate) fn dock(&mut self, a: Activity) {
        self.palettes.dock(a);
        self.activity = a;
        self.left = true;
    }

    /// Float the left panel's activity beside `bar`, and put the panel away.
    pub(crate) fn float_left(&mut self, bar: palettes::Rect) {
        self.palettes.tear_off(self.activity, bar);
        self.left = false;
    }

    /// Keep every palette's title bar reachable in `window`.
    pub(crate) fn clamp(&mut self, window: palettes::Rect) {
        self.palettes.clamp(window);
    }

    // MARK: - Dragging a palette

    pub(crate) fn drag(&self) -> Option<PaletteDrag> {
        self.drag
    }

    /// The left panel's title row was pressed, `grab` into it: dragged out
    /// of the panel, it tears the activity off.
    pub(crate) fn grab_title(&mut self, activity: Activity, grab: (f32, f32)) {
        self.drag = Some(PaletteDrag::TearOff { activity, grab });
    }

    /// Palette `activity`'s header was pressed, `grab` into the palette.
    pub(crate) fn grab_palette(&mut self, activity: Activity, grab: (f32, f32)) {
        self.raise(activity);
        self.drag = Some(PaletteDrag::Move { activity, grab });
    }

    /// Palette `activity`'s resize corner was pressed at `start`, with the
    /// palette of `size` then.
    pub(crate) fn grab_corner(&mut self, activity: Activity, start: (f32, f32), size: (f32, f32)) {
        self.raise(activity);
        self.drag = Some(PaletteDrag::Resize {
            activity,
            start,
            size,
        });
    }

    /// Whether the pointer moving to `x` tears the left panel's activity off.
    pub(crate) fn tears_off_at(&self, x: f32) -> bool {
        matches!(self.drag, Some(PaletteDrag::TearOff { .. }))
            && x > ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH
    }

    /// The pointer dragging a palette is at `(x, y)`.
    pub(crate) fn drag_to(&mut self, (x, y): (f32, f32)) {
        match self.drag {
            Some(PaletteDrag::TearOff { activity, grab }) => {
                if self.tears_off_at(x) {
                    self.palettes.float_at(activity, (x - grab.0, y - grab.1));
                    self.left = false;
                    self.drag = Some(PaletteDrag::Move { activity, grab });
                }
            }
            Some(PaletteDrag::Move { activity, grab }) => {
                self.palettes.move_to(activity, (x - grab.0, y - grab.1));
            }
            Some(PaletteDrag::Resize {
                activity,
                start,
                size,
            }) => {
                let size = (size.0 + x - start.0, size.1 + y - start.1);
                self.palettes.resize(activity, size);
            }
            None => {}
        }
    }

    /// The drag ends at `point`. The palette to dock, if it was moved to
    /// `area`, where they dock.
    pub(crate) fn drop_palette(
        &mut self,
        point: (f32, f32),
        area: palettes::Rect,
    ) -> Option<Activity> {
        let Some(PaletteDrag::Move { activity, .. }) = self.drag.take() else {
            return None;
        };
        (self.palettes.drop_at(activity, point, area)).then_some(activity)
    }

    // MARK: - The layout kept

    /// The layout follows the focus: when it changes, the old focus's
    /// layout is kept and the new one's read (if it has one; else the
    /// palettes that don't suit park). Docked activities don't park: the
    /// left panel's stays as it is. The first call reads the starting
    /// focus's layout.
    pub(crate) fn follow_focus(&mut self, focus: Focus) {
        if self.focus == Some(focus) {
            return;
        }
        match self.focus {
            // A focus change: keep the side being left, then bring in what
            // belongs only to the new side from its layout last time.
            Some(old) => {
                workspace::save(old, &self.palettes);
                if let Some(layout) = workspace::load(focus) {
                    self.palettes = self.palettes.entering(&layout, old, focus);
                }
            }
            // Starting up: the starting focus's layout, as it was left.
            None => {
                if let Some(layout) = workspace::load(focus) {
                    self.palettes = layout;
                }
            }
        }
        self.palettes.apply_focus(focus);
        self.focus = Some(focus);
        self.kept = self.palettes.clone();
        workspace::save(focus, &self.palettes);
    }

    /// Keep the layout when it has changed, but not while a palette is
    /// being dragged: it is written once, when the drag ends.
    pub(crate) fn keep_layout(&mut self) {
        let Some(focus) = self.focus else {
            return;
        };
        if self.drag.is_none() && self.palettes != self.kept {
            workspace::save(focus, &self.palettes);
            self.kept = self.palettes.clone();
        }
    }

    /// Dock every palette, whatever the layout kept says.
    #[cfg(test)]
    pub(crate) fn dock_all(&mut self) {
        self.palettes = Palettes::default();
    }
}
