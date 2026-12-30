use super::*;

pub(crate) fn title_origin(sheet: Size) -> Pt {
    Pt::new(sheet.0 - 5.0 - TITLE_BLOCK_W, 5.0)
}

/// The rectangle (sheet millimetres, y up) of one title-block cell.
pub fn title_cell(sheet: Size, cell: TitleCell) -> Rect {
    let o = title_origin(sheet);
    let (x, y, w, h) = match cell {
        TitleCell::Title => (0.0, 16.0, TITLE_BLOCK_W, TITLE_BLOCK_H - 16.0),
        TitleCell::Page => (0.0, 8.0, 60.0, 8.0),
        TitleCell::Revision => (60.0, 8.0, 25.0, 8.0),
        TitleCell::Date => (85.0, 8.0, 45.0, 8.0),
        TitleCell::Author => (0.0, 0.0, 45.0, 8.0),
        TitleCell::Company => (45.0, 0.0, 45.0, 8.0),
        TitleCell::SheetNumber => (90.0, 0.0, 40.0, 8.0),
    };
    Rect::new(o.x + x, o.y + y, w, h)
}

/// Which title-block cell a sheet point falls in, if any.
pub fn title_cell_at(sheet: Size, p: Pt) -> Option<TitleCell> {
    const CELLS: [TitleCell; 7] = [
        TitleCell::Title,
        TitleCell::Page,
        TitleCell::Revision,
        TitleCell::Date,
        TitleCell::Author,
        TitleCell::Company,
        TitleCell::SheetNumber,
    ];
    CELLS.into_iter().find(|&cell| {
        let r = title_cell(sheet, cell);
        p.x >= r.x && p.x <= r.max_x() && p.y >= r.y && p.y <= r.max_y()
    })
}

pub(crate) fn draw_title_block(
    view: &View,
    context: &PageContext,
    window: &mut Window,
    cx: &mut App,
) {
    let PageContext {
        sheet,
        page,
        page_index,
        page_count,
        title,
        colours,
        ..
    } = *context;
    let block = title.cloned().unwrap_or_default();
    let o = title_origin(sheet);
    let ink = colours.title;
    // 0.35 mm, as in the SVG export, but never thinner than a pixel so no
    // rule disappears when zoomed out.
    let line = view.len(0.35).max(1.0);

    let outline = [
        Pt::new(o.x, o.y),
        Pt::new(o.x + TITLE_BLOCK_W, o.y),
        Pt::new(o.x + TITLE_BLOCK_W, o.y + TITLE_BLOCK_H),
        Pt::new(o.x, o.y + TITLE_BLOCK_H),
    ];
    stroke_poly(&outline, true, line, ink, view, window);
    for y in [o.y + 8.0, o.y + 16.0] {
        stroke_poly(
            &[Pt::new(o.x, y), Pt::new(o.x + TITLE_BLOCK_W, y)],
            false,
            line,
            ink,
            view,
            window,
        );
    }
    // Middle row: page | revision | date.
    for dx in [60.0, 85.0] {
        stroke_poly(
            &[Pt::new(o.x + dx, o.y + 8.0), Pt::new(o.x + dx, o.y + 16.0)],
            false,
            line,
            ink,
            view,
            window,
        );
    }
    // Bottom row: author | company | sheet number.
    for dx in [45.0, 90.0] {
        stroke_poly(
            &[Pt::new(o.x + dx, o.y), Pt::new(o.x + dx, o.y + 8.0)],
            false,
            line,
            ink,
            view,
            window,
        );
    }

    let sheet_label = format!("{} of {}", page_index + 1, page_count);

    let cells: [(TitleCell, &str, f64); 7] = [
        (TitleCell::Title, block.title.as_str(), 6.0),
        (TitleCell::Page, page.name.as_str(), 3.5),
        (TitleCell::Revision, block.revision.as_str(), 3.5),
        (TitleCell::Date, block.date.as_str(), 3.5),
        (TitleCell::Author, block.author.as_str(), 3.5),
        (TitleCell::Company, block.company.as_str(), 3.5),
        (TitleCell::SheetNumber, sheet_label.as_str(), 3.5),
    ];
    for (cell, text, size) in cells {
        if text.is_empty() {
            continue;
        }
        let r = title_cell(sheet, cell);
        draw_text_left(
            text,
            // Centred in its cell, as in the SVG export, clear of the rules.
            view.sp(Pt::new(r.x + 1.5, r.y + r.h / 2.0)),
            (size as f32) * view.zoom,
            ink,
            window,
            cx,
        );
    }
}

// MARK: - Primitives
