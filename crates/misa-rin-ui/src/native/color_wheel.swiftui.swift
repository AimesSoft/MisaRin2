import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
import UIKit.UIGestureRecognizerSubclass
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_set_hsv")
private func misarin_bridge_set_hsv(
    _ h: Double,
    _ s: Double,
    _ v: Double
) -> Int32

// MARK: - Shared HSV Math & High-DPI CoreGraphics Renderer

private enum ColorWheelMath {
    static func hsvToRgb(_ hDeg: Double, _ s: Double, _ v: Double) -> (Double, Double, Double) {
        var h = hDeg.truncatingRemainder(dividingBy: 360.0)
        if h < 0.0 { h += 360.0 }
        let sc = min(max(s, 0.0), 1.0)
        let vc = min(max(v, 0.0), 1.0)
        let c = vc * sc
        let x = c * (1.0 - abs((h / 60.0).truncatingRemainder(dividingBy: 2.0) - 1.0))
        let m = vc - c
        let (r1, g1, b1): (Double, Double, Double)
        if h < 60.0 {
            (r1, g1, b1) = (c, x, 0.0)
        } else if h < 120.0 {
            (r1, g1, b1) = (x, c, 0.0)
        } else if h < 180.0 {
            (r1, g1, b1) = (0.0, c, x)
        } else if h < 240.0 {
            (r1, g1, b1) = (0.0, x, c)
        } else if h < 300.0 {
            (r1, g1, b1) = (x, 0.0, c)
        } else {
            (r1, g1, b1) = (c, 0.0, x)
        }
        return (r1 + m, g1 + m, b1 + m)
    }
}

private enum WheelDragTarget {
    case none
    case hueRing
    case svSquare
}

private struct WheelGeometry {
    let center: CGPoint
    let outerRadius: CGFloat
    let innerRadius: CGFloat
    let ringWidth: CGFloat
    let svRect: CGRect

    static func compute(for size: CGSize) -> WheelGeometry {
        let minSide = min(size.width, size.height)
        let diameter = max(84.0, min(168.0, minSide - 12.0))
        let outerR = diameter * 0.5
        let ringW = max(12.0, min(18.0, diameter * (18.0 / 168.0)))
        let innerR = max(24.0, outerR - ringW)
        let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
        let safeInner = max(16.0, innerR - 5.0)
        let svHalf = floor(safeInner * 0.70710678)
        let svRect = CGRect(
            x: center.x - svHalf,
            y: center.y - svHalf,
            width: svHalf * 2.0,
            height: svHalf * 2.0
        )
        return WheelGeometry(
            center: center,
            outerRadius: outerR,
            innerRadius: innerR,
            ringWidth: ringW,
            svRect: svRect
        )
    }
}

@MainActor
private final class ColorWheelRenderer {
    var hue: Double = 346.0
    var saturation: Double = 0.67
    var value: Double = 0.91
    var isDark: Bool = true
    var darkBrightness: Double = 0.50
    var dragTarget: WheelDragTarget = .none

    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private var cachedRingImage: CGImage?
    private var cachedRingPixelSize: Int = 0
    private var cachedRingOuterR: Int = 0
    private var cachedRingInnerR: Int = 0

    func applyProps(_ props: ColorWheelNativeProps, dark: Bool) -> Bool {
        var changed = false
        if dark != isDark {
            isDark = dark
            changed = true
        }
        if abs(props.darkBrightness - darkBrightness) > 1e-6 {
            darkBrightness = props.darkBrightness
            changed = true
        }
        // While actively dragging, keep local 120Hz optimistic HSV state to avoid round-trip jitter.
        if dragTarget == .none {
            let nextH = props.hue.isFinite ? props.hue : hue
            let nextS = props.saturation.isFinite ? min(max(props.saturation, 0.0), 1.0) : saturation
            let nextV = props.value.isFinite ? min(max(props.value, 0.0), 1.0) : value
            if abs(nextH - hue) > 1e-4 || abs(nextS - saturation) > 1e-4 || abs(nextV - value) > 1e-4 {
                hue = nextH
                saturation = nextS
                value = nextV
                changed = true
            }
        }
        return changed
    }

    func beginInteraction(at point: CGPoint, viewSize: CGSize) -> Bool {
        let g = WheelGeometry.compute(for: viewSize)
        if g.svRect.insetBy(dx: -4.0, dy: -4.0).contains(point) {
            dragTarget = .svSquare
            return updateInteraction(at: point, viewSize: viewSize)
        }
        let dx = point.x - g.center.x
        let dy = point.y - g.center.y
        let dist = hypot(dx, dy)
        if dist >= g.innerRadius - 6.0 && dist <= g.outerRadius + 10.0 {
            dragTarget = .hueRing
            return updateInteraction(at: point, viewSize: viewSize)
        }
        dragTarget = .none
        return false
    }

    func updateInteraction(at point: CGPoint, viewSize: CGSize) -> Bool {
        guard dragTarget != .none else { return false }
        let g = WheelGeometry.compute(for: viewSize)
        switch dragTarget {
        case .hueRing:
            let dx = Double(point.x - g.center.x)
            let dy = Double(point.y - g.center.y)
            var deg = atan2(dy, dx) * 180.0 / .pi
            if deg < 0.0 { deg += 360.0 }
            hue = deg
        case .svSquare:
            let s = Double((point.x - g.svRect.minX) / max(1.0, g.svRect.width))
            let v = 1.0 - Double((point.y - g.svRect.minY) / max(1.0, g.svRect.height))
            saturation = min(max(s, 0.0), 1.0)
            value = min(max(v, 0.0), 1.0)
        case .none:
            return false
        }
        _ = misarin_bridge_set_hsv(hue, saturation, value)
        return true
    }

    func endInteraction() {
        dragTarget = .none
    }

    private func ensureRingImage(outerRadius: CGFloat, innerRadius: CGFloat, scale: CGFloat) -> CGImage? {
        let pxScale = max(1.0, min(3.0, scale))
        let outerPx = max(16, Int((outerRadius * pxScale).rounded()))
        let innerPx = max(8, Int((innerRadius * pxScale).rounded()))
        let pad = 2
        let side = (outerPx + pad) * 2
        if let cached = cachedRingImage,
           cachedRingPixelSize == side,
           cachedRingOuterR == outerPx,
           cachedRingInnerR == innerPx {
            return cached
        }

        var pixels = [UInt8](repeating: 0, count: side * side * 4)
        let center = Double(side) * 0.5
        let rOut = Double(outerPx)
        let rIn = Double(innerPx)

        for y in 0..<side {
            let dy = (Double(y) + 0.5) - center
            for x in 0..<side {
                let dx = (Double(x) + 0.5) - center
                let dist = hypot(dx, dy)
                if dist < rIn - 1.5 || dist > rOut + 1.5 {
                    continue
                }
                let outerCov = min(max(rOut + 0.5 - dist, 0.0), 1.0)
                let innerCov = min(max(dist - (rIn - 0.5), 0.0), 1.0)
                let alpha = outerCov * innerCov
                if alpha <= 0.0 { continue }

                var deg = atan2(dy, dx) * 180.0 / .pi
                if deg < 0.0 { deg += 360.0 }
                let (rf, gf, bf) = ColorWheelMath.hsvToRgb(deg, 1.0, 1.0)

                // Premultiplied RGBA8 for crisp CoreGraphics compositing
                let off = (y * side + x) * 4
                pixels[off + 0] = UInt8((rf * alpha * 255.0).rounded().clamped(to: 0.0...255.0))
                pixels[off + 1] = UInt8((gf * alpha * 255.0).rounded().clamped(to: 0.0...255.0))
                pixels[off + 2] = UInt8((bf * alpha * 255.0).rounded().clamped(to: 0.0...255.0))
                pixels[off + 3] = UInt8((alpha * 255.0).rounded().clamped(to: 0.0...255.0))
            }
        }

        let data = Data(pixels)
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        )
        let image = CGImage(
            width: side,
            height: side,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: side * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        )
        cachedRingImage = image
        cachedRingPixelSize = side
        cachedRingOuterR = outerPx
        cachedRingInnerR = innerPx
        return image
    }

    func draw(in ctx: CGContext, viewSize: CGSize, scale: CGFloat) {
        let bounds = CGRect(origin: .zero, size: viewSize)

        // 1. Transparent backdrop so the parent darkroom/light panel surface shows through seamlessly
        ctx.clear(bounds)

        let g = WheelGeometry.compute(for: viewSize)

        // 2. Smooth 360° rainbow HSV Hue ring (cached anti-aliased CGImage)
        if let ringImg = ensureRingImage(outerRadius: g.outerRadius, innerRadius: g.innerRadius, scale: scale) {
            let logicalSide = CGFloat(ringImg.width) / max(1.0, min(3.0, scale))
            let ringRect = CGRect(
                x: g.center.x - logicalSide * 0.5,
                y: g.center.y - logicalSide * 0.5,
                width: logicalSide,
                height: logicalSide
            )
            ctx.saveGState()
            // Flip locally so top-left origin matches atan2(+y downward) hue angle orientation.
            ctx.translateBy(x: 0, y: ringRect.minY + ringRect.maxY)
            ctx.scaleBy(x: 1.0, y: -1.0)
            ctx.draw(ringImg, in: ringRect)
            ctx.restoreGState()
        }

        // Subtle darkroom ring hairlines
        let outerCircle = CGRect(
            x: g.center.x - g.outerRadius,
            y: g.center.y - g.outerRadius,
            width: g.outerRadius * 2.0,
            height: g.outerRadius * 2.0
        )
        let innerCircle = CGRect(
            x: g.center.x - g.innerRadius,
            y: g.center.y - g.innerRadius,
            width: g.innerRadius * 2.0,
            height: g.innerRadius * 2.0
        )
        ctx.saveGState()
        ctx.setLineWidth(1.0)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: isDark ? 0.08 : 0.14)
        ctx.strokeEllipse(in: outerCircle)
        ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: isDark ? 0.45 : 0.18)
        ctx.strokeEllipse(in: innerCircle)
        ctx.restoreGState()

        // 3. Inscribed high-precision SV square (White -> Pure Hue horizontally, Transparent -> Black vertically)
        let (hr, hg, hb) = ColorWheelMath.hsvToRgb(hue, 1.0, 1.0)
        ctx.saveGState()
        ctx.clip(to: g.svRect)

        let white = CGColor(colorSpace: colorSpace, components: [1.0, 1.0, 1.0, 1.0])!
        let pureHue = CGColor(
            colorSpace: colorSpace,
            components: [CGFloat(hr), CGFloat(hg), CGFloat(hb), 1.0]
        )!
        if let hGrad = CGGradient(
            colorsSpace: colorSpace,
            colors: [white, pureHue] as CFArray,
            locations: [0.0, 1.0]
        ) {
            ctx.drawLinearGradient(
                hGrad,
                start: CGPoint(x: g.svRect.minX, y: g.svRect.minY),
                end: CGPoint(x: g.svRect.maxX, y: g.svRect.minY),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        }

        let clearBlack = CGColor(colorSpace: colorSpace, components: [0.0, 0.0, 0.0, 0.0])!
        let solidBlack = CGColor(colorSpace: colorSpace, components: [0.0, 0.0, 0.0, 1.0])!
        if let vGrad = CGGradient(
            colorsSpace: colorSpace,
            colors: [clearBlack, solidBlack] as CFArray,
            locations: [0.0, 1.0]
        ) {
            ctx.drawLinearGradient(
                vGrad,
                start: CGPoint(x: g.svRect.minX, y: g.svRect.minY),
                end: CGPoint(x: g.svRect.minX, y: g.svRect.maxY),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        }
        ctx.restoreGState()

        // Crisp 1px SV square border
        ctx.saveGState()
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: isDark ? 0.16 : 0.24)
        ctx.setLineWidth(1.0)
        ctx.stroke(g.svRect.insetBy(dx: 0.5, dy: 0.5))
        ctx.restoreGState()

        // 4. Outer Hue Ring Cursor (dual black + white stroke)
        let hueRad = hue * .pi / 180.0
        let rMid = (g.innerRadius + g.outerRadius) * 0.5
        let hueCenter = CGPoint(
            x: g.center.x + CGFloat(cos(hueRad)) * rMid,
            y: g.center.y + CGFloat(sin(hueRad)) * rMid
        )
        drawDualStrokedCursor(
            in: ctx,
            center: hueCenter,
            radius: max(5.5, g.ringWidth * 0.42),
            fillR: hr,
            fillG: hg,
            fillB: hb
        )

        // 5. Central SV Square Cursor (dual black + white stroke)
        let svCenter = CGPoint(
            x: g.svRect.minX + CGFloat(saturation) * g.svRect.width,
            y: g.svRect.minY + CGFloat(1.0 - value) * g.svRect.height
        )
        let (cr, cg, cb) = ColorWheelMath.hsvToRgb(hue, saturation, value)
        drawDualStrokedCursor(
            in: ctx,
            center: svCenter,
            radius: 5.5,
            fillR: cr,
            fillG: cg,
            fillB: cb
        )
    }

    private func drawDualStrokedCursor(
        in ctx: CGContext,
        center: CGPoint,
        radius: CGFloat,
        fillR: Double,
        fillG: Double,
        fillB: Double
    ) {
        let rect = CGRect(
            x: center.x - radius,
            y: center.y - radius,
            width: radius * 2.0,
            height: radius * 2.0
        )
        ctx.saveGState()
        ctx.setFillColor(red: CGFloat(fillR), green: CGFloat(fillG), blue: CGFloat(fillB), alpha: 1.0)
        ctx.fillEllipse(in: rect)

        // Outer dark contrast contour
        ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.07, alpha: 0.85)
        ctx.setLineWidth(3.2)
        ctx.strokeEllipse(in: rect)

        // Crisp pure white ring
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.98)
        ctx.setLineWidth(1.6)
        ctx.strokeEllipse(in: rect)
        ctx.restoreGState()
    }
}

private extension Double {
    func clamped(to range: ClosedRange<Double>) -> Double {
        min(max(self, range.lowerBound), range.upperBound)
    }
}

// MARK: - macOS AppKit Color Wheel View

#if os(macOS)
@MainActor
private final class MacColorWheelView: NSView {
    let renderer = ColorWheelRenderer()
    var onSwapColors: (@MainActor () -> Void)?

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        let scale = window?.backingScaleFactor ?? 2.0
        renderer.draw(in: ctx, viewSize: bounds.size, scale: scale)
    }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        if renderer.beginInteraction(at: pt, viewSize: bounds.size) {
            needsDisplay = true
        }
    }

    override func mouseDragged(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        if renderer.updateInteraction(at: pt, viewSize: bounds.size) {
            needsDisplay = true
        }
    }

    override func mouseUp(with event: NSEvent) {
        renderer.endInteraction()
        needsDisplay = true
    }

    override func rightMouseDown(with event: NSEvent) {
        onSwapColors?()
    }
}

private struct MacColorWheelRepresentable: NSViewRepresentable {
    let props: ColorWheelNativeProps
    let actions: ColorWheelNativeActions
    let dark: Bool

    func makeNSView(context: Context) -> MacColorWheelView {
        let view = MacColorWheelView(frame: .zero)
        view.onSwapColors = actions.swapColors
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateNSView(_ view: MacColorWheelView, context: Context) {
        view.onSwapColors = actions.swapColors
        if view.renderer.applyProps(props, dark: dark) {
            view.needsDisplay = true
        }
    }
}
#endif

// MARK: - iOS / iPadOS UIKit Color Wheel View

#if os(iOS)
/// Immediate single-touch gesture recognizer that claims touch sequences inside
/// the color wheel on touch-down so ancestor `UIScrollView` pan gestures never
/// hijack color picking into vertical panel scrolling.
private final class ColorWheelTouchGestureRecognizer: UIGestureRecognizer {
    var onBegan: (@MainActor (CGPoint) -> Void)?
    var onChanged: (@MainActor (CGPoint) -> Void)?
    var onEnded: (@MainActor () -> Void)?

    private var activeTouch: UITouch?

    override func canPrevent(_ preventedGestureRecognizer: UIGestureRecognizer) -> Bool {
        true
    }

    override func canBePrevented(by preventingGestureRecognizer: UIGestureRecognizer) -> Bool {
        false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesBegan(touches, with: event)
        guard activeTouch == nil, let touch = touches.first, let view else { return }
        activeTouch = touch
        state = .began
        let pt = touch.location(in: view)
        onBegan?(pt)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesMoved(touches, with: event)
        guard let activeTouch, touches.contains(activeTouch), let view else { return }
        state = .changed
        let pt = activeTouch.location(in: view)
        onChanged?(pt)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesEnded(touches, with: event)
        guard let activeTouch, touches.contains(activeTouch) else { return }
        self.activeTouch = nil
        state = .ended
        onEnded?()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesCancelled(touches, with: event)
        guard let activeTouch, touches.contains(activeTouch) else { return }
        self.activeTouch = nil
        state = .cancelled
        onEnded?()
    }

    override func reset() {
        super.reset()
        activeTouch = nil
    }
}

@MainActor
private final class IOSColorWheelView: UIView, UIGestureRecognizerDelegate {
    let renderer = ColorWheelRenderer()
    var onSwapColors: (@MainActor () -> Void)?
    private weak var lockedScrollView: UIScrollView?

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        isMultipleTouchEnabled = false

        let wheelGesture = ColorWheelTouchGestureRecognizer()
        wheelGesture.cancelsTouchesInView = true
        wheelGesture.delaysTouchesBegan = false
        wheelGesture.delegate = self
        wheelGesture.onBegan = { [weak self] pt in
            guard let self else { return }
            self.lockAncestorScroll()
            if self.renderer.beginInteraction(at: pt, viewSize: self.bounds.size) {
                self.setNeedsDisplay()
            }
        }
        wheelGesture.onChanged = { [weak self] pt in
            guard let self else { return }
            if self.renderer.updateInteraction(at: pt, viewSize: self.bounds.size) {
                self.setNeedsDisplay()
            }
        }
        wheelGesture.onEnded = { [weak self] in
            guard let self else { return }
            self.unlockAncestorScroll()
            self.renderer.endInteraction()
            self.setNeedsDisplay()
        }
        addGestureRecognizer(wheelGesture)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            unlockAncestorScroll()
        }
    }

    private func lockAncestorScroll() {
        guard lockedScrollView == nil else { return }
        var current = superview
        while let view = current {
            if let sv = view as? UIScrollView, sv.isScrollEnabled {
                lockedScrollView = sv
                sv.isScrollEnabled = false
                sv.panGestureRecognizer.isEnabled = false
                sv.panGestureRecognizer.isEnabled = true
                return
            }
            current = view.superview
        }
    }

    private func unlockAncestorScroll() {
        if let sv = lockedScrollView {
            sv.isScrollEnabled = true
            lockedScrollView = nil
        }
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        if let otherView = otherGestureRecognizer.view, otherView is UIScrollView {
            return true
        }
        return false
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        let scale = window?.screen.scale ?? traitCollection.displayScale
        renderer.draw(in: ctx, viewSize: bounds.size, scale: max(1.0, scale))
    }
}

private struct IOSColorWheelRepresentable: UIViewRepresentable {
    let props: ColorWheelNativeProps
    let actions: ColorWheelNativeActions
    let dark: Bool

    func makeUIView(context: Context) -> IOSColorWheelView {
        let view = IOSColorWheelView(frame: .zero)
        view.onSwapColors = actions.swapColors
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateUIView(_ view: IOSColorWheelView, context: Context) {
        view.onSwapColors = actions.swapColors
        if view.renderer.applyProps(props, dark: dark) {
            view.setNeedsDisplay()
        }
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: color_wheel`)

struct ColorWheelNativeView: View {
    let props: ColorWheelNativeProps
    let actions: ColorWheelNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacColorWheelRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity)
            .frame(height: 184)
        #elseif os(iOS)
        IOSColorWheelRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity)
            .frame(height: 184)
        #else
        Color.clear
            .frame(height: 184)
        #endif
    }
}
