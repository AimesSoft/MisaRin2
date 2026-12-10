import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_set_brush_curve")
private func misarin_bridge_set_brush_curve(
    _ channelPtr: UnsafePointer<UInt8>?,
    _ channelLen: Int,
    _ curvePtr: UnsafePointer<UInt8>?,
    _ curveLen: Int
) -> Int32

// MARK: - Dynamics Curve Model & Natural Cubic Spline Evaluator

private struct CurveControlPoint: Equatable {
    var x: Double
    var y: Double
    var corner: Bool
}

private enum CurveMath {
    static let minPoints = 2
    static let maxPoints = 16
    static let minXGap = 0.008
    static let endpointSnapEps = 0.015
    private static let posixLocale = Locale(identifier: "en_US_POSIX")

    static func clamp01(_ v: Double) -> Double {
        if !v.isFinite { return 0.0 }
        return min(max(v, 0.0), 1.0)
    }

    static func defaultPoints() -> [CurveControlPoint] {
        [
            CurveControlPoint(x: 0.0, y: 0.0, corner: false),
            CurveControlPoint(x: 1.0, y: 1.0, corner: false),
        ]
    }

    static func parse(_ raw: String) -> [CurveControlPoint] {
        var pts: [CurveControlPoint] = []
        for piece in raw.split(separator: ";", omittingEmptySubsequences: true) {
            var token = piece.trimmingCharacters(in: .whitespacesAndNewlines)
            if token.isEmpty { continue }
            var corner = false
            if token.hasSuffix("@") {
                corner = true
                token.removeLast()
                token = token.trimmingCharacters(in: .whitespacesAndNewlines)
            }
            let comps = token.split(separator: ",", maxSplits: 2, omittingEmptySubsequences: false)
            if comps.count != 2 { continue }
            let xs = comps[0].trimmingCharacters(in: .whitespacesAndNewlines)
            let ys = comps[1].trimmingCharacters(in: .whitespacesAndNewlines)
            guard let xv = Double(xs), let yv = Double(ys), xv.isFinite, yv.isFinite else {
                continue
            }
            pts.append(CurveControlPoint(x: clamp01(xv), y: clamp01(yv), corner: corner))
        }

        if pts.count < minPoints {
            return defaultPoints()
        }

        pts.sort { $0.x < $1.x }

        if pts.count > maxPoints {
            let last = pts.removeLast()
            pts = Array(pts.prefix(maxPoints - 1))
            pts.append(last)
        }

        // Enforce strictly non-overlapping ascending X where possible.
        for i in 1..<pts.count {
            if pts[i].x <= pts[i - 1].x + 1e-5 {
                pts[i].x = min(1.0, pts[i - 1].x + 1e-4)
            }
        }
        return pts
    }

    static func serialize(_ points: [CurveControlPoint]) -> String {
        let sorted = (points.count >= minPoints ? points : defaultPoints()).sorted { $0.x < $1.x }
        var out = ""
        out.reserveCapacity(sorted.count * 14)
        for p in sorted {
            let xs = String(format: "%.3f", locale: posixLocale, clamp01(p.x))
            let ys = String(format: "%.3f", locale: posixLocale, clamp01(p.y))
            out += xs
            out += ","
            out += ys
            if p.corner {
                out += "@"
            }
            out += ";"
        }
        return out
    }

    /// Evaluates a single smooth segment using a Natural Cubic Spline (M_0 = M_{m-1} = 0)
    /// solved in O(m) via the diagonally-dominant Thomas tridiagonal algorithm.
    private static func secondDerivatives(for seg: [CurveControlPoint]) -> [Double] {
        let m = seg.count
        if m <= 2 {
            return [Double](repeating: 0.0, count: m)
        }
        var h = [Double](repeating: 0.0, count: m - 1)
        for i in 0..<(m - 1) {
            h[i] = max(seg[i + 1].x - seg[i].x, 1e-6)
        }

        let k = m - 2
        var lower = [Double](repeating: 0.0, count: k)
        var diag = [Double](repeating: 0.0, count: k)
        var upper = [Double](repeating: 0.0, count: k)
        var rhs = [Double](repeating: 0.0, count: k)

        for i in 0..<k {
            let idx = i + 1
            let hPrev = h[idx - 1]
            let hNext = h[idx]
            lower[i] = hPrev
            diag[i] = 2.0 * (hPrev + hNext)
            upper[i] = hNext
            let slopeNext = (seg[idx + 1].y - seg[idx].y) / hNext
            let slopePrev = (seg[idx].y - seg[idx - 1].y) / hPrev
            rhs[i] = 6.0 * (slopeNext - slopePrev)
        }

        // Forward elimination
        for i in 1..<k {
            let factor = lower[i] / max(diag[i - 1], 1e-12)
            diag[i] -= factor * upper[i - 1]
            rhs[i] -= factor * rhs[i - 1]
        }

        // Back substitution
        var mVals = [Double](repeating: 0.0, count: m)
        mVals[k] = rhs[k - 1] / max(diag[k - 1], 1e-12)
        if k >= 2 {
            for i in stride(from: k - 2, through: 0, by: -1) {
                mVals[i + 1] = (rhs[i] - upper[i] * mVals[i + 2]) / max(diag[i], 1e-12)
            }
        }
        return mVals
    }

    /// Samples the full piecewise natural cubic spline across [0, 1], breaking at `@` corner points
    /// and guaranteeing every control point lies directly on a polyline vertex.
    static func sampleCurve(_ points: [CurveControlPoint], totalSegments: Int = 112) -> [(Double, Double)] {
        let pts = (points.count >= minPoints ? points : defaultPoints()).sorted { $0.x < $1.x }
        var out: [(Double, Double)] = []
        out.reserveCapacity(totalSegments + pts.count + 4)

        if pts[0].x > 1e-6 {
            out.append((0.0, clamp01(pts[0].y)))
        }

        // Split control points into C^2 smooth runs broken at interior `@` corner points.
        var segStart = 0
        while segStart < pts.count - 1 {
            var segEnd = segStart + 1
            while segEnd < pts.count - 1 && !pts[segEnd].corner {
                segEnd += 1
            }
            let seg = Array(pts[segStart...segEnd])
            let mVals = secondDerivatives(for: seg)

            for i in 0..<(seg.count - 1) {
                let p0 = seg[i]
                let p1 = seg[i + 1]
                let h = max(p1.x - p0.x, 1e-6)
                let steps = max(2, Int((h * Double(totalSegments)).rounded()))
                let startStep = (out.isEmpty ? 0 : 1)
                for s in startStep...steps {
                    let t = Double(s) / Double(steps)
                    let x = p0.x + h * t
                    let y: Double
                    if seg.count == 2 {
                        y = p0.y + (p1.y - p0.y) * t
                    } else {
                        let dx = x - p0.x
                        let u = p1.x - x
                        let m0 = mVals[i]
                        let m1 = mVals[i + 1]
                        let term1 = (m0 * u * u * u + m1 * dx * dx * dx) / (6.0 * h)
                        let term2 = (p0.y / h - m0 * h / 6.0) * u
                        let term3 = (p1.y / h - m1 * h / 6.0) * dx
                        y = term1 + term2 + term3
                    }
                    out.append((clamp01(x), clamp01(y)))
                }
            }
            segStart = segEnd
        }

        if let last = pts.last, last.x < 1.0 - 1e-6 {
            out.append((1.0, clamp01(last.y)))
        }
        return out
    }

    static func darkSurfaceRgb(darkBrightness: Double) -> (CGFloat, CGFloat, CGFloat) {
        let b = clamp01(darkBrightness.isFinite ? darkBrightness : 0.50)
        let knots: [Double] = [0.0, 0.25, 0.50, 0.80, 1.0]
        let anchors: [Double] = [24.0, 32.0, 42.0, 52.0, 62.0]
        let i0: Int
        if b <= knots[1] { i0 = 0 }
        else if b <= knots[2] { i0 = 1 }
        else if b <= knots[3] { i0 = 2 }
        else { i0 = 3 }
        let i1 = i0 + 1
        let t = clamp01((b - knots[i0]) / (knots[i1] - knots[i0]))
        let v = CGFloat((anchors[i0] + (anchors[i1] - anchors[i0]) * t) / 255.0)
        return (v, v, min(1.0, v + 0.012))
    }
}

// MARK: - Shared Curve Editor Controller & CoreGraphics Renderer

@MainActor
private final class CurveEditorRenderer {
    static let throttleSeconds: CFAbsoluteTime = 0.033
    static let doubleClickSeconds: CFAbsoluteTime = 0.32
    static let doubleClickMaxDist: CGFloat = 12.0

    var channel: String = ""
    var points: [CurveControlPoint] = CurveMath.defaultPoints()
    var isDark: Bool = true
    var darkBrightness: Double = 0.50

    var selectedIndex: Int? = nil
    var hoverIndex: Int? = nil
    var draggingIndex: Int? = nil
    var isDragging: Bool { draggingIndex != nil }

    var onCommitted: (@MainActor () -> Void)?

    private var lastSyncedCurve: String = ""
    private var lastDispatchedCurve: String = ""
    private var lastDispatchTime: CFAbsoluteTime = 0.0

    private var lastTapTime: CFAbsoluteTime = 0.0
    private var lastTapPoint: CGPoint = .zero
    private var lastTapIndex: Int? = nil

    private let colorSpace = CGColorSpaceCreateDeviceRGB()

    func plotRect(for viewSize: CGSize) -> CGRect {
        let pad: CGFloat = 12.0
        let w = max(16.0, viewSize.width - pad * 2.0)
        let h = max(16.0, viewSize.height - pad * 2.0)
        return CGRect(x: pad, y: pad, width: w, height: h)
    }

    func normToView(_ pt: CurveControlPoint, in plot: CGRect) -> CGPoint {
        CGPoint(
            x: plot.minX + CGFloat(pt.x) * plot.width,
            y: plot.maxY - CGFloat(pt.y) * plot.height
        )
    }

    func viewToNorm(_ p: CGPoint, in plot: CGRect) -> (Double, Double) {
        let nx = CurveMath.clamp01(Double((p.x - plot.minX) / max(1.0, plot.width)))
        let ny = CurveMath.clamp01(Double((plot.maxY - p.y) / max(1.0, plot.height)))
        return (nx, ny)
    }

    func hitTestPoint(at viewPt: CGPoint, viewSize: CGSize, hitRadius: CGFloat) -> Int? {
        let plot = plotRect(for: viewSize)
        var bestIdx: Int? = nil
        var bestDist = hitRadius
        for (i, cp) in points.enumerated() {
            let p = normToView(cp, in: plot)
            let d = hypot(viewPt.x - p.x, viewPt.y - p.y)
            if d <= bestDist {
                bestDist = d
                bestIdx = i
            }
        }
        return bestIdx
    }

    @discardableResult
    func applyProps(_ props: CurveEditorNativeProps, dark: Bool) -> Bool {
        var changed = false
        if dark != isDark {
            isDark = dark
            changed = true
        }
        if abs(props.darkBrightness - darkBrightness) > 1e-6 {
            darkBrightness = props.darkBrightness
            changed = true
        }
        let channelChanged = props.channel != channel
        if channelChanged {
            channel = props.channel
            draggingIndex = nil
            selectedIndex = nil
            hoverIndex = nil
            lastSyncedCurve = ""
            lastDispatchedCurve = ""
            changed = true
        }
        if !isDragging || channelChanged {
            if props.curve != lastSyncedCurve {
                lastSyncedCurve = props.curve
                points = CurveMath.parse(props.curve)
                if let sel = selectedIndex, sel >= points.count {
                    selectedIndex = nil
                }
                changed = true
            }
        }
        return changed
    }

    private func dispatchToCore(force: Bool) {
        let serialized = CurveMath.serialize(points)
        let now = CFAbsoluteTimeGetCurrent()
        if !force {
            if serialized == lastDispatchedCurve { return }
            if now - lastDispatchTime < Self.throttleSeconds { return }
        }
        lastDispatchedCurve = serialized
        lastSyncedCurve = serialized
        lastDispatchTime = now

        let chBytes = Array(channel.utf8)
        let cvBytes = Array(serialized.utf8)
        chBytes.withUnsafeBufferPointer { chBuf in
            cvBytes.withUnsafeBufferPointer { cvBuf in
                _ = misarin_bridge_set_brush_curve(
                    chBuf.baseAddress,
                    chBuf.count,
                    cvBuf.baseAddress,
                    cvBuf.count
                )
            }
        }
        onCommitted?()
    }

    func toggleCorner(at index: Int) -> Bool {
        guard index > 0 && index < points.count - 1 else { return false }
        points[index].corner.toggle()
        selectedIndex = index
        dispatchToCore(force: true)
        return true
    }

    func deletePoint(at index: Int) -> Bool {
        guard points.count > CurveMath.minPoints else { return false }
        guard index > 0 && index < points.count - 1 else { return false }
        points.remove(at: index)
        selectedIndex = nil
        draggingIndex = nil
        hoverIndex = nil
        dispatchToCore(force: true)
        return true
    }

    /// Handles primary pointer down; returns true if redraw is needed.
    func handlePointerDown(
        at viewPt: CGPoint,
        viewSize: CGSize,
        hitRadius: CGFloat,
        shiftPressed: Bool,
        isDoubleClickHint: Bool
    ) -> Bool {
        let now = CFAbsoluteTimeGetCurrent()
        let hitIdx = hitTestPoint(at: viewPt, viewSize: viewSize, hitRadius: hitRadius)

        if let idx = hitIdx {
            if shiftPressed {
                lastTapTime = 0.0
                lastTapIndex = nil
                return toggleCorner(at: idx)
            }

            let isDoubleTap = isDoubleClickHint || (
                lastTapIndex == idx &&
                (now - lastTapTime) <= Self.doubleClickSeconds &&
                hypot(viewPt.x - lastTapPoint.x, viewPt.y - lastTapPoint.y) <= Self.doubleClickMaxDist
            )
            if isDoubleTap && idx > 0 && idx < points.count - 1 && points.count > CurveMath.minPoints {
                lastTapTime = 0.0
                lastTapIndex = nil
                return deletePoint(at: idx)
            }

            lastTapTime = now
            lastTapPoint = viewPt
            lastTapIndex = idx
            selectedIndex = idx
            draggingIndex = idx
            return true
        }

        // Click on empty plot area / near curve -> insert a new control point and immediately drag it.
        lastTapTime = 0.0
        lastTapIndex = nil

        guard points.count < CurveMath.maxPoints else {
            selectedIndex = nil
            draggingIndex = nil
            return true
        }

        let plot = plotRect(for: viewSize)
        var (nx, ny) = viewToNorm(viewPt, in: plot)

        // Find insertion slot maintaining strict X ordering.
        var insertIdx = points.count
        for i in 0..<points.count {
            if nx < points[i].x {
                insertIdx = i
                break
            }
        }
        let minX = (insertIdx > 0) ? (points[insertIdx - 1].x + CurveMath.minXGap) : 0.0
        let maxX = (insertIdx < points.count) ? (points[insertIdx].x - CurveMath.minXGap) : 1.0
        if minX > maxX {
            // Too tight between two neighbors; select the closer neighbor instead.
            let fallback = min(max(insertIdx - 1, 0), points.count - 1)
            selectedIndex = fallback
            draggingIndex = fallback
            return true
        }
        nx = min(max(nx, minX), maxX)
        points.insert(CurveControlPoint(x: nx, y: ny, corner: false), at: insertIdx)
        selectedIndex = insertIdx
        draggingIndex = insertIdx
        dispatchToCore(force: false)
        return true
    }

    func handleRightClick(at viewPt: CGPoint, viewSize: CGSize, hitRadius: CGFloat) -> Bool {
        guard let idx = hitTestPoint(at: viewPt, viewSize: viewSize, hitRadius: hitRadius) else {
            return false
        }
        return toggleCorner(at: idx)
    }

    func handlePointerDrag(to viewPt: CGPoint, viewSize: CGSize) -> Bool {
        guard let idx = draggingIndex, idx >= 0, idx < points.count else { return false }
        let plot = plotRect(for: viewSize)
        let (rawX, rawY) = viewToNorm(viewPt, in: plot)

        var nextX: Double
        if idx == 0 {
            let maxX = max(0.0, points[1].x - CurveMath.minXGap)
            nextX = min(max(rawX, 0.0), maxX)
            if nextX <= CurveMath.endpointSnapEps { nextX = 0.0 }
        } else if idx == points.count - 1 {
            let minX = min(1.0, points[idx - 1].x + CurveMath.minXGap)
            nextX = min(max(rawX, minX), 1.0)
            if nextX >= 1.0 - CurveMath.endpointSnapEps { nextX = 1.0 }
        } else {
            let minX = points[idx - 1].x + CurveMath.minXGap
            let maxX = points[idx + 1].x - CurveMath.minXGap
            nextX = min(max(rawX, minX), maxX)
        }

        points[idx].x = CurveMath.clamp01(nextX)
        points[idx].y = CurveMath.clamp01(rawY)
        dispatchToCore(force: false)
        return true
    }

    func handlePointerUp() -> Bool {
        guard draggingIndex != nil else { return false }
        draggingIndex = nil
        dispatchToCore(force: true)
        return true
    }

    func updateHover(at viewPt: CGPoint?, viewSize: CGSize, hitRadius: CGFloat) -> Bool {
        let next = viewPt.flatMap { hitTestPoint(at: $0, viewSize: viewSize, hitRadius: hitRadius) }
        if next != hoverIndex {
            hoverIndex = next
            return true
        }
        return false
    }

    func draw(in ctx: CGContext, viewSize: CGSize) {
        guard viewSize.width > 4.0, viewSize.height > 4.0 else { return }
        let bounds = CGRect(origin: .zero, size: viewSize)
        ctx.clear(bounds)

        // 1. Rounded darkroom / light recessed card background
        let cardRect = bounds.insetBy(dx: 0.5, dy: 0.5)
        let cardPath = CGPath(roundedRect: cardRect, cornerWidth: 8.0, cornerHeight: 8.0, transform: nil)

        ctx.saveGState()
        ctx.addPath(cardPath)
        if isDark {
            let (r, g, b) = CurveMath.darkSurfaceRgb(darkBrightness: darkBrightness)
            ctx.setFillColor(red: r, green: g, blue: b, alpha: 1.0)
        } else {
            ctx.setFillColor(red: 0.945, green: 0.950, blue: 0.965, alpha: 1.0)
        }
        ctx.fillPath()

        ctx.addPath(cardPath)
        if isDark {
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.11)
        } else {
            ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.12)
        }
        ctx.setLineWidth(1.0)
        ctx.strokePath()
        ctx.restoreGState()

        let plot = plotRect(for: viewSize)

        // 2. 4x4 fine grid lines & 0..1 plot boundary
        ctx.saveGState()
        for step in 1...3 {
            let frac = CGFloat(step) / 4.0
            let isCenter = (step == 2)
            let alpha: CGFloat = isDark ? (isCenter ? 0.16 : 0.08) : (isCenter ? 0.14 : 0.07)
            ctx.setStrokeColor(
                red: isDark ? 1.0 : 0.0,
                green: isDark ? 1.0 : 0.0,
                blue: isDark ? 1.0 : 0.0,
                alpha: alpha
            )
            ctx.setLineWidth(1.0)
            let gx = floor(plot.minX + frac * plot.width) + 0.5
            let gy = floor(plot.minY + frac * plot.height) + 0.5
            ctx.move(to: CGPoint(x: gx, y: plot.minY))
            ctx.addLine(to: CGPoint(x: gx, y: plot.maxY))
            ctx.move(to: CGPoint(x: plot.minX, y: gy))
            ctx.addLine(to: CGPoint(x: plot.maxX, y: gy))
            ctx.strokePath()
        }

        // 0..1 boundary box
        ctx.setStrokeColor(
            red: isDark ? 1.0 : 0.0,
            green: isDark ? 1.0 : 0.0,
            blue: isDark ? 1.0 : 0.0,
            alpha: isDark ? 0.18 : 0.16
        )
        ctx.setLineWidth(1.0)
        ctx.stroke(plot.insetBy(dx: 0.5, dy: 0.5))
        ctx.restoreGState()

        // 3. Dashed diagonal y = x reference line
        ctx.saveGState()
        ctx.setStrokeColor(
            red: isDark ? 1.0 : 0.0,
            green: isDark ? 1.0 : 0.0,
            blue: isDark ? 1.0 : 0.0,
            alpha: isDark ? 0.22 : 0.18
        )
        ctx.setLineWidth(1.0)
        ctx.setLineDash(phase: 0.0, lengths: [4.0, 4.0])
        ctx.move(to: CGPoint(x: plot.minX, y: plot.maxY))
        ctx.addLine(to: CGPoint(x: plot.maxX, y: plot.minY))
        ctx.strokePath()
        ctx.restoreGState()

        // 4. Natural cubic spline curve + soft area fill beneath curve
        let samples = CurveMath.sampleCurve(points, totalSegments: 112)
        if samples.count >= 2 {
            let curvePath = CGMutablePath()
            let fillPath = CGMutablePath()
            let firstPt = CGPoint(
                x: plot.minX + CGFloat(samples[0].0) * plot.width,
                y: plot.maxY - CGFloat(samples[0].1) * plot.height
            )
            curvePath.move(to: firstPt)
            fillPath.move(to: CGPoint(x: firstPt.x, y: plot.maxY))
            fillPath.addLine(to: firstPt)
            for s in samples.dropFirst() {
                let p = CGPoint(
                    x: plot.minX + CGFloat(s.0) * plot.width,
                    y: plot.maxY - CGFloat(s.1) * plot.height
                )
                curvePath.addLine(to: p)
                fillPath.addLine(to: p)
            }
            if let last = samples.last {
                fillPath.addLine(to: CGPoint(x: plot.minX + CGFloat(last.0) * plot.width, y: plot.maxY))
            }
            fillPath.closeSubpath()

            // Area fill gradient
            ctx.saveGState()
            ctx.addPath(fillPath)
            ctx.clip()
            let topColor = isDark
                ? CGColor(colorSpace: colorSpace, components: [0.34, 0.67, 1.0, 0.24])!
                : CGColor(colorSpace: colorSpace, components: [0.12, 0.46, 0.92, 0.18])!
            let botColor = isDark
                ? CGColor(colorSpace: colorSpace, components: [0.34, 0.67, 1.0, 0.02])!
                : CGColor(colorSpace: colorSpace, components: [0.12, 0.46, 0.92, 0.02])!
            if let grad = CGGradient(
                colorsSpace: colorSpace,
                colors: [topColor, botColor] as CFArray,
                locations: [0.0, 1.0]
            ) {
                ctx.drawLinearGradient(
                    grad,
                    start: CGPoint(x: plot.minX, y: plot.minY),
                    end: CGPoint(x: plot.minX, y: plot.maxY),
                    options: []
                )
            }
            ctx.restoreGState()

            // Anti-aliased spline stroke
            ctx.saveGState()
            ctx.addPath(curvePath)
            ctx.setLineWidth(2.2)
            ctx.setLineCap(.round)
            ctx.setLineJoin(.round)
            if isDark {
                ctx.setStrokeColor(red: 0.39, green: 0.71, blue: 1.0, alpha: 0.98)
            } else {
                ctx.setStrokeColor(red: 0.11, green: 0.45, blue: 0.92, alpha: 0.98)
            }
            ctx.strokePath()
            ctx.restoreGState()
        }

        // 5. Control points (circle for smooth spline, diamond for `@` C^0 corner)
        for (idx, cp) in points.enumerated() {
            let center = normToView(cp, in: plot)
            let active = (idx == draggingIndex || idx == selectedIndex)
            let hovered = (idx == hoverIndex)
            let emphasized = active || hovered

            if emphasized {
                let haloR: CGFloat = cp.corner ? 10.0 : 9.5
                ctx.saveGState()
                if cp.corner {
                    ctx.setFillColor(red: 1.0, green: 0.66, blue: 0.25, alpha: active ? 0.28 : 0.18)
                } else if isDark {
                    ctx.setFillColor(red: 0.39, green: 0.71, blue: 1.0, alpha: active ? 0.30 : 0.20)
                } else {
                    ctx.setFillColor(red: 0.11, green: 0.45, blue: 0.92, alpha: active ? 0.24 : 0.15)
                }
                ctx.fillEllipse(in: CGRect(
                    x: center.x - haloR,
                    y: center.y - haloR,
                    width: haloR * 2.0,
                    height: haloR * 2.0
                ))
                ctx.restoreGState()
            }

            if cp.corner {
                let r: CGFloat = emphasized ? 6.8 : 5.8
                let diamond = CGMutablePath()
                diamond.move(to: CGPoint(x: center.x, y: center.y - r))
                diamond.addLine(to: CGPoint(x: center.x + r, y: center.y))
                diamond.addLine(to: CGPoint(x: center.x, y: center.y + r))
                diamond.addLine(to: CGPoint(x: center.x - r, y: center.y))
                diamond.closeSubpath()

                ctx.saveGState()
                ctx.addPath(diamond)
                ctx.setFillColor(red: 1.0, green: 0.65, blue: 0.22, alpha: 1.0)
                ctx.fillPath()

                ctx.addPath(diamond)
                ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.85)
                ctx.setLineWidth(2.6)
                ctx.strokePath()

                ctx.addPath(diamond)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
                ctx.setLineWidth(1.3)
                ctx.strokePath()
                ctx.restoreGState()
            } else {
                let r: CGFloat = emphasized ? 5.8 : 4.8
                let rect = CGRect(x: center.x - r, y: center.y - r, width: r * 2.0, height: r * 2.0)

                ctx.saveGState()
                if active {
                    if isDark {
                        ctx.setFillColor(red: 0.46, green: 0.76, blue: 1.0, alpha: 1.0)
                    } else {
                        ctx.setFillColor(red: 0.12, green: 0.46, blue: 0.92, alpha: 1.0)
                    }
                } else if isDark {
                    ctx.setFillColor(red: 0.14, green: 0.16, blue: 0.20, alpha: 1.0)
                } else {
                    ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                }
                ctx.fillEllipse(in: rect)

                ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: isDark ? 0.82 : 0.32)
                ctx.setLineWidth(2.6)
                ctx.strokeEllipse(in: rect)

                if isDark {
                    ctx.setStrokeColor(red: 0.95, green: 0.97, blue: 1.0, alpha: 0.96)
                } else {
                    ctx.setStrokeColor(red: 0.11, green: 0.45, blue: 0.92, alpha: 0.96)
                }
                ctx.setLineWidth(1.5)
                ctx.strokeEllipse(in: rect)
                ctx.restoreGState()
            }
        }

        // 6. Lightweight corner coordinate readout only while dragging
        if let idx = draggingIndex, idx >= 0, idx < points.count {
            let cp = points[idx]
            let label = String(
                format: "%.2f, %.2f%@",
                locale: Locale(identifier: "en_US_POSIX"),
                cp.x,
                cp.y,
                cp.corner ? " @" : ""
            )
            let avoidTopLeft = (cp.x < 0.42 && cp.y > 0.62)
            drawCoordinateBadge(in: ctx, text: label, plot: plot, placeBottomRight: avoidTopLeft)
        }
    }

    private func drawCoordinateBadge(
        in ctx: CGContext,
        text: String,
        plot: CGRect,
        placeBottomRight: Bool
    ) {
        let padX: CGFloat = 6.0
        let padY: CGFloat = 2.5

        #if os(macOS)
        let font = NSFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .medium)
        let fg: NSColor = isDark
            ? NSColor(white: 0.95, alpha: 0.96)
            : NSColor(white: 0.10, alpha: 0.92)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: fg]
        let attr = NSAttributedString(string: text, attributes: attrs)
        let textSize = attr.size()
        #elseif os(iOS)
        let font = UIFont.monospacedDigitSystemFont(ofSize: 11.0, weight: .medium)
        let fg: UIColor = isDark
            ? UIColor(white: 0.95, alpha: 0.96)
            : UIColor(white: 0.10, alpha: 0.92)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: fg]
        let attr = NSAttributedString(string: text, attributes: attrs)
        let textSize = attr.size()
        #else
        return
        #endif

        let badgeW = ceil(textSize.width) + padX * 2.0
        let badgeH = ceil(textSize.height) + padY * 2.0
        let bx = placeBottomRight ? (plot.maxX - badgeW - 6.0) : (plot.minX + 6.0)
        let by = placeBottomRight ? (plot.maxY - badgeH - 6.0) : (plot.minY + 6.0)
        let badgeRect = CGRect(x: bx, y: by, width: badgeW, height: badgeH)
        let badgePath = CGPath(roundedRect: badgeRect, cornerWidth: 4.5, cornerHeight: 4.5, transform: nil)

        ctx.saveGState()
        ctx.addPath(badgePath)
        if isDark {
            ctx.setFillColor(red: 0.08, green: 0.09, blue: 0.12, alpha: 0.84)
        } else {
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.88)
        }
        ctx.fillPath()

        ctx.addPath(badgePath)
        ctx.setStrokeColor(
            red: isDark ? 1.0 : 0.0,
            green: isDark ? 1.0 : 0.0,
            blue: isDark ? 1.0 : 0.0,
            alpha: isDark ? 0.16 : 0.12
        )
        ctx.setLineWidth(0.75)
        ctx.strokePath()
        ctx.restoreGState()

        let textRect = CGRect(
            x: bx + padX,
            y: by + padY,
            width: ceil(textSize.width),
            height: ceil(textSize.height)
        )
        #if os(macOS)
        attr.draw(in: textRect)
        #elseif os(iOS)
        attr.draw(in: textRect)
        #endif
    }
}

// MARK: - macOS AppKit Curve Editor View

#if os(macOS)
@MainActor
private final class MacCurveEditorView: NSView {
    let renderer = CurveEditorRenderer()
    private var trackingArea: NSTrackingArea?

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = trackingArea {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        renderer.draw(in: ctx, viewSize: bounds.size)
    }

    override func mouseMoved(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        if renderer.updateHover(at: pt, viewSize: bounds.size, hitRadius: 11.0) {
            needsDisplay = true
        }
    }

    override func mouseExited(with event: NSEvent) {
        if renderer.updateHover(at: nil, viewSize: bounds.size, hitRadius: 11.0) {
            needsDisplay = true
        }
    }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        let shift = event.modifierFlags.contains(.shift)
        if renderer.handlePointerDown(
            at: pt,
            viewSize: bounds.size,
            hitRadius: 11.0,
            shiftPressed: shift,
            isDoubleClickHint: event.clickCount >= 2
        ) {
            needsDisplay = true
        }
    }

    override func mouseDragged(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        if renderer.handlePointerDrag(to: pt, viewSize: bounds.size) {
            needsDisplay = true
        }
    }

    override func mouseUp(with event: NSEvent) {
        if renderer.handlePointerUp() {
            needsDisplay = true
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        if renderer.handleRightClick(at: pt, viewSize: bounds.size, hitRadius: 11.0) {
            needsDisplay = true
        }
    }
}

private struct MacCurveEditorRepresentable: NSViewRepresentable {
    let props: CurveEditorNativeProps
    let actions: CurveEditorNativeActions
    let dark: Bool

    func makeNSView(context: Context) -> MacCurveEditorView {
        let view = MacCurveEditorView(frame: .zero)
        view.renderer.onCommitted = actions.curveCommitted
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateNSView(_ view: MacCurveEditorView, context: Context) {
        view.renderer.onCommitted = actions.curveCommitted
        if view.renderer.applyProps(props, dark: dark) {
            view.needsDisplay = true
        }
    }
}
#endif

// MARK: - iOS / iPadOS UIKit Curve Editor View

#if os(iOS)
@MainActor
private final class IOSCurveEditorView: UIView {
    let renderer = CurveEditorRenderer()
    private var longPressTimer: Timer?
    private var touchStartPoint: CGPoint = .zero
    private var longPressCandidateIdx: Int? = nil

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        isMultipleTouchEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func cancelLongPress() {
        longPressTimer?.invalidate()
        longPressTimer = nil
        longPressCandidateIdx = nil
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        renderer.draw(in: ctx, viewSize: bounds.size)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first else { return }
        cancelLongPress()
        let pt = t.location(in: self)
        touchStartPoint = pt
        let hitBefore = renderer.hitTestPoint(at: pt, viewSize: bounds.size, hitRadius: 16.0)
        if renderer.handlePointerDown(
            at: pt,
            viewSize: bounds.size,
            hitRadius: 16.0,
            shiftPressed: false,
            isDoubleClickHint: t.tapCount >= 2
        ) {
            setNeedsDisplay()
        }
        // Long-press on an existing interior control point toggles corner `@`.
        if let idx = hitBefore,
           renderer.draggingIndex == idx,
           idx > 0,
           idx < renderer.points.count - 1 {
            longPressCandidateIdx = idx
            longPressTimer = Timer.scheduledTimer(withTimeInterval: 0.45, repeats: false) { [weak self] _ in
                Task { @MainActor in
                    guard let self, let targetIdx = self.longPressCandidateIdx else { return }
                    self.longPressCandidateIdx = nil
                    if self.renderer.toggleCorner(at: targetIdx) {
                        self.setNeedsDisplay()
                    }
                }
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first else { return }
        let pt = t.location(in: self)
        if hypot(pt.x - touchStartPoint.x, pt.y - touchStartPoint.y) > 6.0 {
            cancelLongPress()
        }
        if renderer.handlePointerDrag(to: pt, viewSize: bounds.size) {
            setNeedsDisplay()
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        cancelLongPress()
        if renderer.handlePointerUp() {
            setNeedsDisplay()
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        cancelLongPress()
        if renderer.handlePointerUp() {
            setNeedsDisplay()
        }
    }
}

private struct IOSCurveEditorRepresentable: UIViewRepresentable {
    let props: CurveEditorNativeProps
    let actions: CurveEditorNativeActions
    let dark: Bool

    func makeUIView(context: Context) -> IOSCurveEditorView {
        let view = IOSCurveEditorView(frame: .zero)
        view.renderer.onCommitted = actions.curveCommitted
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateUIView(_ view: IOSCurveEditorView, context: Context) {
        view.renderer.onCommitted = actions.curveCommitted
        if view.renderer.applyProps(props, dark: dark) {
            view.setNeedsDisplay()
        }
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: curve_editor`)

struct CurveEditorNativeView: View {
    let props: CurveEditorNativeProps
    let actions: CurveEditorNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacCurveEditorRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity)
            .frame(height: 180)
        #elseif os(iOS)
        IOSCurveEditorRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity)
            .frame(height: 180)
        #else
        Color.clear
            .frame(height: 180)
        #endif
    }
}
