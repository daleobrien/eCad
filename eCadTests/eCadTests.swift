//
//  eCadTests.swift
//  eCadTests
//
//  The parts of eCad that don't need a window: nets, wire tidying, library
//  links, numbering, pin tables, file formats, KiCad import and export
//  helpers, and the PCB's copper. Run with `make test` or ⌘U in Xcode.
//

import XCTest
@testable import eCad

final class eCadTests: XCTestCase {

    // MARK: - Helpers

    private func pin(_ x: CGFloat, _ y: CGFloat, number: Int, angle: CGFloat = 0) -> Primitive {
        var p = Primitive(kind: .pin, points: [CGPoint(x: x, y: y)])
        p.number = number
        p.radius = 10
        p.angle = angle
        return p
    }

    /// A two-pin part like a resistor: pin 1 at (x-20, y), pin 2 at (x+20, y).
    private func resistor(at x: CGFloat, _ y: CGFloat, prefix: String = "R", index: Int? = nil, footprint: String = "0603") -> Part {
        var info = PartInfo()
        info.prefix = prefix
        info.index = index
        info.footprint = footprint
        return Part(items: [pin(x - 20, y, number: 1), pin(x + 20, y, number: 2, angle: .pi)], info: info)
    }

    private func wire(_ points: CGPoint...) -> Part {
        Part(items: [Primitive(kind: .wire, points: points)])
    }

    private func label(_ name: String, at p: CGPoint) -> Part {
        var l = Primitive(kind: .netLabel, points: [p])
        l.text = name
        return Part(items: [l])
    }

    private func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x, y: y) }

    // MARK: - Nets

    func testWireJoinsTwoPins() {
        let r1 = resistor(at: 0, 0, index: 1), r2 = resistor(at: 100, 0, index: 2)
        let drawing = Drawing(pages: [Page(name: "1", parts: [r1, r2, wire(pt(20, 0), pt(80, 0))])])
        let netlist = Netlist(drawing: drawing)
        let net = netlist.nets.first { $0.pins.count == 2 }
        XCTAssertNotNil(net, "R1-2 and R2-1 should share a net")
        XCTAssertEqual(Set(net?.pins.map(\.part) ?? []), [r1.id, r2.id])
    }

    func testCrossingWiresDontConnect() {
        let drawing = Drawing(pages: [Page(name: "1", parts: [
            wire(pt(0, 0), pt(100, 0)), wire(pt(50, -50), pt(50, 50)),
        ])])
        XCTAssertEqual(Netlist(drawing: drawing).nets.count, 2)
    }

    func testSameLabelsJoinAcrossPages() {
        let a = resistor(at: 0, 0, index: 1), b = resistor(at: 0, 0, index: 2)
        let drawing = Drawing(pages: [
            Page(name: "1", parts: [a, label("SDA", at: pt(20, 0))]),
            Page(name: "2", parts: [b, label("SDA", at: pt(20, 0))]),
        ])
        let sda = Netlist(drawing: drawing).nets.first { $0.name == "SDA" }
        XCTAssertEqual(sda?.pins.count, 2)
        XCTAssertEqual(sda?.isNamed, true)
    }

    func testWiresEndToEndMerge() {
        var page = Page(name: "1", parts: [wire(pt(0, 0), pt(50, 0)), wire(pt(50, 0), pt(100, 0))])
        _ = page.tidyWires()
        XCTAssertEqual(page.parts.count, 1)
        XCTAssertEqual(page.parts.first?.items.first?.points, [pt(0, 0), pt(100, 0)])
    }

    // MARK: - Library links

    func testLinkApplyThenUnapplyIsIdentity() {
        var link = LibraryLink(path: "R.ecadpart", offset: pt(30, 40))
        link.rotate(by: .pi / 2, about: pt(10, 10))
        link.mirror(aboutX: 5)
        let item = pin(-20, 0, number: 1)
        let back = link.unapply(link.apply(item))
        XCTAssertEqual(back.points[0].x, item.points[0].x, accuracy: 1e-9)
        XCTAssertEqual(back.points[0].y, item.points[0].y, accuracy: 1e-9)
    }

    func testMovingAPlacedPartMovesItsLink() {
        let definition = resistor(at: 0, 0)
        let link = LibraryLink(path: "R.ecadpart", offset: pt(100, 100))
        var placed = Part(items: definition.items.map { link.apply($0) }, link: link)
        placed.rotate(by: .pi / 2, about: pt(0, 0))
        placed.move(by: pt(10, 0))
        // Redrawing from the library with the updated link lands in the same place.
        let redrawn = definition.items.map { placed.link!.apply($0) }
        for (a, b) in zip(redrawn, placed.items) {
            XCTAssertEqual(a.points[0].x, b.points[0].x, accuracy: 1e-9)
            XCTAssertEqual(a.points[0].y, b.points[0].y, accuracy: 1e-9)
        }
    }

    // MARK: - Numbering

    func testNewPartsTakeTheLowestFreeNumber() {
        let drawing = Drawing(pages: [Page(name: "1", parts: [resistor(at: 0, 0, index: 1), resistor(at: 0, 50, index: 3)])])
        var used = drawing.usedIndices
        var fresh = [resistor(at: 0, 100), resistor(at: 0, 150), resistor(at: 0, 200, prefix: "C")]
        fresh.number(using: &used)
        XCTAssertEqual(fresh.map { $0.info?.reference }, ["R2", "R4", "C1"])
    }

    func testParseReference() {
        XCTAssertEqual(PartInfo.parseReference("R12")?.prefix, "R")
        XCTAssertEqual(PartInfo.parseReference("R12")?.index, 12)
        XCTAssertNil(PartInfo.parseReference("U?")?.index)
        XCTAssertNil(PartInfo.parseReference("12"))
    }

    // MARK: - Pin tables

    func testPinTableParsing() {
        let rows = PinTable.parse("""
        Pin\tName\tType
        1\tVDD\tpower
        2\tP0.00\tio\tR
        NC,3
        4 nRESET in
        """)
        XCTAssertEqual(rows.map(\.number), [1, 2, 3, 4])
        XCTAssertEqual(rows[0].type, .power)
        XCTAssertEqual(rows[1].type, .bidirectional)
        XCTAssertEqual(rows[1].side, .right)
        XCTAssertEqual(rows[2].name, "NC")
        XCTAssertEqual(rows[2].type, .noConnect)
        XCTAssertEqual(rows[3].type, .input)
    }

    func testPinTablePartPinsAreOnTheGrid() {
        let rows = PinTable.parse((1...13).map { "\($0)\tP\($0)" }.joined(separator: "\n"))
        let part = PinTable.makePart(rows, name: "X", prefix: "U", footprint: "", layout: .package)
        let pins = part.items.filter { $0.kind == .pin }
        XCTAssertEqual(pins.count, 13)
        for p in pins {
            XCTAssertEqual(p.points[0].x.truncatingRemainder(dividingBy: gridPitch), 0, accuracy: 1e-9)
            XCTAssertEqual(p.points[0].y.truncatingRemainder(dividingBy: gridPitch), 0, accuracy: 1e-9)
        }
    }

    // MARK: - Files

    func testGzipRoundTrip() throws {
        let data = Data("{\"hello\":\"eCad\"}".utf8)
        let packed = try Gzip.compress(data)
        XCTAssertTrue(Gzip.isGzip(packed))
        XCTAssertEqual(try Gzip.unwrap(packed), data)
        XCTAssertEqual(try Gzip.unwrap(data), data, "plain JSON passes through")
    }

    func testDrawingRoundTripsThroughJSON() throws {
        var drawing = Drawing(pages: [Page(name: "1", parts: [resistor(at: 0, 0, index: 1)])])
        drawing.titleBlock = TitleBlock(title: "T", revision: "A", date: "", author: "", company: "")
        var board = Board()
        board.tracks = [Track(layer: .top, width: 0.25, points: [pt(0, 0), pt(5, 5)])]
        drawing.pages[0].board = board
        let decoded = try JSONDecoder().decode(Drawing.self, from: JSONEncoder().encode(drawing))
        XCTAssertEqual(decoded, drawing)
    }

    func testOlderDrawingsStillOpen() throws {
        let json = #"{"version":1,"sheetSize":[420,297],"pages":[{"name":"Page 1","parts":[]}]}"#
        let drawing = try JSONDecoder().decode(Drawing.self, from: Data(json.utf8))
        XCTAssertNil(drawing.titleBlock)
        XCTAssertNil(drawing.pages[0].board)
    }

    // MARK: - KiCad

    func testSExpressionParsing() throws {
        let e = try SExpr.parse(#"(symbol "Device:R" (at 1.27 -2.54 90) (property "Value" "10k \"x\"") (pin_names hide))"#)
        XCTAssertEqual(e.head, "symbol")
        XCTAssertEqual(e.atom(1), "Device:R")
        XCTAssertEqual(e.child("at")?.number(2), -2.54)
        XCTAssertEqual(e.child("property")?.atom(2), "10k \"x\"")
        XCTAssertTrue(e.child("pin_names")?.isHidden ?? false)
    }

    func testKiCadFootprintNames() {
        XCTAssertEqual(Netlist.kicadFootprint("0603", prefix: "R"), "Resistor_SMD:R_0603_1608Metric")
        XCTAssertEqual(Netlist.kicadFootprint("0402", prefix: "C"), "Capacitor_SMD:C_0402_1005Metric")
        XCTAssertEqual(Netlist.kicadFootprint("SOT-23", prefix: "Q"), "Package_TO_SOT_SMD:SOT-23")
        XCTAssertEqual(Netlist.kicadFootprint("Lib:Thing", prefix: "U"), "Lib:Thing")
    }

    // MARK: - PCB

    func testRoute45() {
        XCTAssertEqual(BoardView.route45(from: pt(0, 0), to: pt(10, 0)), [pt(10, 0)])
        XCTAssertEqual(BoardView.route45(from: pt(0, 0), to: pt(10, 4)), [pt(6, 0), pt(10, 4)])
    }

    func testTrackRemovesRatsnestLine() throws {
        try XCTSkipIf(FootprintLibrary.footprint(named: "0603") == nil, "needs Library/Footprints")
        let r1 = resistor(at: 0, 0, index: 1), r2 = resistor(at: 100, 0, index: 2)
        var drawing = Drawing(pages: [Page(name: "1", parts: [r1, r2, wire(pt(20, 0), pt(80, 0))])])
        var board = Board()
        board.placements = [BoardPlacement(part: r1.id, footprint: "0603", offset: pt(10, 10)),
                            BoardPlacement(part: r2.id, footprint: "0603", offset: pt(20, 10))]
        drawing.pages[0].board = board
        XCTAssertEqual(BoardCopper(drawing: drawing).unrouted.count, 1)

        // R1 pad 2 is at x = 10.825, R2 pad 1 at x = 19.175.
        drawing.pages[0].board?.tracks = [Track(layer: .top, width: 0.25, points: [pt(10.825, 10), pt(19.175, 10)])]
        XCTAssertEqual(BoardCopper(drawing: drawing).unrouted.count, 0)
    }
}
