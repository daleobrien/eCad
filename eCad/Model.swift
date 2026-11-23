//
//  Model.swift
//  eCad
//
//  The drawing model. The original kept NSBezierPath subclasses (OSGraphic*)
//  inside OSPart objects; here everything is plain Codable values so that
//  saving, undo and copy/paste come for free.
//

import AppKit

/// Grid pitch in sheet units (the original `konst_m`). One unit is a millimetre.
let gridPitch: CGFloat = 10

struct RGBA: Codable, Equatable {
    var r: CGFloat
    var g: CGFloat
    var b: CGFloat
    var a: CGFloat

    init(r: CGFloat, g: CGFloat, b: CGFloat, a: CGFloat = 1) {
        self.r = r; self.g = g; self.b = b; self.a = a
    }

    init(_ color: NSColor) {
        let c = color.usingColorSpace(.sRGB) ?? NSColor.white
        self.init(r: c.redComponent, g: c.greenComponent, b: c.blueComponent, a: c.alphaComponent)
    }

    var nsColor: NSColor { NSColor(srgbRed: r, green: g, blue: b, alpha: a) }

    var luminance: CGFloat { 0.2126 * r + 0.7152 * g + 0.0722 * b }

    /// Default ink: black on the white sheet.
    static let defaultInk = RGBA(r: 0, g: 0, b: 0)
}

enum PrimitiveKind: String, Codable, CaseIterable {
    case text, line, rectangle, circle3pt, circle2pt, arc3pt, arc2pt, bezier, pin
    case wire, netLabel

    var title: String {
        switch self {
        case .text: return "Text"
        case .line: return "Line"
        case .rectangle: return "Rectangle"
        case .circle3pt: return "3 Point Circle"
        case .circle2pt: return "2 Point Circle"
        case .arc3pt: return "3 Point Arc"
        case .arc2pt: return "2 Point Arc"
        case .bezier: return "Curve"
        case .pin: return "Pin"
        case .wire: return "Wire"
        case .netLabel: return "Net Label"
        }
    }

    var tag: Int { PrimitiveKind.allCases.firstIndex(of: self) ?? 0 }

    static func from(tag: Int) -> PrimitiveKind? {
        allCases.indices.contains(tag) ? allCases[tag] : nil
    }
}

/// One drawable element.
///
/// `points` holds the control points:
/// - line: [start, end]
/// - rectangle: four corners, in order
/// - circle2pt: [centre, point on rim]
/// - circle3pt / arc3pt: three points on the circle (arc runs first → last through the middle one)
/// - arc2pt: [centre, start, end] (anticlockwise from start to end)
/// - bezier: [p0, control1, control2, p3]
/// - text / pin: [origin]
/// - wire: the corners of the wire, end to end
/// - netLabel: [the point where it attaches to a wire]
struct Primitive: Codable, Equatable {
    var kind: PrimitiveKind
    var points: [CGPoint]
    var lineWidth: CGFloat = 0.5
    var color: RGBA = .defaultInk
    var filled = false
    /// Text string, a pin's name, or a net label's net name.
    var text = ""
    /// Pin number.
    var number = 1
    /// Text: angle of the text's middle, clockwise from straight up (as in OSText).
    /// Pin: direction of the pin, anticlockwise from +x.
    var angle: CGFloat = 0
    /// Text: radius of the arc the text sits on (0 for straight text). Pin: length.
    var radius: CGFloat = 0
    /// Text that shows one of the part's fields (its reference, value…).
    /// Part.syncLabels() keeps it up to date.
    var field: LabelField?
    /// Electrical type of a pin.
    var pinType: PinType?
    /// Pin name hidden on the sheet (it still appears in the pin table).
    var nameHidden: Bool?
    /// How a net label is drawn; nil is a plain label.
    var netStyle: NetStyle?
    /// A pin left open on purpose (drawn with ✕; Check Design skips it).
    var noConnect: Bool?
}

/// Ways of drawing a net label. All of them name the net they touch.
enum NetStyle: String, Codable, CaseIterable {
    case label, powerBar, powerArrow, ground, signalGround, chassis

    var title: String {
        switch self {
        case .label: return "Label"
        case .powerBar: return "Power Bar"
        case .powerArrow: return "Power Arrow"
        case .ground: return "Ground"
        case .signalGround: return "Signal Ground"
        case .chassis: return "Chassis Ground"
        }
    }

    /// Power symbols point up from the wire, grounds point down.
    var pointsUp: Bool { self == .powerBar || self == .powerArrow }

    /// A net name to start with when switching to this style.
    var defaultName: String {
        switch self {
        case .label: return "NET"
        case .powerBar, .powerArrow: return "VCC"
        case .ground, .signalGround: return "GND"
        case .chassis: return "CHASSIS"
        }
    }
}

/// Part fields that can be shown as a label on the sheet.
enum LabelField: String, Codable, CaseIterable {
    case reference, value, name, footprint

    var title: String {
        switch self {
        case .reference: return "Reference"
        case .value: return "Value"
        case .name: return "Name"
        case .footprint: return "Footprint"
        }
    }
}

enum PinType: String, Codable, CaseIterable {
    case passive, input, output, bidirectional, power, openCollector, noConnect

    var title: String {
        switch self {
        case .passive: return "Passive"
        case .input: return "Input"
        case .output: return "Output"
        case .bidirectional: return "Bidirectional"
        case .power: return "Power"
        case .openCollector: return "Open Collector"
        case .noConnect: return "Not Connected"
        }
    }
}

/// A user-defined extra field, such as tolerance or voltage rating.
struct PartField: Codable, Equatable {
    var name: String
    var value: String
}

/// What a part is, as opposed to what it looks like (the original
/// OSPartInfo panel: prefix, index, value and part name).
struct PartInfo: Codable, Equatable {
    /// Reference designator prefix: R, C, Q, U…
    var prefix = "U"
    /// Reference number; nil until the part is annotated (shown as "?").
    var index: Int?
    /// Part number, e.g. BC817.
    var name = ""
    /// Value, e.g. 100kΩ or 10µF.
    var value = ""
    /// PCB footprint / package, e.g. SOT-23 or 0805.
    var footprint = ""
    var manufacturer = ""
    var description = ""
    var datasheet = ""
    var fields: [PartField] = []

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        prefix = try c.decodeIfPresent(String.self, forKey: .prefix) ?? "U"
        index = try c.decodeIfPresent(Int.self, forKey: .index)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        value = try c.decodeIfPresent(String.self, forKey: .value) ?? ""
        footprint = try c.decodeIfPresent(String.self, forKey: .footprint) ?? ""
        manufacturer = try c.decodeIfPresent(String.self, forKey: .manufacturer) ?? ""
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        datasheet = try c.decodeIfPresent(String.self, forKey: .datasheet) ?? ""
        fields = try c.decodeIfPresent([PartField].self, forKey: .fields) ?? []
    }

    var reference: String { prefix + (index.map { String($0) } ?? "?") }

    /// "R12" → ("R", 12); "R?" or "R" → ("R", nil). Nil if there's no prefix.
    static func parseReference(_ text: String) -> (prefix: String, index: Int?)? {
        let t = text.trimmingCharacters(in: .whitespaces)
        let prefix = String(t.prefix { !$0.isNumber && $0 != "?" })
        guard !prefix.isEmpty else { return nil }
        let rest = t.dropFirst(prefix.count)
        if rest.isEmpty || rest == "?" { return (prefix, nil) }
        guard let number = Int(rest) else { return nil }
        return (prefix, number)
    }

    func text(for field: LabelField) -> String {
        switch field {
        case .reference: return reference
        case .value: return value
        case .name: return name
        case .footprint: return footprint
        }
    }
}

struct Part: Codable, Equatable {
    var id = UUID()
    /// More than one item means a group (made with Group, split with Ungroup).
    var items: [Primitive]
    /// Reference, value, footprint and so on; nil for plain drawing.
    var info: PartInfo?
    /// For a copy of a library part: which part, and where this copy sits.
    var link: LibraryLink?
    /// For a piece of an exploded part: what it came from, so the pieces can
    /// be put back together or saved as the updated library part.
    var explodedFrom: ExplodedPart?
}

/// Which library part a part is a copy of, and how the copy is placed:
/// the library drawing is flipped (if `mirrored`), turned by `rotation`
/// about its origin, then moved to `offset`.
struct LibraryLink: Codable, Equatable {
    /// Library file, relative to the library folder.
    var path: String
    var offset: CGPoint = .zero
    var rotation: CGFloat = 0
    var mirrored = false
    /// Fingerprint of the library file when this copy was drawn from it;
    /// a different one now means the library part has changed since.
    var revision: String?

    var name: String { ((path as NSString).lastPathComponent as NSString).deletingPathExtension }

    /// A library item placed in the drawing.
    func apply(_ item: Primitive) -> Primitive {
        var p = item
        if mirrored { p.mirror(aboutX: 0) }
        p.rotate(by: rotation, about: .zero)
        p.move(by: offset)
        return p
    }

    /// A drawing item taken back into library coordinates.
    func unapply(_ item: Primitive) -> Primitive {
        var p = item
        p.move(by: CGPoint.zero - offset)
        p.rotate(by: -rotation, about: .zero)
        if mirrored { p.mirror(aboutX: 0) }
        return p
    }

    /// Where a library point ends up in the drawing.
    func transform(_ q: CGPoint) -> CGPoint {
        let flipped = mirrored ? CGPoint(x: -q.x, y: q.y) : q
        return flipped.rotated(by: rotation, about: .zero) + offset
    }

    mutating func move(by d: CGPoint) { offset += d }

    mutating func rotate(by a: CGFloat, about c: CGPoint) {
        offset = offset.rotated(by: a, about: c)
        rotation += a
    }

    mutating func mirror(aboutX cx: CGFloat) {
        mirrored.toggle()
        rotation = -rotation
        offset.x = 2 * cx - offset.x
    }
}

struct ExplodedPart: Codable, Equatable {
    /// Shared by all the pieces of one explosion.
    var group: UUID
    var link: LibraryLink?
    var info: PartInfo?
}

struct Page: Codable, Equatable {
    var name: String
    var parts: [Part] = []
    /// The PCB, if it has been inserted on this page (one per drawing).
    var board: Board?
}

/// The title block's words. Empty title and date fall back to the
/// document's name and today's date.
struct TitleBlock: Codable, Equatable {
    var title = ""
    var revision = ""
    var date = ""
    var author = ""
    var company = ""
}

/// Standard landscape sheet sizes, in millimetres.
enum SheetSize {
    static let standard: [(name: String, size: CGSize)] = [
        ("A4", CGSize(width: 297, height: 210)),
        ("A3", CGSize(width: 420, height: 297)),
        ("A2", CGSize(width: 594, height: 420)),
        ("A1", CGSize(width: 841, height: 594)),
        ("A0", CGSize(width: 1189, height: 841)),
    ]

    static func name(of size: CGSize) -> String {
        standard.first { $0.size == size }?.name ?? "\(Int(size.width)) × \(Int(size.height)) mm"
    }
}

struct Drawing: Codable, Equatable {
    var version = 1
    /// Sheet size in millimetres. The original sheets were A3 landscape.
    var sheetSize = CGSize(width: 420, height: 297)
    var pages: [Page]
    /// Shown in the sheet's bottom-right corner; nil until first edited.
    var titleBlock: TitleBlock?

    static func newDrawing() -> Drawing {
        Drawing(pages: [Page(name: "Page 1")])
    }
}
