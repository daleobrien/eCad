//
//  Geometry.swift
//  eCad
//
//  Point arithmetic and the bits of maths the original OSTypes / OSGraphic
//  code did with C++ operator overloads on NSPoint.
//

import CoreGraphics
import Foundation

extension CGPoint {
    static func + (a: CGPoint, b: CGPoint) -> CGPoint { CGPoint(x: a.x + b.x, y: a.y + b.y) }
    static func - (a: CGPoint, b: CGPoint) -> CGPoint { CGPoint(x: a.x - b.x, y: a.y - b.y) }
    static func * (a: CGPoint, s: CGFloat) -> CGPoint { CGPoint(x: a.x * s, y: a.y * s) }
    static func += (a: inout CGPoint, b: CGPoint) { a = a + b }

    init(polarRadius r: CGFloat, angle a: CGFloat) {
        self.init(x: r * cos(a), y: r * sin(a))
    }

    var length: CGFloat { hypot(x, y) }
    var angle: CGFloat { atan2(y, x) }

    func distance(to p: CGPoint) -> CGFloat { (self - p).length }

    func dot(_ p: CGPoint) -> CGFloat { x * p.x + y * p.y }

    var unit: CGPoint? {
        let l = length
        return l > 1e-9 ? self * (1 / l) : nil
    }

    func rotated(by angle: CGFloat, about c: CGPoint) -> CGPoint {
        let d = self - c
        let co = cos(angle), s = sin(angle)
        return CGPoint(x: c.x + d.x * co - d.y * s, y: c.y + d.x * s + d.y * co)
    }

    func mirrored(aboutX cx: CGFloat) -> CGPoint { CGPoint(x: 2 * cx - x, y: y) }

    func snapped(to grid: CGFloat) -> CGPoint {
        guard grid > 0 else { return self }
        return CGPoint(x: (x / grid).rounded() * grid, y: (y / grid).rounded() * grid)
    }
}

extension CGRect {
    init(corner a: CGPoint, corner b: CGPoint) {
        self.init(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
    }

    var center: CGPoint { CGPoint(x: midX, y: midY) }

    /// Union that treats a null rect as "nothing yet" rather than as the origin.
    func unionOrSelf(_ r: CGRect) -> CGRect {
        if isNull { return r }
        if r.isNull { return self }
        return union(r)
    }
}

enum Geometry {
    static let twoPi = 2 * CGFloat.pi

    /// Wrap an angle into [0, 2π).
    static func normalize(_ a: CGFloat) -> CGFloat {
        let r = a.truncatingRemainder(dividingBy: twoPi)
        return r < 0 ? r + twoPi : r
    }

    /// The direction to draw text at so it reads left to right, or bottom to
    /// top when vertical: `r` turned by half a turn if needed, into (-π/2, π/2].
    static func readable(_ r: CGFloat) -> CGFloat {
        var a = r.truncatingRemainder(dividingBy: twoPi)
        if a <= -.pi { a += twoPi } else if a > .pi { a -= twoPi }
        if a > .pi / 2 + 1e-6 {
            a -= .pi
        } else if a <= -.pi / 2 + 1e-6 {
            a += .pi
        }
        return a
    }

    static func distance(from p: CGPoint, toSegment a: CGPoint, _ b: CGPoint) -> CGFloat {
        let ab = b - a
        let len2 = ab.dot(ab)
        guard len2 > 0 else { return p.distance(to: a) }
        let t = min(max((p - a).dot(ab) / len2, 0), 1)
        return p.distance(to: a + ab * t)
    }

    /// Centre of the circle through three points (the original
    /// `convertThreePointsToTwoPoints`); nil when the points are collinear.
    static func circleCenter(_ p1: CGPoint, _ p2: CGPoint, _ p3: CGPoint) -> CGPoint? {
        let d = 2 * (p1.x * (p2.y - p3.y) + p2.x * (p3.y - p1.y) + p3.x * (p1.y - p2.y))
        guard abs(d) > 1e-9 else { return nil }
        let s1 = p1.dot(p1), s2 = p2.dot(p2), s3 = p3.dot(p3)
        let ux = (s1 * (p2.y - p3.y) + s2 * (p3.y - p1.y) + s3 * (p1.y - p2.y)) / d
        let uy = (s1 * (p3.x - p2.x) + s2 * (p1.x - p3.x) + s3 * (p2.x - p1.x)) / d
        return CGPoint(x: ux, y: uy)
    }

    static func bezierPoint(_ p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint, _ p3: CGPoint, _ t: CGFloat) -> CGPoint {
        let u = 1 - t
        let a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t
        return CGPoint(x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
                       y: a * p0.y + b * p1.y + c * p2.y + d * p3.y)
    }

    /// Coarse-to-fine search along the curve, the same approach as the
    /// original OSGraphic distanceFromPoint for curve elements.
    static func distance(from p: CGPoint, toBezier p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint, _ p3: CGPoint) -> CGFloat {
        var best = p.distance(to: p0)
        var bestT: CGFloat = 0
        var lo: CGFloat = 0, hi: CGFloat = 1
        var step: CGFloat = 0.05
        for _ in 0..<4 {
            var t = lo
            while t <= hi + 1e-9 {
                let d = p.distance(to: bezierPoint(p0, p1, p2, p3, t))
                if d < best { best = d; bestT = t }
                t += step
            }
            lo = max(0, bestT - step)
            hi = min(1, bestT + step)
            step /= 10
        }
        return min(best, p.distance(to: p3))
    }
}
