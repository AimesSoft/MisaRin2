import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

// MARK: - Monochrome Darkroom Palette Interpolation

private struct PressureLabRgb: Equatable {
    let r: Double
    let g: Double
    let b: Double

    static func fromPacked(_ rgb: UInt32) -> PressureLabRgb {
        PressureLabRgb(
            r: Double((rgb >> 16) & 0xFF) / 255.0,
            g: Double((rgb >> 8) & 0xFF) / 255.0,
            b: Double(rgb & 0xFF) / 255.0
        )
    }

    func mix(_ other: PressureLabRgb, _ t: Double) -> PressureLabRgb {
        let k = min(max(t, 0.0), 1.0)
        return PressureLabRgb(
            r: r + (other.r - r) * k,
            g: g + (other.g - g) * k,
            b: b + (other.b - b) * k
        )
    }

    func luminance() -> Double {
        func linear(_ v: Double) -> Double {
            v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    func contrast(_ other: PressureLabRgb) -> Double {
        let a = luminance()
        let b = other.luminance()
        return (max(a, b) + 0.05) / (min(a, b) + 0.05)
    }

    var swiftUIColor: Color {
        Color(.sRGB, red: r, green: g, blue: b, opacity: 1.0)
    }

    func swiftUIColor(alpha: Double) -> Color {
        Color(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }

    func setFill(in ctx: CGContext, alpha: CGFloat = 1.0) {
        ctx.setFillColor(red: CGFloat(r), green: CGFloat(g), blue: CGFloat(b), alpha: alpha)
    }

    func setStroke(in ctx: CGContext, alpha: CGFloat = 1.0) {
        ctx.setStrokeColor(red: CGFloat(r), green: CGFloat(g), blue: CGFloat(b), alpha: alpha)
    }

    static func gray(_ byte: Double) -> PressureLabRgb {
        let v = min(max(byte / 255.0, 0.0), 1.0)
        return PressureLabRgb(r: v, g: v, b: v)
    }

    static func rgb255(_ r: Double, _ g: Double, _ b: Double) -> PressureLabRgb {
        PressureLabRgb(r: r / 255.0, g: g / 255.0, b: b / 255.0)
    }
}

private func pressureLabResolveColorRGBA(_ color: Color, dark: Bool) -> (rgb: UInt32, alpha: Double) {
    var red = 0.0
    var green = 0.0
    var blue = 0.0
    var alpha = 0.0
    #if os(macOS)
    let resolve: () -> Void = {
        guard let c = NSColor(color).usingColorSpace(.sRGB) else { return }
        red = Double(c.redComponent)
        green = Double(c.greenComponent)
        blue = Double(c.blueComponent)
        alpha = Double(c.alphaComponent)
    }
    if let appearance = NSAppearance(named: dark ? .darkAqua : .aqua) {
        appearance.performAsCurrentDrawingAppearance { resolve() }
    } else {
        resolve()
    }
    #elseif os(watchOS)
    var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
    if UIColor(color).getRed(&r, green: &g, blue: &b, alpha: &a) {
        red = Double(r)
        green = Double(g)
        blue = Double(b)
        alpha = Double(a)
    }
    #else
    let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
    let uiColor = UIColor(color).resolvedColor(with: traits)
    var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
    if uiColor.getRed(&r, green: &g, blue: &b, alpha: &a) {
        red = Double(r)
        green = Double(g)
        blue = Double(b)
        alpha = Double(a)
    }
    #endif
    let ri = UInt32((min(max(red, 0.0), 1.0) * 255.0).rounded())
    let gi = UInt32((min(max(green, 0.0), 1.0) * 255.0).rounded())
    let bi = UInt32((min(max(blue, 0.0), 1.0) * 255.0).rounded())
    return ((ri << 16) | (gi << 8) | bi, min(max(alpha, 0.0), 1.0))
}

private func pressureLabMixPacked(_ a: UInt32, _ b: UInt32, _ t: Double) -> UInt32 {
    let clampedT = min(max(t, 0.0), 1.0)
    func channel(_ x: UInt32, _ y: UInt32) -> UInt32 {
        let value = (Double(x) + (Double(y) - Double(x)) * clampedT).rounded()
        return min(max(UInt32(max(0.0, value)), 0), 255)
    }
    return (channel((a >> 16) & 0xFF, (b >> 16) & 0xFF) << 16)
        | (channel((a >> 8) & 0xFF, (b >> 8) & 0xFF) << 8)
        | channel(a & 0xFF, b & 0xFF)
}

private func pressureLabOverPacked(_ fg: (rgb: UInt32, alpha: Double), over bg: UInt32) -> UInt32 {
    pressureLabMixPacked(bg, fg.rgb, fg.alpha)
}

private struct PressureLabPalette: Equatable {
    let surfaceCanvas: PressureLabRgb
    let surfacePanel: PressureLabRgb
    let surfaceRaised: PressureLabRgb
    let selectionBg: PressureLabRgb
    let controlBorder: PressureLabRgb
    let divider: PressureLabRgb
    let accent: PressureLabRgb
    let onAccent: PressureLabRgb
    let textPrimary: PressureLabRgb
    let textSecondary: PressureLabRgb
    let textMuted: PressureLabRgb

    static func fromTheme(_ theme: BernNativeTheme, dark: Bool) -> PressureLabPalette {
        let baseBg: UInt32 = dark ? 0x1E1F25 : 0xF7F7FA
        let surfacePacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("surface.canvas"), dark: dark),
            over: baseBg
        )
        let panelPacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("surface.panel"), dark: dark),
            over: surfacePacked
        )
        let accentPacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("accent"), dark: dark),
            over: panelPacked
        )
        let borderPacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("control.border"), dark: dark),
            over: panelPacked
        )
        let textPrimaryPacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("text.primary"), dark: dark),
            over: panelPacked
        )
        let textSecondaryPacked = pressureLabOverPacked(
            pressureLabResolveColorRGBA(theme.role("text.secondary"), dark: dark),
            over: panelPacked
        )

        let raisedPacked = dark
            ? pressureLabMixPacked(panelPacked, textPrimaryPacked, 0.05)
            : pressureLabMixPacked(panelPacked, 0xFFFFFF, 0.55)
        let selectionPacked = pressureLabMixPacked(panelPacked, accentPacked, dark ? 0.17 : 0.08)
        let dividerPacked = pressureLabMixPacked(surfacePacked, borderPacked, 0.55)
        let mutedPacked = pressureLabMixPacked(textSecondaryPacked, surfacePacked, 0.35)

        let accent = PressureLabRgb.fromPacked(accentPacked)
        let onDark = PressureLabRgb.rgb255(28, 28, 30)
        let onLight = PressureLabRgb.rgb255(248, 248, 250)
        let onAccent = accent.contrast(onDark) >= accent.contrast(onLight) ? onDark : onLight

        return PressureLabPalette(
            surfaceCanvas: PressureLabRgb.fromPacked(surfacePacked),
            surfacePanel: PressureLabRgb.fromPacked(panelPacked),
            surfaceRaised: PressureLabRgb.fromPacked(raisedPacked),
            selectionBg: PressureLabRgb.fromPacked(selectionPacked),
            controlBorder: PressureLabRgb.fromPacked(borderPacked),
            divider: PressureLabRgb.fromPacked(dividerPacked),
            accent: accent,
            onAccent: onAccent,
            textPrimary: PressureLabRgb.fromPacked(textPrimaryPacked),
            textSecondary: PressureLabRgb.fromPacked(textSecondaryPacked),
            textMuted: PressureLabRgb.fromPacked(mutedPacked)
        )
    }

    static func fallback() -> PressureLabPalette {
        PressureLabPalette(
            surfaceCanvas: .rgb255(40, 40, 40),
            surfacePanel: .rgb255(50, 50, 50),
            surfaceRaised: .rgb255(58, 58, 58),
            selectionBg: .rgb255(78, 78, 78),
            controlBorder: .rgb255(86, 86, 86),
            divider: .rgb255(66, 66, 66),
            accent: .rgb255(234, 234, 234),
            onAccent: .rgb255(30, 30, 30),
            textPrimary: .rgb255(236, 236, 236),
            textSecondary: .rgb255(188, 188, 188),
            textMuted: .rgb255(126, 126, 126)
        )
    }
}

// MARK: - Shared Pressure Math & Stroke Model

private enum PressureLabNib: Int, CaseIterable {
    case pencil = 0
    case cel = 1
    case ink = 2

    var widthRange: (min: Double, max: Double) {
        switch self {
        case .pencil: return (0.6, 6.2)
        case .cel: return (0.6, 14.5)
        case .ink: return (0.6, 20.0)
        }
    }
}

private struct PressureStrokePoint {
    var nx: Double
    var ny: Double
    var raw: Double
    var tiltDeg: Double
}

private struct PressureStroke {
    var nib: PressureLabNib
    var isDemo: Bool
    var points: [PressureStrokePoint]
}

private enum PressureLabMath {
    static let gammaMin: Double = 0.25
    static let gammaMax: Double = 3.20
    static let posixLocale = Locale(identifier: "en_US_POSIX")

    static func clamp(_ v: Double, _ lo: Double, _ hi: Double) -> Double {
        if !v.isFinite { return lo }
        return min(max(v, lo), hi)
    }

    static func snapGamma(_ v: Double) -> Double {
        let c = clamp(v, gammaMin, gammaMax)
        return (c * 100.0).rounded() / 100.0
    }

    static func mapPressure(raw: Double, gamma: Double, enabled: Bool) -> Double {
        let r = clamp(raw, 0.0, 1.0)
        if !enabled { return 1.0 }
        return pow(r, clamp(gamma, gammaMin, gammaMax))
    }

    static func widthFor(mapped: Double, nib: PressureLabNib) -> Double {
        let range = nib.widthRange
        return range.min + (range.max - range.min) * clamp(mapped, 0.0, 1.0)
    }

    static func format(_ fmt: String, _ args: CVarArg...) -> String {
        String(format: fmt, locale: posixLocale, arguments: args)
    }

    static func makeDemoStroke(nib: PressureLabNib) -> PressureStroke {
        let count = 110
        var pts: [PressureStrokePoint] = []
        pts.reserveCapacity(count + 1)
        for i in 0...count {
            let t = Double(i) / Double(count)
            let nx = 0.10 + 0.80 * t
            let ny = 0.53 - 0.25 * sin(t * Double.pi * 1.92) + 0.03 * cos(t * Double.pi * 3.0)
            let env = pow(sin(t * Double.pi), 1.35)
            let swell = 0.62 + 0.38 * sin(t * Double.pi * 2.15 - 0.25)
            let raw = clamp(env * swell * 1.18, 0.015, 0.99)
            pts.append(PressureStrokePoint(nx: nx, ny: ny, raw: raw, tiltDeg: 0.0))
        }
        return PressureStroke(nib: nib, isDemo: true, points: pts)
    }

    static func drawStrokeSegment(
        in ctx: CGContext,
        p0: PressureStrokePoint,
        p1: PressureStrokePoint,
        viewSize: CGSize,
        nib: PressureLabNib,
        gamma: Double,
        pressureEnabled: Bool
    ) {
        let x0 = p0.nx * Double(viewSize.width)
        let y0 = p0.ny * Double(viewSize.height)
        let x1 = p1.nx * Double(viewSize.width)
        let y1 = p1.ny * Double(viewSize.height)
        let m0 = mapPressure(raw: p0.raw, gamma: gamma, enabled: pressureEnabled)
        let m1 = mapPressure(raw: p1.raw, gamma: gamma, enabled: pressureEnabled)
        let w0 = widthFor(mapped: m0, nib: nib)
        let w1 = widthFor(mapped: m1, nib: nib)

        let dx = x1 - x0
        let dy = y1 - y0
        let dist = hypot(dx, dy)
        let steps = max(1, Int(ceil(dist / 1.4)))

        for i in 0...steps {
            let t = Double(i) / Double(steps)
            let x = x0 + dx * t
            let y = y0 + dy * t
            let w = w0 + (w1 - w0) * t
            let m = m0 + (m1 - m0) * t

            switch nib {
            case .pencil:
                let alpha = CGFloat(0.20 + m * 0.72)
                let r = CGFloat(w * 0.5)
                ctx.setFillColor(red: 26.0 / 255.0, green: 26.0 / 255.0, blue: 28.0 / 255.0, alpha: alpha)
                ctx.fillEllipse(in: CGRect(x: CGFloat(x) - r, y: CGFloat(y) - r, width: r * 2.0, height: r * 2.0))
                let rawGrain = sin(x * 12.9898 + y * 78.233) * 43758.5453
                let grain = rawGrain.truncatingRemainder(dividingBy: 1.0)
                if abs(grain) > 0.35 {
                    ctx.setFillColor(red: 40.0 / 255.0, green: 40.0 / 255.0, blue: 44.0 / 255.0, alpha: alpha * 0.45)
                    ctx.fill(CGRect(x: CGFloat(x + grain * w * 0.6), y: CGFloat(y - grain * w * 0.5), width: 1.1, height: 1.1))
                }
            case .ink:
                let haloR = CGFloat(w * 0.58)
                ctx.setFillColor(red: 12.0 / 255.0, green: 12.0 / 255.0, blue: 14.0 / 255.0, alpha: 0.12)
                ctx.fillEllipse(in: CGRect(x: CGFloat(x) - haloR, y: CGFloat(y) - haloR, width: haloR * 2.0, height: haloR * 2.0))
                let coreR = CGFloat(w * 0.48)
                ctx.setFillColor(red: 13.0 / 255.0, green: 13.0 / 255.0, blue: 15.0 / 255.0, alpha: 1.0)
                ctx.fillEllipse(in: CGRect(x: CGFloat(x) - coreR, y: CGFloat(y) - coreR, width: coreR * 2.0, height: coreR * 2.0))
            case .cel:
                let r = CGFloat(w * 0.5)
                ctx.setFillColor(red: 17.0 / 255.0, green: 17.0 / 255.0, blue: 19.0 / 255.0, alpha: 1.0)
                ctx.fillEllipse(in: CGRect(x: CGFloat(x) - r, y: CGFloat(y) - r, width: r * 2.0, height: r * 2.0))
            }
        }
    }
}

// MARK: - Shared Reactive State Controller

@MainActor
private final class PressureLabController: ObservableObject {
    @Published var gamma: Double = 1.00
    @Published var selectedNib: PressureLabNib = .cel
    @Published var telRaw: Double = 0.62
    @Published var telMapped: Double = 0.62
    @Published var telWidth: Double = 9.2
    @Published var telTiltDeg: Double = 0.0

    var palette: PressureLabPalette = PressureLabPalette.fallback()
    var pressureEnabled: Bool = true
    var simulatePressure: Bool = false

    var isDraggingCurve: Bool = false
    var isHoveringCurve: Bool = false
    var liveRaw: Double? = nil
    var liveMapped: Double? = nil

    var strokes: [PressureStroke] = [PressureLabMath.makeDemoStroke(nib: .cel)]
    var activeStrokeIndex: Int? = nil

    var onSetGamma: (@MainActor (Double) -> Void)?
    var onDiagEntry: (@MainActor (String) -> Void)?

    var onNeedsRedrawCurve: (@MainActor () -> Void)?
    var onNeedsRedrawPaper: (@MainActor () -> Void)?

    private var lastGammaDispatchTime: CFAbsoluteTime = 0.0
    private var lastDispatchedGamma: Double = -1.0
    private var lastTelemetryUpdateTime: CFAbsoluteTime = 0.0
    private var lastRawForTelemetry: Double = 0.62

    init() {
        refreshTelemetry(raw: 0.62, tiltDeg: 0.0, force: true)
    }

    func syncPalette(_ next: PressureLabPalette) {
        if palette != next {
            palette = next
            onNeedsRedrawCurve?()
        }
    }

    func syncFromProps(_ props: PressureLabNativeProps) {
        var curveDirty = false
        var paperDirty = false

        if self.pressureEnabled != props.pressureEnabled {
            self.pressureEnabled = props.pressureEnabled
            curveDirty = true
            paperDirty = true
            refreshTelemetry(raw: lastRawForTelemetry, tiltDeg: telTiltDeg, force: true)
        }
        self.simulatePressure = props.simulatePressure

        let incomingGamma = PressureLabMath.snapGamma(props.curveGamma)
        if !isDraggingCurve && abs(incomingGamma - gamma) > 1e-4 {
            gamma = incomingGamma
            lastDispatchedGamma = incomingGamma
            curveDirty = true
            paperDirty = true
            refreshTelemetry(raw: lastRawForTelemetry, tiltDeg: telTiltDeg, force: true)
        }

        if curveDirty { onNeedsRedrawCurve?() }
        if paperDirty { onNeedsRedrawPaper?() }
    }

    func setGammaInteractive(_ value: Double, forceCommit: Bool) {
        let next = PressureLabMath.snapGamma(value)
        if abs(next - gamma) > 1e-5 {
            gamma = next
            refreshTelemetry(raw: lastRawForTelemetry, tiltDeg: telTiltDeg, force: true)
            onNeedsRedrawCurve?()
            onNeedsRedrawPaper?()
        }
        let now = CFAbsoluteTimeGetCurrent()
        if forceCommit || (abs(next - lastDispatchedGamma) > 1e-5 && (now - lastGammaDispatchTime) >= 0.025) {
            lastDispatchedGamma = next
            lastGammaDispatchTime = now
            onSetGamma?(next)
        }
    }

    func selectNib(_ nib: PressureLabNib) {
        guard selectedNib != nib else { return }
        selectedNib = nib
        if strokes.count == 1 && strokes[0].isDemo {
            strokes[0].nib = nib
            onNeedsRedrawPaper?()
        }
        refreshTelemetry(raw: lastRawForTelemetry, tiltDeg: telTiltDeg, force: true)
    }

    func redrawStrokes() {
        if strokes.isEmpty {
            strokes = [PressureLabMath.makeDemoStroke(nib: selectedNib)]
            refreshTelemetry(raw: 0.62, tiltDeg: 0.0, force: true)
        } else {
            for i in strokes.indices where strokes[i].isDemo {
                strokes[i].nib = selectedNib
            }
        }
        onNeedsRedrawPaper?()
    }

    func clearStrokes() {
        strokes.removeAll()
        activeStrokeIndex = nil
        liveRaw = nil
        liveMapped = nil
        lastRawForTelemetry = 0.0
        telRaw = 0.0
        telMapped = 0.0
        telWidth = 0.0
        telTiltDeg = 0.0
        onNeedsRedrawCurve?()
        onNeedsRedrawPaper?()
    }

    func refreshTelemetry(raw: Double, tiltDeg: Double, force: Bool) {
        let r = PressureLabMath.clamp(raw, 0.0, 1.0)
        let m = r > 0.0 ? PressureLabMath.mapPressure(raw: r, gamma: gamma, enabled: pressureEnabled) : 0.0
        let w = r > 0.0 ? PressureLabMath.widthFor(mapped: m, nib: selectedNib) : 0.0
        lastRawForTelemetry = r

        let now = CFAbsoluteTimeGetCurrent()
        if !force && (now - lastTelemetryUpdateTime) < 0.028 {
            return
        }
        lastTelemetryUpdateTime = now
        telRaw = r
        telMapped = m
        telWidth = w
        telTiltDeg = tiltDeg.isFinite ? tiltDeg : 0.0
    }

    func setLiveTracking(raw: Double?, mapped: Double?) {
        liveRaw = raw
        liveMapped = mapped
        onNeedsRedrawCurve?()
    }

    func emitDiag(kind: String, x: Double, y: Double, raw: Double, mapped: Double, tiltDeg: Double, rollDeg: Double? = nil) {
        let base = PressureLabMath.format(
            "STYLUS %@ (%.1f,%.1f) p=%.2f->%.2f tilt=%d°",
            kind,
            x,
            y,
            PressureLabMath.clamp(raw, 0.0, 1.0),
            PressureLabMath.clamp(mapped, 0.0, 1.0),
            Int(tiltDeg.rounded())
        )
        let entry: String
        if let roll = rollDeg, roll.isFinite {
            entry = base + PressureLabMath.format(" roll=%d°", Int(roll.rounded()))
        } else {
            entry = base
        }
        onDiagEntry?(entry)
    }
}

// MARK: - CoreGraphics Curve Stage Renderer

private enum CurveStagePainter {
    static let padLeft: CGFloat = 26.0
    static let padRight: CGFloat = 14.0
    static let padTop: CGFloat = 14.0
    static let padBottom: CGFloat = 22.0

    static func plotRect(for size: CGSize) -> CGRect {
        let w = max(24.0, size.width - padLeft - padRight)
        let h = max(24.0, size.height - padTop - padBottom)
        return CGRect(x: padLeft, y: padTop, width: w, height: h)
    }

    static func gammaFromPoint(_ pt: CGPoint, viewSize: CGSize) -> Double {
        let plot = plotRect(for: viewSize)
        let nx = PressureLabMath.clamp(Double((pt.x - plot.minX) / max(1.0, plot.width)), 0.12, 0.88)
        let ny = PressureLabMath.clamp(Double(1.0 - (pt.y - plot.minY) / max(1.0, plot.height)), 0.03, 0.97)
        let computed = log(ny) / log(nx)
        return PressureLabMath.snapGamma(computed)
    }

    @MainActor
    static func draw(in ctx: CGContext, viewSize: CGSize, controller: PressureLabController) {
        guard viewSize.width > 8.0, viewSize.height > 8.0 else { return }
        let pal = controller.palette
        let gamma = controller.gamma
        let plot = plotRect(for: viewSize)

        // Background
        pal.surfaceCanvas.setFill(in: ctx, alpha: 1.0)
        ctx.fill(CGRect(origin: .zero, size: viewSize))

        // 4x4 interior grid lines
        ctx.saveGState()
        pal.divider.setStroke(in: ctx, alpha: 1.0)
        ctx.setLineWidth(1.0)
        for step in 1...3 {
            let f = CGFloat(step) / 4.0
            let gx = floor(plot.minX + f * plot.width) + 0.5
            let gy = floor(plot.minY + f * plot.height) + 0.5
            ctx.move(to: CGPoint(x: gx, y: plot.minY))
            ctx.addLine(to: CGPoint(x: gx, y: plot.maxY))
            ctx.move(to: CGPoint(x: plot.minX, y: gy))
            ctx.addLine(to: CGPoint(x: plot.maxX, y: gy))
        }
        ctx.strokePath()

        // Plot boundary rect
        pal.controlBorder.setStroke(in: ctx, alpha: 1.0)
        ctx.setLineWidth(1.0)
        ctx.stroke(CGRect(
            x: floor(plot.minX) + 0.5,
            y: floor(plot.minY) + 0.5,
            width: floor(plot.width),
            height: floor(plot.height)
        ))
        ctx.restoreGState()

        func mapXY(_ x: Double, _ y: Double) -> CGPoint {
            CGPoint(
                x: plot.minX + CGFloat(x) * plot.width,
                y: plot.maxY - CGFloat(y) * plot.height
            )
        }

        // Diagonal y = x reference line
        ctx.saveGState()
        pal.textMuted.setStroke(in: ctx, alpha: 0.65)
        ctx.setLineWidth(1.0)
        ctx.setLineDash(phase: 0.0, lengths: [4.0, 4.0])
        ctx.move(to: mapXY(0.0, 0.0))
        ctx.addLine(to: mapXY(1.0, 1.0))
        ctx.strokePath()
        ctx.restoreGState()

        // Curve area fill + 2px stroke
        let steps = 64
        let curvePath = CGMutablePath()
        let fillPath = CGMutablePath()
        let origin = mapXY(0.0, 0.0)
        curvePath.move(to: origin)
        fillPath.move(to: origin)
        for i in 1...steps {
            let x = Double(i) / Double(steps)
            let y = pow(x, gamma)
            let pt = mapXY(x, y)
            curvePath.addLine(to: pt)
            fillPath.addLine(to: pt)
        }
        fillPath.addLine(to: mapXY(1.0, 0.0))
        fillPath.closeSubpath()

        ctx.saveGState()
        ctx.addPath(fillPath)
        pal.accent.setFill(in: ctx, alpha: 0.09)
        ctx.fillPath()

        ctx.addPath(curvePath)
        pal.accent.setStroke(in: ctx, alpha: 1.0)
        ctx.setLineWidth(2.0)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.strokePath()
        ctx.restoreGState()

        // Interactive control handle at x = 0.5
        let handleY = pow(0.5, gamma)
        let hp = mapXY(0.5, handleY)
        ctx.saveGState()
        pal.textMuted.setStroke(in: ctx, alpha: 0.50)
        ctx.setLineWidth(1.0)
        ctx.setLineDash(phase: 0.0, lengths: [2.0, 3.0])
        ctx.move(to: CGPoint(x: hp.x, y: plot.minY))
        ctx.addLine(to: CGPoint(x: hp.x, y: plot.maxY))
        ctx.move(to: CGPoint(x: plot.minX, y: hp.y))
        ctx.addLine(to: CGPoint(x: plot.maxX, y: hp.y))
        ctx.strokePath()
        ctx.restoreGState()

        if controller.isDraggingCurve || controller.isHoveringCurve {
            let haloR: CGFloat = controller.isDraggingCurve ? 11.0 : 9.5
            ctx.saveGState()
            pal.accent.setFill(in: ctx, alpha: controller.isDraggingCurve ? 0.18 : 0.11)
            ctx.fillEllipse(in: CGRect(x: hp.x - haloR, y: hp.y - haloR, width: haloR * 2.0, height: haloR * 2.0))
            ctx.restoreGState()
        }

        let ringR: CGFloat = 6.5
        ctx.saveGState()
        pal.surfaceCanvas.setFill(in: ctx, alpha: 1.0)
        ctx.fillEllipse(in: CGRect(x: hp.x - ringR, y: hp.y - ringR, width: ringR * 2.0, height: ringR * 2.0))
        pal.accent.setStroke(in: ctx, alpha: 1.0)
        ctx.setLineWidth(2.0)
        ctx.strokeEllipse(in: CGRect(x: hp.x - ringR, y: hp.y - ringR, width: ringR * 2.0, height: ringR * 2.0))
        let dotR: CGFloat = 2.2
        pal.accent.setFill(in: ctx, alpha: 1.0)
        ctx.fillEllipse(in: CGRect(x: hp.x - dotR, y: hp.y - dotR, width: dotR * 2.0, height: dotR * 2.0))
        ctx.restoreGState()

        // Live stylus tracking dot & projection hairlines
        if let raw = controller.liveRaw, let mapped = controller.liveMapped {
            let tp = mapXY(PressureLabMath.clamp(raw, 0.0, 1.0), PressureLabMath.clamp(mapped, 0.0, 1.0))
            ctx.saveGState()
            pal.accent.setStroke(in: ctx, alpha: 0.60)
            ctx.setLineWidth(1.0)
            ctx.setLineDash(phase: 0.0, lengths: [3.0, 2.0])
            ctx.move(to: tp)
            ctx.addLine(to: CGPoint(x: tp.x, y: plot.maxY))
            ctx.move(to: CGPoint(x: plot.minX, y: tp.y))
            ctx.addLine(to: tp)
            ctx.strokePath()
            ctx.restoreGState()

            ctx.saveGState()
            pal.accent.setFill(in: ctx, alpha: 0.22)
            ctx.fillEllipse(in: CGRect(x: tp.x - 8.0, y: tp.y - 8.0, width: 16.0, height: 16.0))
            pal.accent.setFill(in: ctx, alpha: 1.0)
            ctx.fillEllipse(in: CGRect(x: tp.x - 3.5, y: tp.y - 3.5, width: 7.0, height: 7.0))
            ctx.restoreGState()
        }

        // Minimal tabular monospace axis ticks
        drawAxisTicks(plot: plot, viewSize: viewSize, pal: pal)
    }

    private static func drawAxisTicks(plot: CGRect, viewSize: CGSize, pal: PressureLabPalette) {
        #if os(macOS)
        let font = NSFont.monospacedSystemFont(ofSize: 10.0, weight: .regular)
        let fg = NSColor(srgbRed: CGFloat(pal.textMuted.r), green: CGFloat(pal.textMuted.g), blue: CGFloat(pal.textMuted.b), alpha: 1.0)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: fg]
        func drawText(_ s: String, x: CGFloat, y: CGFloat, align: Int) {
            let attr = NSAttributedString(string: s, attributes: attrs)
            let sz = attr.size()
            let dx: CGFloat = align == 2 ? (x - sz.width) : (align == 1 ? (x - sz.width * 0.5) : x)
            attr.draw(at: CGPoint(x: dx, y: y - sz.height * 0.5))
        }
        #elseif os(iOS)
        let font = UIFont.monospacedSystemFont(ofSize: 10.0, weight: .regular)
        let fg = UIColor(red: CGFloat(pal.textMuted.r), green: CGFloat(pal.textMuted.g), blue: CGFloat(pal.textMuted.b), alpha: 1.0)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: fg]
        func drawText(_ s: String, x: CGFloat, y: CGFloat, align: Int) {
            let attr = NSAttributedString(string: s, attributes: attrs)
            let sz = attr.size()
            let dx: CGFloat = align == 2 ? (x - sz.width) : (align == 1 ? (x - sz.width * 0.5) : x)
            attr.draw(at: CGPoint(x: dx, y: y - sz.height * 0.5))
        }
        #else
        return
        #endif

        // Y-axis ticks (right-aligned)
        drawText("0", x: plot.minX - 5.0, y: plot.maxY, align: 2)
        drawText(".5", x: plot.minX - 5.0, y: plot.minY + plot.height * 0.5, align: 2)
        drawText("1", x: plot.minX - 5.0, y: plot.minY + 3.0, align: 2)

        // X-axis ticks
        let bottomY = min(viewSize.height - 9.0, plot.maxY + 12.0)
        drawText("0.0", x: plot.minX, y: bottomY, align: 0)
        drawText("0.5", x: plot.minX + plot.width * 0.5, y: bottomY, align: 1)
        drawText("1.0", x: plot.maxX, y: bottomY, align: 2)
    }
}

// MARK: - macOS AppKit Interactive Views (Curve Stage + Live Stylus Paper Pad)

#if os(macOS)
@MainActor
private final class MacPressureCurveView: NSView {
    weak var controller: PressureLabController?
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
            options: [.mouseEnteredAndExited, .mouseMoved, .activeInKeyWindow, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext, let controller else { return }
        CurveStagePainter.draw(in: ctx, viewSize: bounds.size, controller: controller)
    }

    override func mouseEntered(with event: NSEvent) {
        controller?.isHoveringCurve = true
        NSCursor.crosshair.set()
        needsDisplay = true
    }

    override func mouseExited(with event: NSEvent) {
        controller?.isHoveringCurve = false
        NSCursor.arrow.set()
        needsDisplay = true
    }

    override func mouseDown(with event: NSEvent) {
        guard let controller else { return }
        controller.isDraggingCurve = true
        let pt = convert(event.locationInWindow, from: nil)
        let g = CurveStagePainter.gammaFromPoint(pt, viewSize: bounds.size)
        controller.setGammaInteractive(g, forceCommit: false)
        needsDisplay = true
    }

    override func mouseDragged(with event: NSEvent) {
        guard let controller, controller.isDraggingCurve else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let g = CurveStagePainter.gammaFromPoint(pt, viewSize: bounds.size)
        controller.setGammaInteractive(g, forceCommit: false)
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let controller, controller.isDraggingCurve else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let g = CurveStagePainter.gammaFromPoint(pt, viewSize: bounds.size)
        controller.isDraggingCurve = false
        controller.setGammaInteractive(g, forceCommit: true)
        needsDisplay = true
    }

    override func scrollWheel(with event: NSEvent) {
        guard let controller else { return }
        let dy = event.scrollingDeltaY
        if abs(dy) < 0.01 { return }
        let step: Double = dy > 0 ? -0.05 : 0.05
        controller.setGammaInteractive(controller.gamma + step, forceCommit: true)
    }
}

private struct MacPressureCurveRepresentable: NSViewRepresentable {
    let controller: PressureLabController
    let palette: PressureLabPalette

    func makeNSView(context: Context) -> MacPressureCurveView {
        let view = MacPressureCurveView(frame: .zero)
        view.controller = controller
        controller.palette = palette
        controller.onNeedsRedrawCurve = { [weak view] in
            view?.needsDisplay = true
        }
        return view
    }

    func updateNSView(_ view: MacPressureCurveView, context: Context) {
        view.controller = controller
        controller.palette = palette
        controller.onNeedsRedrawCurve = { [weak view] in
            view?.needsDisplay = true
        }
        view.needsDisplay = true
    }
}

@MainActor
private final class MacPressurePaperView: NSView {
    weak var controller: PressureLabController?
    private var trackingArea: NSTrackingArea?

    private var isTabletProximityActive = false
    private var activeStrokeIsStylus = false
    private var lastStylusPressure: Double = 0.0
    private var simSmoothPressure: Double = 0.16
    private var strokeStartTime: CFAbsoluteTime = 0.0
    private var lastPoint: CGPoint = .zero
    private var lastPointTime: CFAbsoluteTime = 0.0
    private var peakRaw: Double = 0.0
    private var peakTiltDeg: Double = 0.0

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
            options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func mouseEntered(with event: NSEvent) {
        NSCursor.crosshair.set()
    }

    override func mouseExited(with event: NSEvent) {
        NSCursor.arrow.set()
    }

    override func tabletProximity(with event: NSEvent) {
        isTabletProximityActive = event.isEnteringProximity
    }

    override func tabletPoint(with event: NSEvent) {
        if event.pressure > 0.0 {
            lastStylusPressure = PressureLabMath.clamp(Double(event.pressure), 0.01, 1.0)
        }
    }

    private func isStylusEvent(_ event: NSEvent) -> Bool {
        if event.subtype == .tabletPoint || event.subtype == .tabletProximity {
            let dev = event.pointingDeviceType
            return dev == .pen || dev == .eraser || dev == .cursor || isTabletProximityActive
        }
        return isTabletProximityActive || activeStrokeIsStylus
    }

    private func resolveSample(
        for event: NSEvent,
        isDown: Bool,
        dist: Double,
        dtMs: Double,
        controller: PressureLabController
    ) -> (raw: Double, tiltDeg: Double) {
        let isStylus = isStylusEvent(event)
        if isStylus {
            var raw = PressureLabMath.clamp(Double(event.pressure), 0.0, 1.0)
            if !isDown && event.subtype != .tabletPoint && raw <= 0.0001 && lastStylusPressure > 0.0001 {
                raw = lastStylusPressure
            } else if raw > 0.0001 || event.subtype == .tabletPoint {
                lastStylusPressure = max(0.01, raw)
            }
            let finalRaw = max(0.01, raw > 0.0001 ? raw : (lastStylusPressure > 0.0001 ? lastStylusPressure : 0.18))
            let tx = Double(event.tilt.x) * 60.0
            let ty = Double(event.tilt.y) * 60.0
            let tiltDeg = PressureLabMath.clamp(hypot(tx, ty), 0.0, 90.0)
            return (finalRaw, tiltDeg)
        }

        // Mouse / trackpad pressure synthesis
        if !controller.pressureEnabled && !controller.simulatePressure {
            return (1.0, 0.0)
        }
        if isDown {
            simSmoothPressure = 0.16
            return (0.18, 0.0)
        }
        let speed = dist / max(8.0, dtMs)
        let elapsedMs = (CFAbsoluteTimeGetCurrent() - strokeStartTime) * 1000.0
        let rampIn = min(1.0, elapsedMs / 110.0)
        let k = controller.simulatePressure ? 1.55 : 1.05
        let speedFactor = exp(-speed * k)
        let target = PressureLabMath.clamp((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn), 0.08, 0.96)
        simSmoothPressure = simSmoothPressure * 0.65 + target * 0.35
        return (simSmoothPressure, 0.0)
    }

    override func mouseDown(with event: NSEvent) {
        guard let controller, bounds.width > 4.0, bounds.height > 4.0 else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let now = CFAbsoluteTimeGetCurrent()
        strokeStartTime = now
        lastPoint = pt
        lastPointTime = now
        activeStrokeIsStylus = isStylusEvent(event)
        lastStylusPressure = 0.0

        let (raw, tiltDeg) = resolveSample(for: event, isDown: true, dist: 0.0, dtMs: 16.0, controller: controller)
        let mapped = PressureLabMath.mapPressure(raw: raw, gamma: controller.gamma, enabled: controller.pressureEnabled)
        let nx = PressureLabMath.clamp(Double(pt.x / bounds.width), 0.0, 1.0)
        let ny = PressureLabMath.clamp(Double(pt.y / bounds.height), 0.0, 1.0)

        let stroke = PressureStroke(
            nib: controller.selectedNib,
            isDemo: false,
            points: [PressureStrokePoint(nx: nx, ny: ny, raw: raw, tiltDeg: tiltDeg)]
        )
        controller.strokes.append(stroke)
        controller.activeStrokeIndex = controller.strokes.count - 1
        peakRaw = raw
        peakTiltDeg = tiltDeg

        controller.setLiveTracking(raw: raw, mapped: mapped)
        controller.refreshTelemetry(raw: raw, tiltDeg: tiltDeg, force: true)
        controller.emitDiag(kind: "DOWN", x: Double(pt.x), y: Double(pt.y), raw: raw, mapped: mapped, tiltDeg: tiltDeg)
        needsDisplay = true
    }

    override func mouseDragged(with event: NSEvent) {
        guard let controller, let idx = controller.activeStrokeIndex, idx < controller.strokes.count,
              bounds.width > 4.0, bounds.height > 4.0 else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let dist = hypot(Double(pt.x - lastPoint.x), Double(pt.y - lastPoint.y))
        if dist < 1.2 { return }

        let now = CFAbsoluteTimeGetCurrent()
        let dtMs = max(1.0, (now - lastPointTime) * 1000.0)
        if event.subtype == .tabletPoint {
            activeStrokeIsStylus = true
        }
        let (raw, tiltDeg) = resolveSample(for: event, isDown: false, dist: dist, dtMs: dtMs, controller: controller)
        let mapped = PressureLabMath.mapPressure(raw: raw, gamma: controller.gamma, enabled: controller.pressureEnabled)

        let nx = PressureLabMath.clamp(Double(pt.x / bounds.width), 0.0, 1.0)
        let ny = PressureLabMath.clamp(Double(pt.y / bounds.height), 0.0, 1.0)
        controller.strokes[idx].points.append(PressureStrokePoint(nx: nx, ny: ny, raw: raw, tiltDeg: tiltDeg))

        if raw > peakRaw {
            peakRaw = raw
            peakTiltDeg = tiltDeg
        }
        lastPoint = pt
        lastPointTime = now

        controller.setLiveTracking(raw: raw, mapped: mapped)
        controller.refreshTelemetry(raw: raw, tiltDeg: tiltDeg, force: false)
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let controller, controller.activeStrokeIndex != nil else { return }
        let pt = convert(event.locationInWindow, from: nil)
        let peakMapped = PressureLabMath.mapPressure(raw: peakRaw, gamma: controller.gamma, enabled: controller.pressureEnabled)
        controller.emitDiag(kind: "UP", x: Double(pt.x), y: Double(pt.y), raw: peakRaw, mapped: peakMapped, tiltDeg: peakTiltDeg)
        controller.activeStrokeIndex = nil
        activeStrokeIsStylus = false
        lastStylusPressure = 0.0
        controller.setLiveTracking(raw: nil, mapped: nil)
        controller.refreshTelemetry(raw: peakRaw, tiltDeg: peakTiltDeg, force: true)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext, let controller else { return }
        let size = bounds.size
        guard size.width > 4.0, size.height > 4.0 else { return }

        // Pure crisp white paper surface
        ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
        ctx.fill(bounds)

        // Extremely faint crosshair guide (zero placeholder text)
        ctx.saveGState()
        ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.055)
        ctx.setLineWidth(1.0)
        let midX = floor(size.width * 0.5) + 0.5
        let midY = floor(size.height * 0.5) + 0.5
        ctx.move(to: CGPoint(x: 0.0, y: midY))
        ctx.addLine(to: CGPoint(x: size.width, y: midY))
        ctx.move(to: CGPoint(x: midX, y: 0.0))
        ctx.addLine(to: CGPoint(x: midX, y: size.height))
        ctx.strokePath()
        ctx.restoreGState()

        // Render all strokes with current gamma
        for stroke in controller.strokes {
            guard !stroke.points.isEmpty else { continue }
            if stroke.points.count == 1 {
                let p = stroke.points[0]
                PressureLabMath.drawStrokeSegment(
                    in: ctx, p0: p, p1: p, viewSize: size,
                    nib: stroke.nib, gamma: controller.gamma, pressureEnabled: controller.pressureEnabled
                )
            } else {
                for i in 1..<stroke.points.count {
                    PressureLabMath.drawStrokeSegment(
                        in: ctx, p0: stroke.points[i - 1], p1: stroke.points[i], viewSize: size,
                        nib: stroke.nib, gamma: controller.gamma, pressureEnabled: controller.pressureEnabled
                    )
                }
            }
        }
    }
}

private struct MacPressurePaperRepresentable: NSViewRepresentable {
    let controller: PressureLabController

    func makeNSView(context: Context) -> MacPressurePaperView {
        let view = MacPressurePaperView(frame: .zero)
        view.controller = controller
        controller.onNeedsRedrawPaper = { [weak view] in
            view?.needsDisplay = true
        }
        return view
    }

    func updateNSView(_ view: MacPressurePaperView, context: Context) {
        view.controller = controller
        controller.onNeedsRedrawPaper = { [weak view] in
            view?.needsDisplay = true
        }
        view.needsDisplay = true
    }
}
#endif

// MARK: - iOS / iPadOS UIKit Interactive Views

#if os(iOS)
@MainActor
private final class IOSPressureCurveView: UIView {
    weak var controller: PressureLabController?

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        isMultipleTouchEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext(), let controller else { return }
        CurveStagePainter.draw(in: ctx, viewSize: bounds.size, controller: controller)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first, let controller else { return }
        controller.isDraggingCurve = true
        let g = CurveStagePainter.gammaFromPoint(t.location(in: self), viewSize: bounds.size)
        controller.setGammaInteractive(g, forceCommit: false)
        setNeedsDisplay()
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first, let controller, controller.isDraggingCurve else { return }
        let g = CurveStagePainter.gammaFromPoint(t.location(in: self), viewSize: bounds.size)
        controller.setGammaInteractive(g, forceCommit: false)
        setNeedsDisplay()
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first, let controller, controller.isDraggingCurve else { return }
        let g = CurveStagePainter.gammaFromPoint(t.location(in: self), viewSize: bounds.size)
        controller.isDraggingCurve = false
        controller.setGammaInteractive(g, forceCommit: true)
        setNeedsDisplay()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let controller, controller.isDraggingCurve else { return }
        controller.isDraggingCurve = false
        controller.setGammaInteractive(controller.gamma, forceCommit: true)
        setNeedsDisplay()
    }
}

private struct IOSPressureCurveRepresentable: UIViewRepresentable {
    let controller: PressureLabController
    let palette: PressureLabPalette

    func makeUIView(context: Context) -> IOSPressureCurveView {
        let view = IOSPressureCurveView(frame: .zero)
        view.controller = controller
        controller.palette = palette
        controller.onNeedsRedrawCurve = { [weak view] in view?.setNeedsDisplay() }
        return view
    }

    func updateUIView(_ view: IOSPressureCurveView, context: Context) {
        view.controller = controller
        controller.palette = palette
        controller.onNeedsRedrawCurve = { [weak view] in view?.setNeedsDisplay() }
        view.setNeedsDisplay()
    }
}

@MainActor
private final class IOSPressurePaperView: UIView {
    weak var controller: PressureLabController?
    private var simSmoothPressure: Double = 0.16
    private var strokeStartTime: CFAbsoluteTime = 0.0
    private var lastPoint: CGPoint = .zero
    private var lastTouchTimestamp: TimeInterval = 0.0
    private var peakRaw: Double = 0.0
    private var peakTiltDeg: Double = 0.0
    private var peakRollDeg: Double? = nil
    private var lastRollDeg: Double? = nil

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .white
        isMultipleTouchEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private func resolveSample(
        for touch: UITouch,
        isDown: Bool,
        dist: Double,
        dtMs: Double,
        controller: PressureLabController
    ) -> (raw: Double, tiltDeg: Double, rollDeg: Double?) {
        if touch.type == .pencil && touch.maximumPossibleForce > 0.0001 {
            let raw = PressureLabMath.clamp(Double(touch.force / touch.maximumPossibleForce), 0.01, 1.0)
            let altDeg = Double(touch.altitudeAngle) * 180.0 / Double.pi
            let tiltDeg = PressureLabMath.clamp(90.0 - altDeg, 0.0, 90.0)
            var rollDeg: Double? = nil
            if #available(iOS 17.5, *) {
                let deg = Double(touch.rollAngle) * 180.0 / Double.pi
                if deg.isFinite && abs(deg) > 0.01 {
                    rollDeg = deg
                }
            }
            return (raw, tiltDeg, rollDeg)
        }
        if !controller.pressureEnabled && !controller.simulatePressure {
            return (1.0, 0.0, nil)
        }
        if isDown {
            simSmoothPressure = 0.16
            return (0.18, 0.0, nil)
        }
        let speed = dist / max(8.0, dtMs)
        let elapsedMs = (CFAbsoluteTimeGetCurrent() - strokeStartTime) * 1000.0
        let rampIn = min(1.0, elapsedMs / 110.0)
        let k = controller.simulatePressure ? 1.55 : 1.05
        let speedFactor = exp(-speed * k)
        let target = PressureLabMath.clamp((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn), 0.08, 0.96)
        simSmoothPressure = simSmoothPressure * 0.65 + target * 0.35
        return (simSmoothPressure, 0.0, nil)
    }

    private func appendCoalescedMoveSamples(
        _ samples: ArraySlice<UITouch>,
        strokeIndex idx: Int,
        controller: PressureLabController
    ) -> (raw: Double, mapped: Double, tiltDeg: Double)? {
        var latest: (raw: Double, mapped: Double, tiltDeg: Double)? = nil
        for sample in samples {
            let pt = sample.preciseLocation(in: self)
            let dist = hypot(Double(pt.x - lastPoint.x), Double(pt.y - lastPoint.y))
            let minDist = (sample.type == .pencil) ? 0.5 : 1.2
            if dist < minDist { continue }
            let dtMs = max(1.0, (sample.timestamp - lastTouchTimestamp) * 1000.0)
            let (raw, tiltDeg, rollDeg) = resolveSample(for: sample, isDown: false, dist: dist, dtMs: dtMs, controller: controller)
            let mapped = PressureLabMath.mapPressure(raw: raw, gamma: controller.gamma, enabled: controller.pressureEnabled)
            let nx = PressureLabMath.clamp(Double(pt.x / bounds.width), 0.0, 1.0)
            let ny = PressureLabMath.clamp(Double(pt.y / bounds.height), 0.0, 1.0)
            controller.strokes[idx].points.append(PressureStrokePoint(nx: nx, ny: ny, raw: raw, tiltDeg: tiltDeg))
            if let r = rollDeg {
                lastRollDeg = r
            }
            if raw > peakRaw {
                peakRaw = raw
                peakTiltDeg = tiltDeg
                peakRollDeg = rollDeg ?? lastRollDeg
            }
            lastPoint = pt
            lastTouchTimestamp = sample.timestamp
            latest = (raw, mapped, tiltDeg)
        }
        return latest
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first, let controller, bounds.width > 4.0, bounds.height > 4.0 else { return }
        let samples = event?.coalescedTouches(for: t) ?? [t]
        let first = samples.first ?? t
        let pt = first.preciseLocation(in: self)
        let now = CFAbsoluteTimeGetCurrent()
        strokeStartTime = now
        lastPoint = pt
        lastTouchTimestamp = first.timestamp
        peakRollDeg = nil
        lastRollDeg = nil

        let (raw, tiltDeg, rollDeg) = resolveSample(for: first, isDown: true, dist: 0.0, dtMs: 16.0, controller: controller)
        let mapped = PressureLabMath.mapPressure(raw: raw, gamma: controller.gamma, enabled: controller.pressureEnabled)
        let nx = PressureLabMath.clamp(Double(pt.x / bounds.width), 0.0, 1.0)
        let ny = PressureLabMath.clamp(Double(pt.y / bounds.height), 0.0, 1.0)
        controller.strokes.append(PressureStroke(
            nib: controller.selectedNib,
            isDemo: false,
            points: [PressureStrokePoint(nx: nx, ny: ny, raw: raw, tiltDeg: tiltDeg)]
        ))
        let idx = controller.strokes.count - 1
        controller.activeStrokeIndex = idx
        peakRaw = raw
        peakTiltDeg = tiltDeg
        peakRollDeg = rollDeg
        lastRollDeg = rollDeg
        controller.emitDiag(kind: "DOWN", x: Double(pt.x), y: Double(pt.y), raw: raw, mapped: mapped, tiltDeg: tiltDeg, rollDeg: rollDeg)

        if samples.count > 1, let latest = appendCoalescedMoveSamples(samples.dropFirst(), strokeIndex: idx, controller: controller) {
            controller.setLiveTracking(raw: latest.raw, mapped: latest.mapped)
            controller.refreshTelemetry(raw: latest.raw, tiltDeg: latest.tiltDeg, force: true)
        } else {
            controller.setLiveTracking(raw: raw, mapped: mapped)
            controller.refreshTelemetry(raw: raw, tiltDeg: tiltDeg, force: true)
        }
        setNeedsDisplay()
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = touches.first, let controller, let idx = controller.activeStrokeIndex,
              idx < controller.strokes.count, bounds.width > 4.0, bounds.height > 4.0 else { return }
        let samples = event?.coalescedTouches(for: t) ?? [t]
        guard let latest = appendCoalescedMoveSamples(samples[...], strokeIndex: idx, controller: controller) else { return }
        controller.setLiveTracking(raw: latest.raw, mapped: latest.mapped)
        controller.refreshTelemetry(raw: latest.raw, tiltDeg: latest.tiltDeg, force: false)
        setNeedsDisplay()
    }

    private func endTouch(_ touches: Set<UITouch>, with event: UIEvent?, appendCoalesced: Bool) {
        guard let controller, let idx = controller.activeStrokeIndex else { return }
        var endPt = lastPoint
        if let t = touches.first {
            let samples = event?.coalescedTouches(for: t) ?? [t]
            if appendCoalesced && idx < controller.strokes.count && bounds.width > 4.0 && bounds.height > 4.0 {
                _ = appendCoalescedMoveSamples(samples[...], strokeIndex: idx, controller: controller)
            }
            endPt = (samples.last ?? t).preciseLocation(in: self)
        }
        let peakMapped = PressureLabMath.mapPressure(raw: peakRaw, gamma: controller.gamma, enabled: controller.pressureEnabled)
        controller.emitDiag(
            kind: "UP",
            x: Double(endPt.x),
            y: Double(endPt.y),
            raw: peakRaw,
            mapped: peakMapped,
            tiltDeg: peakTiltDeg,
            rollDeg: peakRollDeg ?? lastRollDeg
        )
        controller.activeStrokeIndex = nil
        controller.setLiveTracking(raw: nil, mapped: nil)
        controller.refreshTelemetry(raw: peakRaw, tiltDeg: peakTiltDeg, force: true)
        setNeedsDisplay()
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        endTouch(touches, with: event, appendCoalesced: true)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        endTouch(touches, with: event, appendCoalesced: false)
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext(), let controller else { return }
        let size = bounds.size
        guard size.width > 4.0, size.height > 4.0 else { return }

        ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
        ctx.fill(bounds)

        ctx.saveGState()
        ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.055)
        ctx.setLineWidth(1.0)
        let midX = floor(size.width * 0.5) + 0.5
        let midY = floor(size.height * 0.5) + 0.5
        ctx.move(to: CGPoint(x: 0.0, y: midY))
        ctx.addLine(to: CGPoint(x: size.width, y: midY))
        ctx.move(to: CGPoint(x: midX, y: 0.0))
        ctx.addLine(to: CGPoint(x: midX, y: size.height))
        ctx.strokePath()
        ctx.restoreGState()

        for stroke in controller.strokes {
            guard !stroke.points.isEmpty else { continue }
            if stroke.points.count == 1 {
                let p = stroke.points[0]
                PressureLabMath.drawStrokeSegment(
                    in: ctx, p0: p, p1: p, viewSize: size,
                    nib: stroke.nib, gamma: controller.gamma, pressureEnabled: controller.pressureEnabled
                )
            } else {
                for i in 1..<stroke.points.count {
                    PressureLabMath.drawStrokeSegment(
                        in: ctx, p0: stroke.points[i - 1], p1: stroke.points[i], viewSize: size,
                        nib: stroke.nib, gamma: controller.gamma, pressureEnabled: controller.pressureEnabled
                    )
                }
            }
        }
    }
}

private struct IOSPressurePaperRepresentable: UIViewRepresentable {
    let controller: PressureLabController

    func makeUIView(context: Context) -> IOSPressurePaperView {
        let view = IOSPressurePaperView(frame: .zero)
        view.controller = controller
        controller.onNeedsRedrawPaper = { [weak view] in view?.setNeedsDisplay() }
        return view
    }

    func updateUIView(_ view: IOSPressurePaperView, context: Context) {
        view.controller = controller
        controller.onNeedsRedrawPaper = { [weak view] in view?.setNeedsDisplay() }
        view.setNeedsDisplay()
    }
}
#endif

// MARK: - Compact Sharp Controls

private struct SharpChromeButton: View {
    let label: String
    let palette: PressureLabPalette
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Text(verbatim: label)
                .font(.system(size: 11.5, weight: .regular))
                .foregroundColor(palette.textPrimary.swiftUIColor)
                .lineLimit(1)
                .padding(.horizontal, 7)
                .frame(height: 22)
                .background(
                    RoundedRectangle(cornerRadius: 2)
                        .fill((hovered ? palette.selectionBg : palette.surfaceRaised).swiftUIColor)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 2)
                        .strokeBorder((hovered ? palette.textSecondary : palette.controlBorder).swiftUIColor, lineWidth: 1)
                )
        }
        .buttonStyle(.plain)
        #if os(macOS)
        .onHover { hovered = $0 }
        #endif
    }
}

private struct ResetLinearIconButton: View {
    let palette: PressureLabPalette
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Text(verbatim: "↺")
                .font(.system(size: 13, weight: .medium))
                .foregroundColor((hovered ? palette.textPrimary : palette.textSecondary).swiftUIColor)
                .frame(width: 22, height: 22)
                .background(
                    RoundedRectangle(cornerRadius: 2)
                        .fill(hovered ? palette.surfaceRaised.swiftUIColor : Color.clear)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 2)
                        .strokeBorder(hovered ? palette.controlBorder.swiftUIColor : Color.clear, lineWidth: 1)
                )
        }
        .buttonStyle(.plain)
        #if os(macOS)
        .onHover { hovered = $0 }
        #endif
    }
}

// MARK: - Bern NativeView Entry Point (`id: pressure_lab`)

struct PressureLabNativeView: View {
    let props: PressureLabNativeProps
    let actions: PressureLabNativeActions
    let theme: BernNativeTheme

    @StateObject private var controller = PressureLabController()
    @State private var availableWidth: CGFloat = 600

    private var palette: PressureLabPalette {
        PressureLabPalette.fromTheme(theme, dark: theme.dark)
    }

    private func syncController() {
        controller.onSetGamma = actions.setCurveGamma
        controller.onDiagEntry = actions.setDiagEntry
        controller.syncPalette(palette)
        controller.syncFromProps(props)
    }

    var body: some View {
        let pal = palette
        let stacked = availableWidth > 0 && availableWidth < 500
        Group {
            if stacked {
                VStack(spacing: 0) {
                    curvePane(pal: pal)
                        .frame(minWidth: 0, maxWidth: .infinity)
                        .frame(height: 266)
                    Rectangle()
                        .fill(pal.controlBorder.swiftUIColor)
                        .frame(height: 1)
                    paperPane(pal: pal)
                        .frame(minWidth: 0, maxWidth: .infinity)
                        .frame(height: 266)
                }
            } else {
                HStack(spacing: 0) {
                    curvePane(pal: pal)
                        .frame(minWidth: 0, maxWidth: .infinity)
                    Rectangle()
                        .fill(pal.controlBorder.swiftUIColor)
                        .frame(width: 1)
                    paperPane(pal: pal)
                        .frame(minWidth: 0, maxWidth: .infinity)
                }
            }
        }
        .frame(minWidth: 0, maxWidth: .infinity)
        .frame(height: stacked ? 533 : 266)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { availableWidth = $0 }
        .background(pal.surfaceCanvas.swiftUIColor)
        .clipShape(RoundedRectangle(cornerRadius: 2))
        .overlay(
            RoundedRectangle(cornerRadius: 2)
                .strokeBorder(pal.controlBorder.swiftUIColor, lineWidth: 1)
        )
        .onAppear { syncController() }
        .onChange(of: props.curveGamma) { _, _ in syncController() }
        .onChange(of: props.pressureEnabled) { _, _ in syncController() }
        .onChange(of: props.simulatePressure) { _, _ in syncController() }
        .onChange(of: theme.dark) { _, _ in syncController() }
        .onChange(of: pal) { _, next in controller.syncPalette(next) }
    }

    @ViewBuilder
    private func curvePane(pal: PressureLabPalette) -> some View {
        VStack(spacing: 0) {
            // Top Header Bar (30px)
            HStack(spacing: 6) {
                Text(verbatim: props.titleCurve)
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundColor(pal.textPrimary.swiftUIColor)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(verbatim: PressureLabMath.format("γ %.2f", controller.gamma))
                    .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                    .monospacedDigit()
                    .foregroundColor(pal.textPrimary.swiftUIColor)
                    .padding(.horizontal, 6)
                    .frame(height: 20)
                    .background(
                        RoundedRectangle(cornerRadius: 2)
                            .fill(pal.surfaceRaised.swiftUIColor)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 2)
                            .strokeBorder(pal.controlBorder.swiftUIColor, lineWidth: 1)
                    )
                ResetLinearIconButton(palette: pal) {
                    controller.setGammaInteractive(1.00, forceCommit: true)
                }
            }
            .padding(.horizontal, 9)
            .frame(height: 30)
            .background(pal.surfacePanel.swiftUIColor)

            Rectangle()
                .fill(pal.controlBorder.swiftUIColor)
                .frame(height: 1)

            // Middle Curve Stage (200px; 30 + 1 + 200 + 1 + 34 = 266)
            Group {
                #if os(macOS)
                MacPressureCurveRepresentable(controller: controller, palette: pal)
                #elseif os(iOS)
                IOSPressureCurveRepresentable(controller: controller, palette: pal)
                #else
                pal.surfaceCanvas.swiftUIColor
                #endif
            }
            .frame(minWidth: 0, maxWidth: .infinity)
            .frame(height: 200)

            Rectangle()
                .fill(pal.controlBorder.swiftUIColor)
                .frame(height: 1)

            // Bottom 4-Preset Bar (34px)
            HStack(spacing: 0) {
                presetCell(label: props.presetLight, gamma: 0.65, pal: pal)
                Rectangle().fill(pal.controlBorder.swiftUIColor).frame(width: 1)
                presetCell(label: props.presetLinear, gamma: 1.00, pal: pal)
                Rectangle().fill(pal.controlBorder.swiftUIColor).frame(width: 1)
                presetCell(label: props.presetHeavy, gamma: 1.55, pal: pal)
                Rectangle().fill(pal.controlBorder.swiftUIColor).frame(width: 1)
                presetCell(label: props.presetHard, gamma: 2.20, pal: pal)
            }
            .frame(height: 34)
            .background(pal.surfacePanel.swiftUIColor)
        }
        .opacity(props.pressureEnabled ? 1.0 : 0.45)
    }

    @ViewBuilder
    private func paperPane(pal: PressureLabPalette) -> some View {
        VStack(spacing: 0) {
            // Top Header Bar (30px)
            HStack(spacing: 6) {
                // 3-nib sharp segmented toggle
                HStack(spacing: 0) {
                    nibSegment(label: props.brushPencil, nib: .pencil, pal: pal)
                    Rectangle().fill(pal.controlBorder.swiftUIColor).frame(width: 1)
                    nibSegment(label: props.brushCel, nib: .cel, pal: pal)
                    Rectangle().fill(pal.controlBorder.swiftUIColor).frame(width: 1)
                    nibSegment(label: props.brushInk, nib: .ink, pal: pal)
                }
                .frame(height: 22)
                .background(pal.surfaceCanvas.swiftUIColor)
                .clipShape(RoundedRectangle(cornerRadius: 2))
                .overlay(
                    RoundedRectangle(cornerRadius: 2)
                        .strokeBorder(pal.controlBorder.swiftUIColor, lineWidth: 1)
                )

                Spacer(minLength: 4)

                SharpChromeButton(label: props.btnRedraw, palette: pal) {
                    controller.redrawStrokes()
                }
                SharpChromeButton(label: props.btnClear, palette: pal) {
                    controller.clearStrokes()
                }
            }
            .padding(.horizontal, 8)
            .frame(height: 30)
            .background(pal.surfacePanel.swiftUIColor)

            Rectangle()
                .fill(pal.controlBorder.swiftUIColor)
                .frame(height: 1)

            // Pure White Paper Drawing Area (200px)
            Group {
                #if os(macOS)
                MacPressurePaperRepresentable(controller: controller)
                #elseif os(iOS)
                IOSPressurePaperRepresentable(controller: controller)
                #else
                Color.white
                #endif
            }
            .frame(minWidth: 0, maxWidth: .infinity)
            .frame(height: 200)

            Rectangle()
                .fill(pal.controlBorder.swiftUIColor)
                .frame(height: 1)

            // Bottom Dual-Track Micro-Meter & Tabular Telemetry Bar (34px)
            HStack(spacing: 6) {
                dualTrackMeter(raw: controller.telRaw, mapped: controller.telMapped, pal: pal)

                HStack(spacing: 3) {
                    Text(verbatim: props.lblRaw)
                        .foregroundColor(pal.textSecondary.swiftUIColor)
                    Text(verbatim: PressureLabMath.format("%.2f", controller.telRaw))
                        .fontWeight(.semibold)
                        .foregroundColor(pal.textPrimary.swiftUIColor)
                    Text(verbatim: "→")
                        .foregroundColor(pal.textMuted.swiftUIColor)
                    Text(verbatim: props.lblMapped)
                        .foregroundColor(pal.textSecondary.swiftUIColor)
                    Text(verbatim: PressureLabMath.format("%.2f", controller.telMapped))
                        .fontWeight(.semibold)
                        .foregroundColor(pal.textPrimary.swiftUIColor)
                }
                .lineLimit(1)
                .minimumScaleFactor(0.72)

                Spacer(minLength: 2)

                HStack(spacing: 3) {
                    Text(verbatim: props.lblWidth)
                        .foregroundColor(pal.textSecondary.swiftUIColor)
                    Text(verbatim: PressureLabMath.format("%.1fpx", controller.telWidth))
                        .fontWeight(.semibold)
                        .foregroundColor(pal.textPrimary.swiftUIColor)
                    Text(verbatim: "·")
                        .foregroundColor(pal.textMuted.swiftUIColor)
                    Text(verbatim: props.lblTilt)
                        .foregroundColor(pal.textSecondary.swiftUIColor)
                    Text(verbatim: PressureLabMath.format("%d°", Int(controller.telTiltDeg.rounded())))
                        .fontWeight(.semibold)
                        .foregroundColor(pal.textPrimary.swiftUIColor)
                }
                .lineLimit(1)
                .minimumScaleFactor(0.72)
            }
            .font(.system(size: 10.5, design: .monospaced))
            .monospacedDigit()
            .padding(.horizontal, 8)
            .frame(height: 34)
            .background(pal.surfacePanel.swiftUIColor)
        }
    }

    @ViewBuilder
    private func presetCell(label: String, gamma: Double, pal: PressureLabPalette) -> some View {
        let active = abs(controller.gamma - gamma) < 0.03
        Button {
            controller.setGammaInteractive(gamma, forceCommit: true)
        } label: {
            ZStack(alignment: .top) {
                if active {
                    pal.selectionBg.swiftUIColor
                    Rectangle()
                        .fill(pal.accent.swiftUIColor)
                        .frame(height: 2)
                }
                HStack(spacing: 3) {
                    Text(verbatim: label)
                        .font(.system(size: 11.5, weight: active ? .semibold : .regular))
                        .foregroundColor((active ? pal.textPrimary : pal.textSecondary).swiftUIColor)
                        .lineLimit(1)
                    Text(verbatim: PressureLabMath.format("%.2f", gamma))
                        .font(.system(size: 10.5, weight: active ? .medium : .regular, design: .monospaced))
                        .monospacedDigit()
                        .foregroundColor((active ? pal.textPrimary : pal.textMuted).swiftUIColor)
                        .lineLimit(1)
                }
                .minimumScaleFactor(0.8)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.horizontal, 2)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder
    private func nibSegment(label: String, nib: PressureLabNib, pal: PressureLabPalette) -> some View {
        let active = controller.selectedNib == nib
        Button {
            controller.selectNib(nib)
        } label: {
            Text(verbatim: label)
                .font(.system(size: 11.5, weight: active ? .semibold : .regular))
                .foregroundColor((active ? pal.onAccent : pal.textSecondary).swiftUIColor)
                .lineLimit(1)
                .padding(.horizontal, 8)
                .frame(maxHeight: .infinity)
                .background(active ? pal.accent.swiftUIColor : Color.clear)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func dualTrackMeter(raw: Double, mapped: Double, pal: PressureLabPalette) -> some View {
        let rFrac = CGFloat(PressureLabMath.clamp(raw, 0.0, 1.0))
        let mFrac = CGFloat(PressureLabMath.clamp(mapped, 0.0, 1.0))
        let innerW: CGFloat = 32.0
        ZStack(alignment: .leading) {
            pal.surfaceCanvas.swiftUIColor
            VStack(alignment: .leading, spacing: 2) {
                ZStack(alignment: .leading) {
                    Color.clear.frame(width: innerW, height: 3)
                    Rectangle()
                        .fill(pal.textMuted.swiftUIColor)
                        .frame(width: max(0.0, innerW * rFrac), height: 3)
                }
                ZStack(alignment: .leading) {
                    Color.clear.frame(width: innerW, height: 3)
                    Rectangle()
                        .fill(pal.accent.swiftUIColor)
                        .frame(width: max(0.0, innerW * mFrac), height: 3)
                }
            }
            .padding(.horizontal, 2)
            // Center 50% tick line
            Rectangle()
                .fill(pal.divider.swiftUIColor)
                .frame(width: 1, height: 10)
                .offset(x: 18)
        }
        .frame(width: 36, height: 12)
        .clipShape(RoundedRectangle(cornerRadius: 1))
        .overlay(
            RoundedRectangle(cornerRadius: 1)
                .strokeBorder(pal.controlBorder.swiftUIColor, lineWidth: 1)
        )
    }
}
