//! The library sidebar's state: the entries read, which list shows, the
//! search box, folded folders and scrolling.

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
        }
    }
}
