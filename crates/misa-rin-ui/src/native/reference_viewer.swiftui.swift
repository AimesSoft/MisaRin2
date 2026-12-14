import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_ref_revision")
private func misarin_bridge_ref_revision() -> UInt64

@_silgen_name("misarin_bridge_ref_rgba")
private func misarin_bridge_ref_rgba(
    _ cardIdPtr: UnsafePointer<UInt8>?,
    _ cardIdLen: Int,
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?,
    _ outRev: UnsafeMutablePointer<UInt64>?
) -> Int32

@_silgen_name("misarin_bridge_ref_view_update")
private func misarin_bridge_ref_view_update(
    _ cardIdPtr: UnsafePointer<UInt8>?,
    _ cardIdLen: Int,
    _ zoom: Double,
    _ panX: Double,
    _ panY: Double
) -> Int32

@_silgen_name("misarin_bridge_ref_eyedrop")
private func misarin_bridge_ref_eyedrop(
    _ cardIdPtr: UnsafePointer<UInt8>?,
    _ cardIdLen: Int,
    _ u: Double,
    _ v: Double,
    _ commit: Int32
) -> UInt32

// MARK: - Shared CoreGraphics Reference Image Renderer

private enum RefDragMode {
    case none
    case pan
    case eyedrop
}

private struct RefDrawRect {
    let rect: CGRect
    let effScale: CGFloat
    let valid: Bool
}

@MainActor
private final class ReferenceViewerRenderer {
    static let minZoom: Double = 0.35
    static let maxZoom: Double = 8.0

    var cardId: String = ""
    var zoom: Double = 1.0
    var panX: Double = 0.0
    var panY: Double = 0.0
    var isDark: Bool = true
    var darkBrightness: Double = 0.50
    var eyedropperProp: Bool = false
    var optionHeld: Bool = false

    var dragMode: RefDragMode = .none
    var hoverActive: Bool = false
    var hoverPoint: CGPoint = .zero
    var sampledArgb: UInt32 = 0
    var hasSampledColor: Bool = false

    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private var fetchedBridgeRev: UInt64 = 0
    private var lastPropRev: Int64 = -1
    private var srcW: Int = 0
    private var srcH: Int = 0
    private var srcRgba: [UInt8] = []
    private var cachedImage: CGImage?

    var isEyedropperActive: Bool {
        eyedropperProp || optionHeld
    }

    /// Lightweight check for live canvas-linked reference updates (single atomic read when idle).
    @discardableResult
    func pollBridgeRevisionIfNeeded() -> Bool {
        guard !cardId.isEmpty else { return false }
        let curRev = misarin_bridge_ref_revision()
        guard curRev != fetchedBridgeRev else { return false }
        return refreshPixelsIfNeeded(force: false)
    }

    private func darkBackgroundGray() -> CGFloat {
        let b = min(max(darkBrightness.isFinite ? darkBrightness : 0.50, 0.0), 1.0)
        return CGFloat((20.0 + b * 40.0) / 255.0)
    }

    func applyProps(_ props: ReferenceViewerNativeProps, dark: Bool) -> Bool {
        var changed = false
        if dark != isDark {
            isDark = dark
            changed = true
        }
        let nextBrightness = props.darkBrightness.isFinite ? min(max(props.darkBrightness, 0.0), 1.0) : 0.50
        if abs(nextBrightness - darkBrightness) > 1e-4 {
            darkBrightness = nextBrightness
            changed = true
        }
        let cardChanged = (props.cardId != cardId)
        let propRevChanged = (props.revision != lastPropRev)
        if cardChanged {
            cardId = props.cardId
            changed = true
        }
        if props.eyedropperActive != eyedropperProp {
            eyedropperProp = props.eyedropperActive
            changed = true
        }
        if refreshPixelsIfNeeded(force: cardChanged) {
            changed = true
        }
        if dragMode == .none && (cardChanged || propRevChanged) {
            let nextZoom = min(max(props.zoom.isFinite ? props.zoom : 1.0, Self.minZoom), Self.maxZoom)
            let nextPanX = props.panX.isFinite ? props.panX : 0.0
            let nextPanY = props.panY.isFinite ? props.panY : 0.0
            if abs(nextZoom - zoom) > 1e-6 || abs(nextPanX - panX) > 1e-4 || abs(nextPanY - panY) > 1e-4 || cardChanged {
                zoom = nextZoom
                panX = nextPanX
                panY = nextPanY
                changed = true
            }
            lastPropRev = props.revision
        } else if propRevChanged {
            lastPropRev = props.revision
        }
        return changed
    }

    @discardableResult
    func refreshPixelsIfNeeded(force: Bool) -> Bool {
        let curRev = misarin_bridge_ref_revision()
        if !force && curRev == fetchedBridgeRev && cachedImage != nil {
            return false
        }
        let idBytes = Array(cardId.utf8)
        var w: UInt32 = 0
        var h: UInt32 = 0
        var rev: UInt64 = 0

        let res: Int32 = idBytes.withUnsafeBufferPointer { idBuf in
            var first = srcRgba.withUnsafeMutableBufferPointer { dst in
                misarin_bridge_ref_rgba(idBuf.baseAddress, idBuf.count, dst.baseAddress, dst.count, &w, &h, &rev)
            }
            if first < 0 {
                let required = Int(-first)
                srcRgba = [UInt8](repeating: 0, count: required)
                first = srcRgba.withUnsafeMutableBufferPointer { dst in
                    misarin_bridge_ref_rgba(idBuf.baseAddress, idBuf.count, dst.baseAddress, dst.count, &w, &h, &rev)
                }
            }
            return first
        }

        if res > 0 && w > 0 && h > 0 {
            srcW = Int(w)
            srcH = Int(h)
            fetchedBridgeRev = rev
            let byteCount = srcW * srcH * 4
            if srcRgba.count >= byteCount {
                let data = Data(bytes: srcRgba, count: byteCount)
                if let provider = CGDataProvider(data: data as CFData) {
                    let bitmapInfo = CGBitmapInfo(
                        rawValue: CGImageAlphaInfo.last.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
                    )
                    cachedImage = CGImage(
                        width: srcW,
                        height: srcH,
                        bitsPerComponent: 8,
                        bitsPerPixel: 32,
                        bytesPerRow: srcW * 4,
                        space: colorSpace,
                        bitmapInfo: bitmapInfo,
                        provider: provider,
                        decode: nil,
                        shouldInterpolate: false,
                        intent: .defaultIntent
                    )
                }
            }
            return true
        }

        srcW = 0
        srcH = 0
        srcRgba.removeAll(keepingCapacity: false)
        cachedImage = nil
        fetchedBridgeRev = curRev
        return true
    }

    func computeDrawRect(in viewSize: CGSize) -> RefDrawRect {
        guard srcW > 0, srcH > 0, viewSize.width > 1.0, viewSize.height > 1.0 else {
            return RefDrawRect(rect: .zero, effScale: 1.0, valid: false)
        }
        let iw = CGFloat(srcW)
        let ih = CGFloat(srcH)
        let baseScale = min(viewSize.width / iw, viewSize.height / ih)
        let effScale = baseScale * CGFloat(zoom)
        let dw = iw * effScale
        let dh = ih * effScale
        let dx = (viewSize.width - dw) * 0.5 + CGFloat(panX)
        let dy = (viewSize.height - dh) * 0.5 + CGFloat(panY)
        return RefDrawRect(rect: CGRect(x: dx, y: dy, width: dw, height: dh), effScale: effScale, valid: dw > 0.5 && dh > 0.5)
    }

    func localToUv(_ point: CGPoint, in viewSize: CGSize, clampToImage: Bool) -> (Double, Double)? {
        let dr = computeDrawRect(in: viewSize)
        guard dr.valid else { return nil }
        let u = Double((point.x - dr.rect.minX) / dr.rect.width)
        let v = Double((point.y - dr.rect.minY) / dr.rect.height)
        if !clampToImage && (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0) {
            return nil
        }
        return (min(max(u, 0.0), 1.0), min(max(v, 0.0), 1.0))
    }

    func sampleLocalArgb(u: Double, v: Double) -> UInt32 {
        guard srcW > 0, srcH > 0, srcRgba.count >= srcW * srcH * 4 else { return 0 }
        let sx = min(srcW - 1, max(0, Int(floor(min(max(u, 0.0), 1.0) * Double(srcW)))))
        let sy = min(srcH - 1, max(0, Int(floor(min(max(v, 0.0), 1.0) * Double(srcH)))))
        let off = (sy * srcW + sx) * 4
        return (0xFF << 24)
            | (UInt32(srcRgba[off]) << 16)
            | (UInt32(srcRgba[off + 1]) << 8)
            | UInt32(srcRgba[off + 2])
    }

    func syncViewToBridge() {
        let idBytes = Array(cardId.utf8)
        idBytes.withUnsafeBufferPointer { idBuf in
            _ = misarin_bridge_ref_view_update(idBuf.baseAddress, idBuf.count, zoom, panX, panY)
        }
    }

    func performEyedrop(at point: CGPoint, in viewSize: CGSize, commit: Bool, clampToImage: Bool) -> Bool {
        guard let (u, v) = localToUv(point, in: viewSize, clampToImage: clampToImage) else {
            return false
        }
        let idBytes = Array(cardId.utf8)
        let argb: UInt32 = idBytes.withUnsafeBufferPointer { idBuf in
            misarin_bridge_ref_eyedrop(idBuf.baseAddress, idBuf.count, u, v, commit ? 1 : 0)
        }
        if argb != 0 {
            sampledArgb = argb
            hasSampledColor = true
            return true
        }
        return false
    }

    func zoomAt(focal point: CGPoint, factor: Double, viewSize: CGSize) -> Bool {
        guard !isEyedropperActive, dragMode != .eyedrop else { return false }
        let oldZoom = zoom
        let newZoom = min(max(oldZoom * factor, Self.minZoom), Self.maxZoom)
        guard abs(newZoom - oldZoom) > 1e-6 else { return false }
        let ratio = newZoom / oldZoom
        let cx = Double(viewSize.width) * 0.5
        let cy = Double(viewSize.height) * 0.5
        let mx = Double(point.x)
        let my = Double(point.y)
        panX = (mx - cx) - ((mx - cx) - panX) * ratio
        panY = (my - cy) - ((my - cy) - panY) * ratio
        zoom = newZoom
        syncViewToBridge()
        return true
    }

    func draw(in ctx: CGContext, viewSize: CGSize) {
        guard viewSize.width > 0.5, viewSize.height > 0.5 else { return }
        let bounds = CGRect(origin: .zero, size: viewSize)

        // Strictly clip all rendering to the view's own bounds (prevents macOS 14+ NSView overflow
        // over titlebar / toolbar / sibling strips when panned or zoomed).
        ctx.saveGState()
        ctx.clip(to: bounds)
        defer { ctx.restoreGState() }

        // 1. Neutral darkroom / light surround synced with `darkBrightness`
        let bg: CGFloat = isDark ? darkBackgroundGray() : (234.0 / 255.0)
        ctx.setFillColor(red: bg, green: bg, blue: bg, alpha: 1.0)
        ctx.fill(bounds)

        let dr = computeDrawRect(in: viewSize)
        if dr.valid, let img = cachedImage {
            let clippedImgRect = bounds.intersection(dr.rect)
            if !clippedImgRect.isEmpty {
                // 2. Transparency checkerboard clipped to intersection of bounds & image rect
                ctx.saveGState()
                ctx.clip(to: clippedImgRect)
                let tile: CGFloat = 8.0
                let cA: CGFloat = isDark ? (48.0 / 255.0) : (216.0 / 255.0)
                let cB: CGFloat = isDark ? (38.0 / 255.0) : (236.0 / 255.0)
                ctx.setFillColor(red: cB, green: cB, blue: cB, alpha: 1.0)
                ctx.fill(clippedImgRect)
                ctx.setFillColor(red: cA, green: cA, blue: cA, alpha: 1.0)
                let col0 = Int(floor(clippedImgRect.minX / tile))
                let col1 = Int(ceil(clippedImgRect.maxX / tile))
                let row0 = Int(floor(clippedImgRect.minY / tile))
                let row1 = Int(ceil(clippedImgRect.maxY / tile))
                for row in row0..<row1 {
                    for col in col0..<col1 where ((row + col) & 1) == 0 {
                        ctx.fill(CGRect(x: CGFloat(col) * tile, y: CGFloat(row) * tile, width: tile, height: tile))
                    }
                }

                // 3. Draw image (flipped locally because macOS view is flipped top-down, strict nearest-neighbor)
                ctx.interpolationQuality = .none
                ctx.translateBy(x: 0, y: dr.rect.minY + dr.rect.maxY)
                ctx.scaleBy(x: 1.0, y: -1.0)
                ctx.draw(img, in: dr.rect)
                ctx.restoreGState()

                // Subtle 1px frame border around image (clipped to bounds by outer clip)
                ctx.saveGState()
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: isDark ? 0.10 : 0.18)
                ctx.setLineWidth(1.0)
                ctx.stroke(dr.rect.insetBy(dx: 0.5, dy: 0.5))
                ctx.restoreGState()
            }
        }

        // 4. Eyedropper crosshair & live sampled color preview ring
        if hoverActive && isEyedropperActive && srcW > 0 && srcH > 0 {
            let x = hoverPoint.x
            let y = hoverPoint.y
            let arm: CGFloat = 9.0

            if let (u, v) = localToUv(hoverPoint, in: viewSize, clampToImage: dragMode == .eyedrop) {
                let col = (dragMode == .eyedrop && hasSampledColor) ? sampledArgb : sampleLocalArgb(u: u, v: v)
                if col != 0 {
                    let rf = CGFloat((col >> 16) & 0xFF) / 255.0
                    let gf = CGFloat((col >> 8) & 0xFF) / 255.0
                    let bf = CGFloat(col & 0xFF) / 255.0
                    let ringRect = CGRect(x: x - 17.0, y: y - 17.0, width: 34.0, height: 34.0)
                    ctx.saveGState()
                    ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.88)
                    ctx.setLineWidth(8.0)
                    ctx.strokeEllipse(in: ringRect)
                    ctx.setStrokeColor(red: rf, green: gf, blue: bf, alpha: 1.0)
                    ctx.setLineWidth(5.0)
                    ctx.strokeEllipse(in: ringRect)
                    ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.92)
                    ctx.setLineWidth(1.2)
                    ctx.strokeEllipse(in: ringRect.insetBy(dx: 2.5, dy: 2.5))
                    ctx.restoreGState()
                }
            }

            ctx.saveGState()
            ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.88)
            ctx.setLineWidth(3.0)
            ctx.move(to: CGPoint(x: x - arm, y: y))
            ctx.addLine(to: CGPoint(x: x + arm, y: y))
            ctx.move(to: CGPoint(x: x, y: y - arm))
            ctx.addLine(to: CGPoint(x: x, y: y + arm))
            ctx.strokePath()

            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
            ctx.setLineWidth(1.2)
            ctx.move(to: CGPoint(x: x - arm, y: y))
            ctx.addLine(to: CGPoint(x: x + arm, y: y))
            ctx.move(to: CGPoint(x: x, y: y - arm))
            ctx.addLine(to: CGPoint(x: x, y: y + arm))
            ctx.strokePath()
            ctx.restoreGState()
        }
    }
}

// MARK: - macOS AppKit View

#if os(macOS)
@MainActor
private final class MacReferenceViewerNSView: NSView {
    let renderer = ReferenceViewerRenderer()
    private var lastDragPoint: CGPoint = .zero
    private var trackingAreaRef: NSTrackingArea?
    private var liveRefreshTimer: Timer?

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        clipsToBounds = true
        layer?.masksToBounds = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        clipsToBounds = true
        layer?.masksToBounds = true
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil {
            startLiveRefreshTimerIfNeeded()
        } else {
            stopLiveRefreshTimer()
        }
    }

    func startLiveRefreshTimerIfNeeded() {
        guard liveRefreshTimer == nil else { return }
        let timer = Timer(timeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, let win = self.window, win.isVisible, !self.isHiddenOrHasHiddenAncestor else {
                    return
                }
                if self.renderer.pollBridgeRevisionIfNeeded() {
                    self.needsDisplay = true
                }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        liveRefreshTimer = timer
    }

    func stopLiveRefreshTimer() {
        liveRefreshTimer?.invalidate()
        liveRefreshTimer = nil
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = trackingAreaRef {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingAreaRef = area
    }

    private func syncOptionFlag(_ flags: NSEvent.ModifierFlags) {
        let opt = flags.contains(.option)
        if opt != renderer.optionHeld {
            renderer.optionHeld = opt
            needsDisplay = true
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        renderer.draw(in: ctx, viewSize: bounds.size)
    }

    override func flagsChanged(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
    }

    override func mouseEntered(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        renderer.hoverActive = true
        renderer.hoverPoint = convert(event.locationInWindow, from: nil)
        needsDisplay = true
    }

    override func mouseExited(with event: NSEvent) {
        if renderer.dragMode == .none {
            renderer.hoverActive = false
            needsDisplay = true
        }
    }

    override func mouseMoved(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        renderer.hoverActive = true
        renderer.hoverPoint = convert(event.locationInWindow, from: nil)
        if renderer.isEyedropperActive {
            needsDisplay = true
        }
    }

    override func scrollWheel(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        let pt = convert(event.locationInWindow, from: nil)
        let dy = Double(event.scrollingDeltaY)
        guard abs(dy) > 1e-6 else { return }
        let factor: Double
        if event.hasPreciseScrollingDeltas {
            factor = exp(min(max(dy, -120.0), 120.0) * 0.008)
        } else {
            factor = pow(1.12, min(max(dy, -6.0), 6.0))
        }
        if renderer.zoomAt(focal: pt, factor: factor, viewSize: bounds.size) {
            needsDisplay = true
        }
    }

    override func magnify(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        let pt = convert(event.locationInWindow, from: nil)
        let factor = max(0.2, 1.0 + Double(event.magnification))
        if renderer.zoomAt(focal: pt, factor: factor, viewSize: bounds.size) {
            needsDisplay = true
        }
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        syncOptionFlag(event.modifierFlags)
        let pt = convert(event.locationInWindow, from: nil)
        renderer.hoverActive = true
        renderer.hoverPoint = pt
        lastDragPoint = pt

        if renderer.isEyedropperActive {
            if renderer.performEyedrop(at: pt, in: bounds.size, commit: false, clampToImage: false) {
                renderer.dragMode = .eyedrop
            } else {
                renderer.dragMode = .none
            }
            needsDisplay = true
        } else {
            renderer.dragMode = .pan
        }
    }

    override func mouseDragged(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        let pt = convert(event.locationInWindow, from: nil)
        renderer.hoverActive = true
        renderer.hoverPoint = pt

        switch renderer.dragMode {
        case .eyedrop:
            _ = renderer.performEyedrop(at: pt, in: bounds.size, commit: false, clampToImage: true)
            needsDisplay = true
        case .pan:
            if renderer.isEyedropperActive {
                needsDisplay = true
                return
            }
            let dx = Double(pt.x - lastDragPoint.x)
            let dy = Double(pt.y - lastDragPoint.y)
            lastDragPoint = pt
            renderer.panX += dx
            renderer.panY += dy
            renderer.syncViewToBridge()
            needsDisplay = true
        case .none:
            break
        }
    }

    override func mouseUp(with event: NSEvent) {
        syncOptionFlag(event.modifierFlags)
        let pt = convert(event.locationInWindow, from: nil)
        renderer.hoverPoint = pt
        if renderer.dragMode == .eyedrop {
            _ = renderer.performEyedrop(at: pt, in: bounds.size, commit: true, clampToImage: true)
        } else if renderer.dragMode == .pan {
            renderer.syncViewToBridge()
        }
        renderer.dragMode = .none
        needsDisplay = true
    }
}

private struct MacReferenceViewerRepresentable: NSViewRepresentable {
    let props: ReferenceViewerNativeProps
    let actions: ReferenceViewerNativeActions
    let dark: Bool

    func makeNSView(context: Context) -> MacReferenceViewerNSView {
        let view = MacReferenceViewerNSView(frame: .zero)
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateNSView(_ view: MacReferenceViewerNSView, context: Context) {
        if view.renderer.applyProps(props, dark: dark) {
            view.needsDisplay = true
        }
    }

    static func dismantleNSView(_ nsView: MacReferenceViewerNSView, coordinator: ()) {
        nsView.stopLiveRefreshTimer()
    }
}
#endif

// MARK: - iOS / iPadOS UIKit View

#if os(iOS)
@MainActor
private final class IOSReferenceViewerUIView: UIView {
    let renderer = ReferenceViewerRenderer()
    private var lastTouchPoint: CGPoint = .zero
    private var lastPinchScale: CGFloat = 1.0
    private var liveRefreshTimer: Timer?

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        clipsToBounds = true
        layer.masksToBounds = true
        isMultipleTouchEnabled = true

        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
        addGestureRecognizer(pinch)
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            startLiveRefreshTimerIfNeeded()
        } else {
            stopLiveRefreshTimer()
        }
    }

    func startLiveRefreshTimerIfNeeded() {
        guard liveRefreshTimer == nil else { return }
        let timer = Timer(timeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.window != nil, !self.isHidden else { return }
                if self.renderer.pollBridgeRevisionIfNeeded() {
                    self.setNeedsDisplay()
                }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        liveRefreshTimer = timer
    }

    func stopLiveRefreshTimer() {
        liveRefreshTimer?.invalidate()
        liveRefreshTimer = nil
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    @objc private func handlePinch(_ g: UIPinchGestureRecognizer) {
        if g.state == .began {
            lastPinchScale = 1.0
            renderer.dragMode = .none
        } else if g.state == .changed {
            let factor = Double(g.scale / max(0.01, lastPinchScale))
            lastPinchScale = g.scale
            let pt = g.location(in: self)
            if renderer.zoomAt(focal: pt, factor: factor, viewSize: bounds.size) {
                setNeedsDisplay()
            }
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        renderer.draw(in: ctx, viewSize: bounds.size)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard (event?.allTouches?.count ?? 1) == 1, let t = touches.first else {
            renderer.dragMode = .none
            return
        }
        let pt = t.location(in: self)
        renderer.hoverActive = true
        renderer.hoverPoint = pt
        lastTouchPoint = pt

        if renderer.isEyedropperActive {
            if renderer.performEyedrop(at: pt, in: bounds.size, commit: false, clampToImage: false) {
                renderer.dragMode = .eyedrop
            } else {
                renderer.dragMode = .none
            }
            setNeedsDisplay()
        } else {
            renderer.dragMode = .pan
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard (event?.allTouches?.count ?? 1) == 1, let t = touches.first else {
            renderer.dragMode = .none
            return
        }
        let pt = t.location(in: self)
        renderer.hoverPoint = pt
        switch renderer.dragMode {
        case .eyedrop:
            _ = renderer.performEyedrop(at: pt, in: bounds.size, commit: false, clampToImage: true)
            setNeedsDisplay()
        case .pan:
            let dx = Double(pt.x - lastTouchPoint.x)
            let dy = Double(pt.y - lastTouchPoint.y)
            lastTouchPoint = pt
            renderer.panX += dx
            renderer.panY += dy
            renderer.syncViewToBridge()
            setNeedsDisplay()
        case .none:
            break
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = touches.first {
            let pt = t.location(in: self)
            renderer.hoverPoint = pt
            if renderer.dragMode == .eyedrop {
                _ = renderer.performEyedrop(at: pt, in: bounds.size, commit: true, clampToImage: true)
            } else if renderer.dragMode == .pan {
                renderer.syncViewToBridge()
            }
        }
        renderer.dragMode = .none
        renderer.hoverActive = false
        setNeedsDisplay()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        renderer.dragMode = .none
        renderer.hoverActive = false
        setNeedsDisplay()
    }
}

private struct IOSReferenceViewerRepresentable: UIViewRepresentable {
    let props: ReferenceViewerNativeProps
    let actions: ReferenceViewerNativeActions
    let dark: Bool

    func makeUIView(context: Context) -> IOSReferenceViewerUIView {
        let view = IOSReferenceViewerUIView(frame: .zero)
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateUIView(_ view: IOSReferenceViewerUIView, context: Context) {
        if view.renderer.applyProps(props, dark: dark) {
            view.setNeedsDisplay()
        }
    }

    static func dismantleUIView(_ uiView: IOSReferenceViewerUIView, coordinator: ()) {
        uiView.stopLiveRefreshTimer()
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: reference_viewer`)

struct ReferenceViewerNativeView: View {
    let props: ReferenceViewerNativeProps
    let actions: ReferenceViewerNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacReferenceViewerRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #elseif os(iOS)
        IOSReferenceViewerRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #else
        Color.clear
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #endif
    }
}
