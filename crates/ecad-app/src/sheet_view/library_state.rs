//! The library sidebar's state: the entries read, which list shows, the
//! search box, folded folders and scrolling; and the left panel as it was
//! before a footprint or part was chosen in it.

use super::*;
use ecad_core::footprints::Listed;

/// The library sidebar's state.
pub(crate) struct LibraryPanel {
    /// The library's parts; none until it is read, or to read it again.
    pub(crate) entries: Option<Vec<LibraryEntry>>,
    /// The library's footprints, in the order they're shown, read with
    /// `entries`.
    pub(crate) footprints: Vec<Listed>,
    /// Footprints whose library file differs from the drawing's copy that
    /// Keep has left as they are, until the library is read again.
    pub(crate) footprints_kept: HashSet<String>,
    /// Which list shows.
    pub(crate) tab: LibraryTab,
    /// The search box, while it's open.
    pub(crate) search: Option<LibrarySearch>,
    /// What the parts are searched by, in `entries`' order; read when a
    /// search is first typed.
    pub(crate) searched: Option<Vec<ecad_core::part_search::Entry>>,
    /// The drawings behind the library rows' thumbnails.
    pub(crate) thumbs: LibraryThumbs,
    /// Library folders the user has collapsed, by relative path; those of
    /// footprints start with `Footprints/`.
    pub(crate) collapsed: HashSet<String>,
    /// A new (or older) drawing starts with the library's categories folded.
    pub(crate) default_collapsed: bool,
    /// The footprints' folders are to be folded once the library is read:
    /// the drawing says nothing of them.
    pub(crate) fold_footprints: bool,
    /// The list's scrolling.
    pub(crate) scroll: ScrollHandle,
    /// A part's footprint being chosen in the library sidebar.
    pub(crate) footprint_choice: Option<footprint_picker::FootprintChoice>,
    /// Another part being chosen for a placed one.
    pub(crate) part_choice: Option<part_picker::PartChoice>,
}

impl LibraryPanel {
    pub(crate) fn new(default_collapsed: bool) -> Self {
        Self {
            entries: None,
            footprints: Vec::new(),
            footprints_kept: HashSet::new(),
            tab: LibraryTab::default(),
            search: None,
            searched: None,
            thumbs: LibraryThumbs::default(),
            collapsed: HashSet::new(),
            default_collapsed,
            fold_footprints: true,
            scroll: ScrollHandle::new(),
            footprint_choice: None,
            part_choice: None,
        }
    }
}

/// The left panel as it was before something was chosen in the library, to
/// put back afterwards.
#[derive(Clone)]
pub(crate) struct SidebarWas {
    pub(crate) shown: bool,
    pub(crate) tab: LibraryTab,
    pub(crate) activity: Activity,
    pub(crate) collapsed: HashSet<String>,
}

impl SheetView {
    /// The left panel as it is now.
    pub(crate) fn sidebar_now(&self) -> SidebarWas {
        let (shown, activity) = self.panels.left();
        SidebarWas {
            shown,
            tab: self.library.tab,
            activity,
            collapsed: self.library.collapsed.clone(),
        }
    }

    pub(crate) fn put_sidebar_back(&mut self, was: SidebarWas) {
        self.panels.put_left_back(was.shown, was.activity);
        self.library.tab = was.tab;
        self.library.collapsed = was.collapsed;
        self.library.search = None;
    }

    /// The left panel as it was before the choosing going on, if any is.
    fn sidebar_was(&self) -> Option<&SidebarWas> {
        let footprint = self.library.footprint_choice.as_ref().map(|c| &c.was);
        footprint.or(self.library.part_choice.as_ref().map(|c| &c.was))
    }

    /// Whether a footprint or a part is being chosen in the library.
    pub(crate) fn choosing_in_library(&self) -> bool {
        self.sidebar_was().is_some()
    }

    /// The library's folded folders, as they are to be saved with the
    /// drawing: as they were before choosing in it.
    pub(crate) fn collapsed_to_save(&self) -> &HashSet<String> {
        self.sidebar_was()
            .map_or(&self.library.collapsed, |was| &was.collapsed)
    }

    /// Whether the library sidebar is open, and on which list, as it is to
    /// be saved with the drawing: as it was before choosing in it.
    pub(crate) fn library_to_save(&self) -> (bool, LibraryTab, Activity) {
        match self.sidebar_was() {
            Some(was) => (was.shown, was.tab, was.activity),
            None => {
                let (shown, activity) = self.panels.left();
                (shown, self.library.tab, activity)
            }
        }
    }

    /// Pick the row `step` above (negative) or below in what's being chosen.
    pub(crate) fn step_library_choice(&mut self, step: isize, cx: &mut Context<Self>) {
        self.step_footprint_choice(step);
        self.step_part_choice(step, cx);
    }
}
