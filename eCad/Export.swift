//
//  Export.swift
//  eCad
//
//  File ▸ Export PDF… (every page, at real size) and Export PNG… (the current
//  page, 10 pixels per millimetre), drawn as for printing: white paper,
//  black ink, no grid or selection.
//

import AppKit

extension Document {
    /// One PDF page per sheet page, at the sheet's real size (A3 by default).
    func pdfData() -> Data? {
        let mm = 72 / 25.4
        var box = CGRect(origin: .zero, size: CGSize(width: drawing.sheetSize.width * mm,
                                                     height: drawing.sheetSize.height * mm))
        let data = NSMutableData()
        guard let consumer = CGDataConsumer(data: data),
              let context = CGContext(consumer: consumer, mediaBox: &box, nil) else { return nil }
        for index in drawing.pages.indices {
            context.beginPDFPage(nil)
            context.saveGState()
            context.scaleBy(x: mm, y: mm)
            draw(page: index, in: context)
            context.restoreGState()
            context.endPDFPage()
        }
        context.closePDF()
        return data as Data
    }

    /// The page as a PNG, `scale` pixels per millimetre.
    func pngData(page index: Int, scale: CGFloat = 10) -> Data? {
        let width = Int(drawing.sheetSize.width * scale), height = Int(drawing.sheetSize.height * scale)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
                                         bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                         colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let context = NSGraphicsContext(bitmapImageRep: rep)?.cgContext else { return nil }
        context.scaleBy(x: scale, y: scale)
        draw(page: index, in: context)
        return rep.representation(using: .png, properties: [:])
    }

    /// The view that draws a page (its PCB too), set up for printing.
    func printingView(page index: Int) -> SheetView {
        let view = SheetView(document: self, pageIndex: index)
        view.isPrinting = true
        return view
    }

    private func draw(page index: Int, in context: CGContext) {
        let view = printingView(page: index)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        view.draw(view.bounds)
        // Drawn by hand here, since nothing displays the subview.
        if let board = view.boardView, board.bounds.width > 0 {
            let t = NSAffineTransform()
            t.translateX(by: board.frame.minX, yBy: board.frame.minY)
            t.scaleX(by: board.frame.width / board.bounds.width, yBy: board.frame.height / board.bounds.height)
            t.concat()
            board.draw(board.bounds)
        }
        NSGraphicsContext.restoreGraphicsState()
    }
}
