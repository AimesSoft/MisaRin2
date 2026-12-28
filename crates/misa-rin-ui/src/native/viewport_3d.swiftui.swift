import SwiftUI
import CoreGraphics
import CoreText
import Foundation
import QuartzCore
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_viewport3d_revision")
private func misarin_bridge_viewport3d_revision(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int
) -> UInt64

@_silgen_name("misarin_bridge_viewport3d_copy_bgra_premul")
private func misarin_bridge_viewport3d_copy_bgra_premul(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ outPtr: UnsafeMutablePointer<UInt8>?,
    _ outCap: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_orbit")
private func misarin_bridge_viewport3d_orbit(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ dyawDeg: Double,
    _ dpitchDeg: Double
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_pan")
private func misarin_bridge_viewport3d_pan(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ dxNorm: Double,
    _ dyNorm: Double
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_roll")
private func misarin_bridge_viewport3d_roll(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ drollDeg: Double
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_zoom")
private func misarin_bridge_viewport3d_zoom(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ factor: Double
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_reset")
private func misarin_bridge_viewport3d_reset(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_resize")
private func misarin_bridge_viewport3d_resize(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ width: UInt32,
    _ height: UInt32
) -> Int32

@_silgen_name("misarin_bridge_viewport3d_pointer")
private func misarin_bridge_viewport3d_pointer(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ phase: UInt32,
    _ u: Double,
    _ v: Double,
    _ button: UInt32,
    _ modifiers: UInt32
) -> Int32

// MARK: - Zero-Copy Retained Pixel Buffer Pool

private final class PixelBufferBox: @unchecked Sendable {
    let bytes: UnsafeMutablePointer<UInt8>
    let capacity: Int

    init(capacity: Int) {
        let cap = max(capacity, 64)
        self.bytes = UnsafeMutablePointer<UInt8>.allocate(capacity: cap)
        self.capacity = cap
    }

    deinit {
        bytes.deallocate()
    }
}

private func releasePixelBufferBox(
    _ info: UnsafeMutableRawPointer?,
    _ data: UnsafeRawPointer,
    _ size: Int
) {
    guard let info else { return }
    Unmanaged<PixelBufferBox>.fromOpaque(info).release()
}

private func makeCheckerboardTileCGImage(dark: Bool) -> CGImage? {
    let tilePx = 16
    let half = 8
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo(
        rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue
            | CGBitmapInfo.byteOrder32Little.rawValue
    )
    guard let ctx = CGContext(
        data: nil,
        width: tilePx,
        height: tilePx,
        bitsPerComponent: 8,
        bytesPerRow: tilePx * 4,
        space: colorSpace,
        bitmapInfo: bitmapInfo.rawValue
    ) else {
        return nil
    }
    let cA: CGFloat = dark ? (42.0 / 255.0) : (218.0 / 255.0)
    let cB: CGFloat = dark ? (34.0 / 255.0) : (234.0 / 255.0)
    ctx.setFillColor(red: cB, green: cB, blue: cB, alpha: 1.0)
    ctx.fill(CGRect(x: 0, y: 0, width: tilePx, height: tilePx))
    ctx.setFillColor(red: cA, green: cA, blue: cA, alpha: 1.0)
    ctx.fill(CGRect(x: 0, y: 0, width: half, height: half))
    ctx.fill(CGRect(x: half, y: half, width: half, height: half))
    return ctx.makeImage()
}

// MARK: - Shared CoreGraphics 3D Viewport Renderer

@MainActor
private final class Viewport3dRenderer {
    /// Orbit drag sensitivity in degrees per logical point.
    static let orbitDegPerPoint: Double = 0.45

    /// 2x3 six-view labels in exact row-major order matching `bedrock_renderer.rs`
    /// (`cols = 2, rows = 3`: row 0 = [正, 底], row 1 = [背, 左], row 2 = [顶, 右]).
    nonisolated static let sixViewLabels: [String] = ["正", "底", "背", "左", "顶", "右"]

    nonisolated static let sharedColorSpace: CGColorSpace = CGColorSpaceCreateDeviceRGB()
    nonisolated(unsafe) static let sharedBadgeFont: CTFont =
        CTFontCreateUIFontForLanguage(.label, 10.5, nil)
        ?? CTFontCreateWithName("HelveticaNeue-Medium" as CFString, 10.5, nil)

    static let darkCheckerTile: CGImage? = makeCheckerboardTileCGImage(dark: true)
    static let lightCheckerTile: CGImage? = makeCheckerboardTileCGImage(dark: false)

    #if os(macOS)
    static let darkCheckerPatternColor: CGColor? = {
        guard let tile = darkCheckerTile else { return nil }
        let img = NSImage(cgImage: tile, size: NSSize(width: 16, height: 16))
        return NSColor(patternImage: img).cgColor
    }()

    static let lightCheckerPatternColor: CGColor? = {
        guard let tile = lightCheckerTile else { return nil }
        let img = NSImage(cgImage: tile, size: NSSize(width: 16, height: 16))
        return NSColor(patternImage: img).cgColor
    }()
    #endif

    var viewportId: String = ""
    var sixView: Bool = false
    var isDark: Bool = true

    /// `bedrock:*` viewports always render an opaque background; only `cube3d:*` needs a checkerboard.
    var isOpaqueViewport: Bool {
        viewportId.hasPrefix("bedrock:")
    }

    private(set) var srcW: Int = 0
    private(set) var srcH: Int = 0
    private(set) var cachedImage: CGImage?

    private var viewportIdUtf8: [UInt8] = []
    private var fetchedBridgeRev: UInt64 = 0
    private var lastPropRev: Int64 = -1
    private var pixelSlots: [PixelBufferBox] = []
    private var nextSlotIndex: Int = 0
    private var lastAllocatedBytes: Int = 0
    private var lastNotifiedW: UInt32 = 0
    private var lastNotifiedH: UInt32 = 0

    private func withViewportId<R>(_ body: (UnsafePointer<UInt8>?, Int) -> R) -> R? {
        guard !viewportIdUtf8.isEmpty else { return nil }
        return viewportIdUtf8.withUnsafeBufferPointer { buf in
            body(buf.baseAddress, buf.count)
        }
    }

    private func bridgeRevision() -> UInt64 {
        withViewportId { ptr, len in
            misarin_bridge_viewport3d_revision(ptr, len)
        } ?? 0
    }

    /// Acquires a buffer slot that is guaranteed NOT referenced by any in-flight `CGImage`/`CALayer`.
    /// Alternates cleanly between `bufA` / `bufB` (expanding to a 3rd slot only during bursts),
    /// eliminating per-frame 2.5MB `Data(bytes:count:)` allocations and copies.
    private func acquireWritableSlot(minCapacity: Int) -> (box: PixelBufferBox, slotIndex: Int) {
        let count = pixelSlots.count
        if count > 0 {
            for offset in 0..<count {
                let idx = (nextSlotIndex + offset) % count
                if isKnownUniquelyReferenced(&pixelSlots[idx]) {
                    if pixelSlots[idx].capacity < minCapacity {
                        pixelSlots[idx] = PixelBufferBox(capacity: minCapacity)
                    }
                    nextSlotIndex = (idx + 1) % count
                    return (pixelSlots[idx], idx)
                }
            }
        }

        let cap = max(minCapacity, max(lastAllocatedBytes, 64))
        let fresh = PixelBufferBox(capacity: cap)
        if pixelSlots.count < 3 {
            let idx = pixelSlots.count
            pixelSlots.append(fresh)
            nextSlotIndex = (idx + 1) % pixelSlots.count
            return (fresh, idx)
        } else {
            let idx = nextSlotIndex % pixelSlots.count
            pixelSlots[idx] = fresh
            nextSlotIndex = (idx + 1) % pixelSlots.count
            return (fresh, idx)
        }
    }

    func applyProps(_ props: Viewport3dNativeProps, dark: Bool) -> Bool {
        var changed = false
        if dark != isDark {
            isDark = dark
            changed = true
        }
        let idChanged = (props.viewportId != viewportId)
        if idChanged {
            viewportId = props.viewportId
            viewportIdUtf8 = Array(viewportId.utf8)
            fetchedBridgeRev = 0
            lastNotifiedW = 0
            lastNotifiedH = 0
            if viewportId.isEmpty {
                srcW = 0
                srcH = 0
                cachedImage = nil
                pixelSlots.removeAll(keepingCapacity: false)
                nextSlotIndex = 0
                lastAllocatedBytes = 0
            }
            changed = true
        }
        if props.sixView != sixView {
            sixView = props.sixView
            changed = true
        }
        let propRevChanged = (props.revision != lastPropRev)
        if propRevChanged {
            lastPropRev = props.revision
        }
        if refreshPixelsIfNeeded(force: idChanged || propRevChanged) {
            changed = true
        }
        return changed
    }

    /// Lightweight idle check: performs a single bridge revision lookup and only copies pixels when changed.
    @discardableResult
    func pollBridgeRevisionIfNeeded() -> Bool {
        guard !viewportId.isEmpty else { return false }
        let curRev = bridgeRevision()
        if curRev == fetchedBridgeRev && (curRev == 0 || cachedImage != nil) {
            return false
        }
        return refreshPixelsIfNeeded(force: false)
    }

    @discardableResult
    func refreshPixelsIfNeeded(force: Bool) -> Bool {
        guard !viewportId.isEmpty else {
            let hadImage = (cachedImage != nil)
            srcW = 0
            srcH = 0
            cachedImage = nil
            fetchedBridgeRev = 0
            return hadImage
        }

        let curRev = bridgeRevision()
        if !force && curRev == fetchedBridgeRev && (curRev == 0 || cachedImage != nil) {
            return false
        }

        var (slot, slotIdx) = acquireWritableSlot(minCapacity: max(lastAllocatedBytes, 64))
        var w: UInt32 = 0
        var h: UInt32 = 0
        let res: Int32 = withViewportId { idPtr, idLen in
            var status = misarin_bridge_viewport3d_copy_bgra_premul(
                idPtr, idLen, slot.bytes, slot.capacity, &w, &h
            )
            if status < 0 {
                let required = Int(-status)
                if required > 0 {
                    lastAllocatedBytes = max(lastAllocatedBytes, required)
                    let grown = PixelBufferBox(capacity: required)
                    pixelSlots[slotIdx] = grown
                    slot = grown
                    status = misarin_bridge_viewport3d_copy_bgra_premul(
                        idPtr, idLen, slot.bytes, slot.capacity, &w, &h
                    )
                }
            }
            return status
        } ?? 0

        if res > 0 && w > 0 && h > 0 {
            let byteCount = Int(w) * Int(h) * 4
            if slot.capacity >= byteCount {
                lastAllocatedBytes = max(lastAllocatedBytes, byteCount)
                srcW = Int(w)
                srcH = Int(h)
                fetchedBridgeRev = curRev
                let retainedInfo = Unmanaged.passRetained(slot).toOpaque()
                if let provider = CGDataProvider(
                    dataInfo: retainedInfo,
                    data: slot.bytes,
                    size: byteCount,
                    releaseData: releasePixelBufferBox
                ) {
                    // Premultiplied BGRA8 in memory ([B, G, R, A]) == byteOrder32Little + premultipliedFirst.
                    let bitmapInfo = CGBitmapInfo(
                        rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue
                            | CGBitmapInfo.byteOrder32Little.rawValue
                    )
                    cachedImage = CGImage(
                        width: srcW,
                        height: srcH,
                        bitsPerComponent: 8,
                        bitsPerPixel: 32,
                        bytesPerRow: srcW * 4,
                        space: Self.sharedColorSpace,
                        bitmapInfo: bitmapInfo,
                        provider: provider,
                        decode: nil,
                        shouldInterpolate: false,
                        intent: .defaultIntent
                    )
                } else {
                    Unmanaged<PixelBufferBox>.fromOpaque(retainedInfo).release()
                }
                return true
            }
        }

        let hadFrame = (cachedImage != nil)
        srcW = 0
        srcH = 0
        cachedImage = nil
        fetchedBridgeRev = curRev
        return hadFrame
    }

    @discardableResult
    func notifyResize(viewSize: CGSize, backingScale: CGFloat) -> (dispatched: Bool, frameChanged: Bool) {
        guard !viewportId.isEmpty, viewSize.width >= 2.0, viewSize.height >= 2.0 else {
            return (false, false)
        }
        let clampedScale = min(max(backingScale.isFinite ? backingScale : 1.0, 1.0), 3.0)
        let pw = UInt32(min(max(Int((viewSize.width * clampedScale).rounded()), 64), 1600))
        let ph = UInt32(min(max(Int((viewSize.height * clampedScale).rounded()), 64), 1600))
        if pw == lastNotifiedW && ph == lastNotifiedH {
            return (false, false)
        }
        lastNotifiedW = pw
        lastNotifiedH = ph
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_resize(ptr, len, pw, ph)
        } ?? 0
        if handled != 0 {
            return (true, pollBridgeRevisionIfNeeded())
        }
        return (false, false)
    }

    @discardableResult
    func orbit(dx: Double, dy: Double) -> Bool {
        guard !viewportId.isEmpty, dx.isFinite, dy.isFinite else { return false }
        let dyaw = dx * Self.orbitDegPerPoint
        let dpitch = dy * Self.orbitDegPerPoint
        guard abs(dyaw) > 1e-6 || abs(dpitch) > 1e-6 else { return false }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_orbit(ptr, len, dyaw, dpitch)
        } ?? 0
        if handled != 0 {
            return pollBridgeRevisionIfNeeded()
        }
        return false
    }

    @discardableResult
    func pan(dx: Double, dy: Double, viewSize: CGSize) -> Bool {
        guard !viewportId.isEmpty, !sixView, dx.isFinite, dy.isFinite else { return false }
        let rect = computeDrawRect(in: viewSize) ?? CGRect(origin: .zero, size: viewSize)
        let dw = max(Double(rect.width), 1.0)
        let dh = max(Double(rect.height), 1.0)
        let dxNorm = dx / dw
        let dyNorm = dy / dh
        guard abs(dxNorm) > 1e-7 || abs(dyNorm) > 1e-7 else { return false }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_pan(ptr, len, dxNorm, dyNorm)
        } ?? 0
        if handled != 0 {
            return pollBridgeRevisionIfNeeded()
        }
        return false
    }

    @discardableResult
    func roll(drollDeg: Double) -> Bool {
        guard !viewportId.isEmpty, !sixView, drollDeg.isFinite, abs(drollDeg) > 1e-5 else {
            return false
        }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_roll(ptr, len, drollDeg)
        } ?? 0
        if handled != 0 {
            return pollBridgeRevisionIfNeeded()
        }
        return false
    }

    @discardableResult
    func zoom(factor: Double) -> Bool {
        guard !viewportId.isEmpty, factor.isFinite, factor > 0.0 else { return false }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_zoom(ptr, len, factor)
        } ?? 0
        if handled != 0 {
            return pollBridgeRevisionIfNeeded()
        }
        return false
    }

    @discardableResult
    func reset() -> Bool {
        guard !viewportId.isEmpty else { return false }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_reset(ptr, len)
        } ?? 0
        if handled != 0 {
            return pollBridgeRevisionIfNeeded()
        }
        return false
    }

    func normalizedUV(point: CGPoint, viewSize: CGSize) -> (Double, Double) {
        let rect = computeDrawRect(in: viewSize) ?? CGRect(origin: .zero, size: viewSize)
        let rw = max(Double(rect.width), 1.0)
        let rh = max(Double(rect.height), 1.0)
        let u = min(max((Double(point.x) - Double(rect.minX)) / rw, 0.0), 1.0)
        let v = min(max((Double(point.y) - Double(rect.minY)) / rh, 0.0), 1.0)
        return (u, v)
    }

    @discardableResult
    func pointer(
        phase: UInt32,
        u: Double,
        v: Double,
        button: UInt32,
        modifiers: UInt32
    ) -> (consumed: Bool, frameChanged: Bool) {
        guard !viewportId.isEmpty, u.isFinite, v.isFinite else { return (false, false) }
        let handled = withViewportId { ptr, len in
            misarin_bridge_viewport3d_pointer(ptr, len, phase, u, v, button, modifiers)
        } ?? 0
        if handled != 0 {
            return (true, pollBridgeRevisionIfNeeded())
        }
        return (false, false)
    }

    func computeDrawRect(in viewSize: CGSize) -> CGRect? {
        guard srcW > 0, srcH > 0, viewSize.width > 1.0, viewSize.height > 1.0 else {
            return nil
        }
        let iw = CGFloat(srcW)
        let ih = CGFloat(srcH)
        let scale = min(viewSize.width / iw, viewSize.height / ih)
        let dw = iw * scale
        let dh = ih * scale
        guard dw > 0.5, dh > 0.5 else { return nil }
        let dx = (viewSize.width - dw) * 0.5
        let dy = (viewSize.height - dh) * 0.5
        return CGRect(x: dx, y: dy, width: dw, height: dh)
    }

    private func drawCheckerboard(in ctx: CGContext, rect: CGRect) {
        guard !isOpaqueViewport else { return }
        guard let tile = isDark ? Self.darkCheckerTile : Self.lightCheckerTile else { return }
        ctx.saveGState()
        ctx.clip(to: rect)
        ctx.interpolationQuality = .none
        ctx.draw(tile, in: CGRect(x: 0.0, y: 0.0, width: 16.0, height: 16.0), byTiling: true)
        ctx.restoreGState()
    }

    nonisolated static func drawSixViewBadges(in ctx: CGContext, targetRect: CGRect) {
        guard targetRect.width >= 48.0, targetRect.height >= 48.0 else { return }
        let cols = 2
        let rows = 3
        let cellW = targetRect.width / CGFloat(cols)
        let cellH = targetRect.height / CGFloat(rows)
        let badgeW: CGFloat = 20.0
        let badgeH: CGFloat = 17.0
        let inset: CGFloat = 5.0
        let radius: CGFloat = 4.0

        let textColor = CGColor(colorSpace: sharedColorSpace, components: [1.0, 1.0, 1.0, 0.94])!

        for (idx, label) in sixViewLabels.enumerated() {
            let col = idx % cols
            let row = idx / cols
            let rx = targetRect.minX + CGFloat(col) * cellW + inset
            let ry = targetRect.minY + CGFloat(row) * cellH + inset
            let badgeRect = CGRect(x: rx, y: ry, width: badgeW, height: badgeH)

            let path = CGPath(roundedRect: badgeRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
            ctx.saveGState()
            ctx.setFillColor(red: 18.0 / 255.0, green: 20.0 / 255.0, blue: 26.0 / 255.0, alpha: 0.72)
            ctx.addPath(path)
            ctx.fillPath()
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.16)
            ctx.setLineWidth(0.75)
            ctx.addPath(path)
            ctx.strokePath()

            let attrs: [CFString: Any] = [
                kCTFontAttributeName: sharedBadgeFont,
                kCTForegroundColorAttributeName: textColor,
            ]
            if let attrStr = CFAttributedStringCreate(nil, label as CFString, attrs as CFDictionary) {
                let line = CTLineCreateWithAttributedString(attrStr)
                var ascent: CGFloat = 0
                var descent: CGFloat = 0
                var leading: CGFloat = 0
                let lineWidth = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
                let bx = badgeRect.minX + (badgeRect.width - lineWidth) * 0.5
                let by = badgeRect.minY + (badgeRect.height - (ascent + descent)) * 0.5 + ascent
                ctx.textMatrix = CGAffineTransform(scaleX: 1.0, y: -1.0)
                ctx.textPosition = CGPoint(x: bx, y: by)
                CTLineDraw(line, ctx)
            }
            ctx.restoreGState()
        }
    }

    func draw(in ctx: CGContext, viewSize: CGSize) {
        guard viewSize.width > 0.5, viewSize.height > 0.5 else { return }
        let bounds = CGRect(origin: .zero, size: viewSize)

        ctx.saveGState()
        ctx.clip(to: bounds)
        defer { ctx.restoreGState() }

        // 1. Neutral dark / light surround background
        if isDark {
            ctx.setFillColor(red: 30.0 / 255.0, green: 31.0 / 255.0, blue: 35.0 / 255.0, alpha: 1.0)
        } else {
            ctx.setFillColor(red: 232.0 / 255.0, green: 234.0 / 255.0, blue: 238.0 / 255.0, alpha: 1.0)
        }
        ctx.fill(bounds)

        let drawRect = computeDrawRect(in: viewSize)
        if let dr = drawRect, let img = cachedImage {
            // 2. Subtle tiled checkerboard inside the rendered viewport frame (cube3d:* only; skipped for bedrock:*)
            if !isOpaqueViewport {
                drawCheckerboard(in: ctx, rect: dr)
            }

            // 3. Draw Premultiplied BGRA8 CGImage crisp nearest-neighbor (flipped for top-down CGContext)
            ctx.saveGState()
            ctx.clip(to: dr)
            ctx.interpolationQuality = .none
            ctx.translateBy(x: 0.0, y: dr.minY + dr.maxY)
            ctx.scaleBy(x: 1.0, y: -1.0)
            ctx.draw(img, in: dr)
            ctx.restoreGState()

            // Subtle 1px frame border
            ctx.saveGState()
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: isDark ? 0.08 : 0.14)
            ctx.setLineWidth(1.0)
            ctx.stroke(dr.insetBy(dx: 0.5, dy: 0.5))
            ctx.restoreGState()
        } else if !isOpaqueViewport {
            drawCheckerboard(in: ctx, rect: bounds)
        }

        // 4. Optional 2x3 six-view labels (`正 / 底 / 背 / 左 / 顶 / 右`)
        if sixView {
            Self.drawSixViewBadges(in: ctx, targetRect: drawRect ?? bounds)
        }
    }
}

// MARK: - macOS AppKit View (Pure GPU CALayer Compositing + Retina + 120Hz Adaptive Polling)

#if os(macOS)
private final class SixViewBadgesLayer: CALayer {
    override func draw(in ctx: CGContext) {
        Viewport3dRenderer.drawSixViewBadges(in: ctx, targetRect: bounds)
    }
}

@MainActor
private final class MacViewport3dNSView: NSView {
    private static let highRateInterval: TimeInterval = 1.0 / 120.0
    private static let activeHoldDuration: CFTimeInterval = 0.6
    private static let idleTickStride: Int = 4

    private static let darkSurroundColor = CGColor(
        colorSpace: Viewport3dRenderer.sharedColorSpace,
        components: [30.0 / 255.0, 31.0 / 255.0, 35.0 / 255.0, 1.0]
    )!
    private static let lightSurroundColor = CGColor(
        colorSpace: Viewport3dRenderer.sharedColorSpace,
        components: [232.0 / 255.0, 234.0 / 255.0, 238.0 / 255.0, 1.0]
    )!
    private static let darkBorderColor = CGColor(
        colorSpace: Viewport3dRenderer.sharedColorSpace,
        components: [1.0, 1.0, 1.0, 0.08]
    )!
    private static let lightBorderColor = CGColor(
        colorSpace: Viewport3dRenderer.sharedColorSpace,
        components: [1.0, 1.0, 1.0, 0.14]
    )!

    let renderer = Viewport3dRenderer()
    var onResetCamera: (@MainActor () -> Void)?

    private let checkerLayer = CALayer()
    private let imageLayer = CALayer()
    private let frameBorderLayer = CALayer()
    private let badgesLayer = SixViewBadgesLayer()
    private var sublayersConfigured: Bool = false

    private var lastPresentedSrcW: Int = -1
    private var lastPresentedSrcH: Int = -1
    private var lastPresentedHasImage: Bool = false

    private var isDragging: Bool = false
    private var isPanning: Bool = false
    private var isRolling: Bool = false
    private var isPointerCaptured: Bool = false
    private var lastPointerUV: (Double, Double) = (0.5, 0.5)
    private var lastDragPoint: CGPoint = .zero
    private var lastPanPoint: CGPoint = .zero
    private var lastRollAngleRad: Double = 0.0
    private var liveRefreshTimer: Timer?
    private var lastActivityTime: CFTimeInterval = 0
    private var idleTickCounter: Int = 0

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        clipsToBounds = true
        // IMPORTANT: Do NOT access `self.layer` here while `window == nil`,
        // otherwise AppKit materializes a 1x backing layer before moving into a Retina window.

        checkerLayer.isHidden = true

        imageLayer.magnificationFilter = .nearest
        imageLayer.minificationFilter = .nearest
        imageLayer.contentsGravity = .resizeAspect

        frameBorderLayer.backgroundColor = nil
        frameBorderLayer.borderWidth = 1.0
        frameBorderLayer.isHidden = true

        badgesLayer.isOpaque = false
        badgesLayer.isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    private func currentBackingScale() -> CGFloat {
        if let winScale = window?.backingScaleFactor, winScale > 0 {
            return winScale
        }
        if let screenScale = NSScreen.main?.backingScaleFactor, screenScale > 0 {
            return screenScale
        }
        return 2.0
    }

    private func ensureSublayersConfigured() {
        guard !sublayersConfigured, window != nil, let rootLayer = self.layer else { return }
        sublayersConfigured = true
        rootLayer.masksToBounds = true
        rootLayer.addSublayer(checkerLayer)
        rootLayer.addSublayer(imageLayer)
        rootLayer.addSublayer(frameBorderLayer)
        rootLayer.addSublayer(badgesLayer)
    }

    func syncLayerBackingScale() {
        guard window != nil else { return }
        ensureSublayersConfigured()
        let scale = currentBackingScale()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer?.contentsScale = scale
        checkerLayer.contentsScale = scale
        imageLayer.contentsScale = scale
        frameBorderLayer.contentsScale = scale
        let badgesScaleChanged = (badgesLayer.contentsScale != scale)
        badgesLayer.contentsScale = scale
        if badgesScaleChanged && !badgesLayer.isHidden {
            badgesLayer.setNeedsDisplay()
        }
        CATransaction.commit()
    }

    func updateDisplayLayerFrame() {
        guard sublayersConfigured else { return }
        let b = bounds
        let drawRect = renderer.computeDrawRect(in: b.size)
        let targetRect = drawRect ?? b

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        imageLayer.frame = b
        if !checkerLayer.isHidden {
            checkerLayer.frame = targetRect
        }
        if let dr = drawRect, renderer.cachedImage != nil {
            frameBorderLayer.isHidden = false
            frameBorderLayer.frame = dr
        } else {
            frameBorderLayer.isHidden = true
        }
        if renderer.sixView {
            let oldSize = badgesLayer.bounds.size
            let wasHidden = badgesLayer.isHidden
            badgesLayer.isHidden = false
            badgesLayer.frame = targetRect
            if wasHidden || oldSize != targetRect.size {
                badgesLayer.setNeedsDisplay()
            }
        } else {
            badgesLayer.isHidden = true
        }
        CATransaction.commit()
    }

    func applyDisplayVisualState() {
        guard sublayersConfigured, let rootLayer = self.layer else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        rootLayer.backgroundColor = renderer.isDark ? Self.darkSurroundColor : Self.lightSurroundColor
        if renderer.isOpaqueViewport {
            checkerLayer.isHidden = true
        } else {
            checkerLayer.isHidden = false
            checkerLayer.backgroundColor = renderer.isDark
                ? Viewport3dRenderer.darkCheckerPatternColor
                : Viewport3dRenderer.lightCheckerPatternColor
        }
        imageLayer.isOpaque = renderer.isOpaqueViewport
        frameBorderLayer.borderColor = renderer.isDark ? Self.darkBorderColor : Self.lightBorderColor
        if !renderer.sixView {
            badgesLayer.isHidden = true
            badgesLayer.contents = nil
        }
        CATransaction.commit()
        updateDisplayLayerFrame()
    }

    func presentLatestFrame() {
        guard sublayersConfigured else { return }
        let curW = renderer.srcW
        let curH = renderer.srcH
        let hasImage = (renderer.cachedImage != nil)
        let geometryChanged =
            (curW != lastPresentedSrcW || curH != lastPresentedSrcH || hasImage != lastPresentedHasImage)
        lastPresentedSrcW = curW
        lastPresentedSrcH = curH
        lastPresentedHasImage = hasImage

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        imageLayer.contents = renderer.cachedImage
        if geometryChanged {
            let b = bounds
            let drawRect = renderer.computeDrawRect(in: b.size)
            let targetRect = drawRect ?? b
            imageLayer.frame = b
            if !checkerLayer.isHidden {
                checkerLayer.frame = targetRect
            }
            if let dr = drawRect, hasImage {
                frameBorderLayer.isHidden = false
                frameBorderLayer.frame = dr
            } else {
                frameBorderLayer.isHidden = true
            }
            if renderer.sixView {
                let oldSize = badgesLayer.bounds.size
                let wasHidden = badgesLayer.isHidden
                badgesLayer.isHidden = false
                badgesLayer.frame = targetRect
                if wasHidden || oldSize != targetRect.size {
                    badgesLayer.setNeedsDisplay()
                }
            }
        }
        CATransaction.commit()
    }

    func markActive() {
        lastActivityTime = CACurrentMediaTime()
        idleTickCounter = 0
        liveRefreshTimer?.tolerance = 0.0
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        updateDisplayLayerFrame()
        notifyCurrentSize()
    }

    override func layout() {
        super.layout()
        clipsToBounds = true
        if window != nil {
            ensureSublayersConfigured()
            layer?.masksToBounds = true
            updateDisplayLayerFrame()
            notifyCurrentSize()
        }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        if window != nil {
            ensureSublayersConfigured()
            syncLayerBackingScale()
            updateDisplayLayerFrame()
            notifyCurrentSize()
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil {
            ensureSublayersConfigured()
            syncLayerBackingScale()
            applyDisplayVisualState()
            presentLatestFrame()
            notifyCurrentSize()
            markActive()
            startLiveRefreshTimerIfNeeded()
            DispatchQueue.main.async { [weak self] in
                guard let self, self.window != nil else { return }
                self.ensureSublayersConfigured()
                self.syncLayerBackingScale()
                self.updateDisplayLayerFrame()
                self.notifyCurrentSize()
            }
        } else {
            if isPointerCaptured {
                _ = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
            }
            isDragging = false
            isPanning = false
            isRolling = false
            stopLiveRefreshTimer()
        }
    }

    func notifyCurrentSize() {
        guard let win = window else { return }
        let sz = bounds.size
        guard sz.width >= 2.0, sz.height >= 2.0 else { return }
        let scale = win.backingScaleFactor > 0
            ? win.backingScaleFactor
            : (NSScreen.main?.backingScaleFactor ?? 2.0)
        let res = renderer.notifyResize(viewSize: sz, backingScale: scale)
        if res.dispatched {
            markActive()
        }
        if res.frameChanged {
            presentLatestFrame()
        }
    }

    func startLiveRefreshTimerIfNeeded() {
        guard liveRefreshTimer == nil else { return }
        let timer = Timer(timeInterval: Self.highRateInterval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, let win = self.window, win.isVisible, !self.isHiddenOrHasHiddenAncestor else {
                    return
                }
                let now = CACurrentMediaTime()
                let isActive = self.isDragging || self.isPanning || self.isRolling || self.isPointerCaptured || (now - self.lastActivityTime) < Self.activeHoldDuration
                if !isActive {
                    self.idleTickCounter += 1
                    if self.idleTickCounter < Self.idleTickStride {
                        return
                    }
                    self.idleTickCounter = 0
                    self.liveRefreshTimer?.tolerance = 1.0 / 60.0
                } else {
                    self.idleTickCounter = 0
                    self.liveRefreshTimer?.tolerance = 0.0
                }
                if self.renderer.pollBridgeRevisionIfNeeded() {
                    self.markActive()
                    self.presentLatestFrame()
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

    private static func modifierMask(from flags: NSEvent.ModifierFlags) -> UInt32 {
        var mask: UInt32 = 0
        if flags.contains(.shift) { mask |= 1 }
        if flags.contains(.control) { mask |= 2 }
        if flags.contains(.option) { mask |= 4 }
        if flags.contains(.command) { mask |= 8 }
        return mask
    }

    private static func wrapAngleRad(_ delta: Double) -> Double {
        var d = delta
        while d > .pi { d -= 2.0 * .pi }
        while d < -.pi { d += 2.0 * .pi }
        return d
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        markActive()
        let pt = convert(event.locationInWindow, from: nil)
        if !renderer.sixView && event.modifierFlags.contains(.option) {
            isPointerCaptured = false
            isDragging = false
            isPanning = false
            isRolling = true
            lastRollAngleRad = atan2(Double(pt.y - bounds.midY), Double(pt.x - bounds.midX))
            return
        }
        if !renderer.sixView && event.modifierFlags.contains(.shift) {
            isPointerCaptured = false
            isDragging = false
            isRolling = false
            isPanning = true
            lastPanPoint = pt
            return
        }
        if !renderer.sixView {
            let uv = renderer.normalizedUV(point: pt, viewSize: bounds.size)
            let mods = Self.modifierMask(from: event.modifierFlags)
            let res = renderer.pointer(phase: 0, u: uv.0, v: uv.1, button: 0, modifiers: mods)
            if res.consumed {
                isPointerCaptured = true
                isDragging = false
                isPanning = false
                isRolling = false
                lastPointerUV = uv
                if res.frameChanged {
                    presentLatestFrame()
                }
                return
            }
        }
        isPointerCaptured = false
        isPanning = false
        isRolling = false
        if event.clickCount == 2 {
            isDragging = false
            _ = renderer.reset()
            onResetCamera?()
            presentLatestFrame()
            return
        }
        lastDragPoint = pt
        isDragging = true
    }

    override func mouseDragged(with event: NSEvent) {
        if isRolling {
            markActive()
            let pt = convert(event.locationInWindow, from: nil)
            let angle = atan2(Double(pt.y - bounds.midY), Double(pt.x - bounds.midX))
            let dDeg = Self.wrapAngleRad(angle - lastRollAngleRad) * 180.0 / .pi
            lastRollAngleRad = angle
            if renderer.roll(drollDeg: dDeg) {
                presentLatestFrame()
            }
            return
        }
        if isPanning {
            markActive()
            let pt = convert(event.locationInWindow, from: nil)
            let dx = Double(pt.x - lastPanPoint.x)
            let dy = Double(pt.y - lastPanPoint.y)
            lastPanPoint = pt
            if renderer.pan(dx: dx, dy: dy, viewSize: bounds.size) {
                presentLatestFrame()
            }
            return
        }
        if isPointerCaptured {
            markActive()
            let pt = convert(event.locationInWindow, from: nil)
            let uv = renderer.normalizedUV(point: pt, viewSize: bounds.size)
            let mods = Self.modifierMask(from: event.modifierFlags)
            lastPointerUV = uv
            let res = renderer.pointer(phase: 1, u: uv.0, v: uv.1, button: 0, modifiers: mods)
            if res.frameChanged {
                presentLatestFrame()
            }
            return
        }
        guard isDragging else { return }
        markActive()
        let pt = convert(event.locationInWindow, from: nil)
        let dx = Double(pt.x - lastDragPoint.x)
        let dy = Double(pt.y - lastDragPoint.y)
        lastDragPoint = pt
        if renderer.orbit(dx: dx, dy: dy) {
            presentLatestFrame()
        }
    }

    override func mouseUp(with event: NSEvent) {
        if isRolling {
            isRolling = false
            markActive()
            return
        }
        if isPanning {
            isPanning = false
            markActive()
            return
        }
        if isPointerCaptured {
            let pt = convert(event.locationInWindow, from: nil)
            let uv = renderer.normalizedUV(point: pt, viewSize: bounds.size)
            let mods = Self.modifierMask(from: event.modifierFlags)
            lastPointerUV = uv
            let res = renderer.pointer(phase: 2, u: uv.0, v: uv.1, button: 0, modifiers: mods)
            isPointerCaptured = false
            if res.frameChanged {
                presentLatestFrame()
            }
            markActive()
            return
        }
        isDragging = false
        markActive()
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        guard !renderer.sixView else { return }
        markActive()
        isPointerCaptured = false
        isDragging = false
        isPanning = true
        lastPanPoint = convert(event.locationInWindow, from: nil)
    }

    override func rightMouseDragged(with event: NSEvent) {
        guard isPanning else { return }
        markActive()
        let pt = convert(event.locationInWindow, from: nil)
        let dx = Double(pt.x - lastPanPoint.x)
        let dy = Double(pt.y - lastPanPoint.y)
        lastPanPoint = pt
        if renderer.pan(dx: dx, dy: dy, viewSize: bounds.size) {
            presentLatestFrame()
        }
    }

    override func rightMouseUp(with event: NSEvent) {
        isPanning = false
        markActive()
    }

    override func otherMouseDown(with event: NSEvent) {
        guard event.buttonNumber == 2, !renderer.sixView else {
            super.otherMouseDown(with: event)
            return
        }
        window?.makeFirstResponder(self)
        markActive()
        isPointerCaptured = false
        isDragging = false
        isPanning = true
        lastPanPoint = convert(event.locationInWindow, from: nil)
    }

    override func otherMouseDragged(with event: NSEvent) {
        guard isPanning, event.buttonNumber == 2 else {
            super.otherMouseDragged(with: event)
            return
        }
        markActive()
        let pt = convert(event.locationInWindow, from: nil)
        let dx = Double(pt.x - lastPanPoint.x)
        let dy = Double(pt.y - lastPanPoint.y)
        lastPanPoint = pt
        if renderer.pan(dx: dx, dy: dy, viewSize: bounds.size) {
            presentLatestFrame()
        }
    }

    override func otherMouseUp(with event: NSEvent) {
        if event.buttonNumber == 2 {
            isPanning = false
            markActive()
            return
        }
        super.otherMouseUp(with: event)
    }

    override func scrollWheel(with event: NSEvent) {
        if !renderer.sixView && event.modifierFlags.contains(.shift) {
            let dx = Double(event.scrollingDeltaX)
            let dy = Double(event.scrollingDeltaY)
            guard abs(dx) > 1e-6 || abs(dy) > 1e-6 else { return }
            markActive()
            let scale = event.hasPreciseScrollingDeltas ? 1.0 : 20.0
            if renderer.pan(dx: dx * scale, dy: dy * scale, viewSize: bounds.size) {
                presentLatestFrame()
            }
            return
        }
        let dy = Double(event.scrollingDeltaY)
        guard abs(dy) > 1e-6 else { return }
        markActive()
        let factor: Double
        if event.hasPreciseScrollingDeltas {
            factor = exp(min(max(dy, -120.0), 120.0) * 0.008)
        } else {
            factor = pow(1.12, min(max(dy, -6.0), 6.0))
        }
        if renderer.zoom(factor: factor) {
            presentLatestFrame()
        }
    }

    override func magnify(with event: NSEvent) {
        markActive()
        let factor = max(0.2, 1.0 + Double(event.magnification))
        if renderer.zoom(factor: factor) {
            presentLatestFrame()
        }
    }

    override func rotate(with event: NSEvent) {
        let dDeg = -Double(event.rotation)
        guard abs(dDeg) > 1e-5 else { return }
        markActive()
        if renderer.roll(drollDeg: dDeg) {
            presentLatestFrame()
        }
    }
}

private struct MacViewport3dRepresentable: NSViewRepresentable {
    let props: Viewport3dNativeProps
    let actions: Viewport3dNativeActions
    let dark: Bool

    func makeNSView(context: Context) -> MacViewport3dNSView {
        let view = MacViewport3dNSView(frame: .zero)
        view.onResetCamera = actions.resetCamera
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateNSView(_ view: MacViewport3dNSView, context: Context) {
        view.onResetCamera = actions.resetCamera
        let changed = view.renderer.applyProps(props, dark: dark)
        view.notifyCurrentSize()
        if changed {
            view.markActive()
            view.applyDisplayVisualState()
            view.presentLatestFrame()
        }
    }

    static func dismantleNSView(_ nsView: MacViewport3dNSView, coordinator: ()) {
        nsView.stopLiveRefreshTimer()
    }
}
#endif

// MARK: - iOS / iPadOS UIKit View

#if os(iOS)
@MainActor
private final class IOSViewport3dUIView: UIView, UIGestureRecognizerDelegate {
    let renderer = Viewport3dRenderer()
    var onResetCamera: (@MainActor () -> Void)?

    private var isDragging: Bool = false
    private var isPointerCaptured: Bool = false
    private var lastPointerUV: (Double, Double) = (0.5, 0.5)
    private var lastTouchPoint: CGPoint = .zero
    private var lastPinchScale: CGFloat = 1.0
    private var lastTwoFingerPan: CGPoint = .zero
    private var lastRotationRad: CGFloat = 0.0
    private var liveRefreshTimer: Timer?

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        clipsToBounds = true
        layer.masksToBounds = true
        isMultipleTouchEnabled = true

        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
        pinch.delegate = self
        addGestureRecognizer(pinch)

        let twoFingerPan = UIPanGestureRecognizer(target: self, action: #selector(handleTwoFingerPan(_:)))
        twoFingerPan.minimumNumberOfTouches = 2
        twoFingerPan.maximumNumberOfTouches = 2
        twoFingerPan.delegate = self
        addGestureRecognizer(twoFingerPan)

        let rotation = UIRotationGestureRecognizer(target: self, action: #selector(handleRotation(_:)))
        rotation.delegate = self
        addGestureRecognizer(rotation)

        let doubleTap = UITapGestureRecognizer(target: self, action: #selector(handleDoubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        addGestureRecognizer(doubleTap)
    }

    nonisolated func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        let isTwoFingerTransform: (UIGestureRecognizer) -> Bool = { g in
            g is UIPinchGestureRecognizer
                || g is UIPanGestureRecognizer
                || g is UIRotationGestureRecognizer
        }
        return isTwoFingerTransform(gestureRecognizer) && isTwoFingerTransform(otherGestureRecognizer)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        notifyCurrentSize()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            notifyCurrentSize()
            startLiveRefreshTimerIfNeeded()
        } else {
            if isPointerCaptured {
                _ = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
            }
            isDragging = false
            stopLiveRefreshTimer()
        }
    }

    func notifyCurrentSize() {
        guard let win = window else { return }
        let sz = bounds.size
        guard sz.width >= 2.0, sz.height >= 2.0 else { return }
        let scale = win.screen.scale > 0 ? win.screen.scale : traitCollection.displayScale
        let res = renderer.notifyResize(viewSize: sz, backingScale: scale > 0 ? scale : 1.0)
        if res.frameChanged {
            setNeedsDisplay()
        }
    }

    func startLiveRefreshTimerIfNeeded() {
        guard liveRefreshTimer == nil else { return }
        let timer = Timer(timeInterval: 1.0 / 60.0, repeats: true) { [weak self] _ in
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

    @objc private func handlePinch(_ g: UIPinchGestureRecognizer) {
        if g.state == .began {
            lastPinchScale = 1.0
            if isPointerCaptured {
                let res = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
                if res.frameChanged {
                    setNeedsDisplay()
                }
            }
            isDragging = false
        } else if g.state == .changed {
            let factor = Double(g.scale / max(0.01, lastPinchScale))
            lastPinchScale = g.scale
            if renderer.zoom(factor: factor) {
                setNeedsDisplay()
            }
        }
    }

    @objc private func handleTwoFingerPan(_ g: UIPanGestureRecognizer) {
        let trans = g.translation(in: self)
        if g.state == .began {
            lastTwoFingerPan = trans
            if isPointerCaptured {
                let res = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
                if res.frameChanged {
                    setNeedsDisplay()
                }
            }
            isDragging = false
        } else if g.state == .changed {
            let dx = Double(trans.x - lastTwoFingerPan.x)
            let dy = Double(trans.y - lastTwoFingerPan.y)
            lastTwoFingerPan = trans
            if renderer.pan(dx: dx, dy: dy, viewSize: bounds.size) {
                setNeedsDisplay()
            }
        }
    }

    @objc private func handleRotation(_ g: UIRotationGestureRecognizer) {
        if g.state == .began {
            lastRotationRad = g.rotation
            if isPointerCaptured {
                let res = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
                if res.frameChanged {
                    setNeedsDisplay()
                }
            }
            isDragging = false
        } else if g.state == .changed {
            let dDeg = Double(g.rotation - lastRotationRad) * 180.0 / .pi
            lastRotationRad = g.rotation
            if renderer.roll(drollDeg: dDeg) {
                setNeedsDisplay()
            }
        }
    }

    @objc private func handleDoubleTap(_ g: UITapGestureRecognizer) {
        guard g.state == .ended else { return }
        if isPointerCaptured {
            let res = renderer.pointer(
                phase: 3,
                u: lastPointerUV.0,
                v: lastPointerUV.1,
                button: 0,
                modifiers: 0
            )
            isPointerCaptured = false
            if res.frameChanged {
                setNeedsDisplay()
            }
            return
        }
        isDragging = false
        _ = renderer.reset()
        onResetCamera?()
        setNeedsDisplay()
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        renderer.draw(in: ctx, viewSize: bounds.size)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard (event?.allTouches?.count ?? 1) == 1, let t = touches.first else {
            if isPointerCaptured {
                let res = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
                if res.frameChanged {
                    setNeedsDisplay()
                }
            }
            isDragging = false
            return
        }
        let pt = t.location(in: self)
        if !renderer.sixView {
            let uv = renderer.normalizedUV(point: pt, viewSize: bounds.size)
            let res = renderer.pointer(phase: 0, u: uv.0, v: uv.1, button: 0, modifiers: 0)
            if res.consumed {
                isPointerCaptured = true
                isDragging = false
                lastPointerUV = uv
                if res.frameChanged {
                    setNeedsDisplay()
                }
                return
            }
        }
        isPointerCaptured = false
        lastTouchPoint = pt
        isDragging = true
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if isPointerCaptured {
            guard (event?.allTouches?.count ?? 1) == 1, let t = touches.first else {
                let res = renderer.pointer(
                    phase: 3,
                    u: lastPointerUV.0,
                    v: lastPointerUV.1,
                    button: 0,
                    modifiers: 0
                )
                isPointerCaptured = false
                if res.frameChanged {
                    setNeedsDisplay()
                }
                return
            }
            let pt = t.location(in: self)
            let uv = renderer.normalizedUV(point: pt, viewSize: bounds.size)
            lastPointerUV = uv
            let res = renderer.pointer(phase: 1, u: uv.0, v: uv.1, button: 0, modifiers: 0)
            if res.frameChanged {
                setNeedsDisplay()
            }
            return
        }
        guard isDragging, (event?.allTouches?.count ?? 1) == 1, let t = touches.first else {
            isDragging = false
            return
        }
        let pt = t.location(in: self)
        let dx = Double(pt.x - lastTouchPoint.x)
        let dy = Double(pt.y - lastTouchPoint.y)
        lastTouchPoint = pt
        if renderer.orbit(dx: dx, dy: dy) {
            setNeedsDisplay()
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if isPointerCaptured {
            let uv: (Double, Double)
            if let t = touches.first {
                uv = renderer.normalizedUV(point: t.location(in: self), viewSize: bounds.size)
            } else {
                uv = lastPointerUV
            }
            lastPointerUV = uv
            let res = renderer.pointer(phase: 2, u: uv.0, v: uv.1, button: 0, modifiers: 0)
            isPointerCaptured = false
            if res.frameChanged {
                setNeedsDisplay()
            }
        }
        isDragging = false
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if isPointerCaptured {
            let res = renderer.pointer(
                phase: 3,
                u: lastPointerUV.0,
                v: lastPointerUV.1,
                button: 0,
                modifiers: 0
            )
            isPointerCaptured = false
            if res.frameChanged {
                setNeedsDisplay()
            }
        }
        isDragging = false
    }
}

private struct IOSViewport3dRepresentable: UIViewRepresentable {
    let props: Viewport3dNativeProps
    let actions: Viewport3dNativeActions
    let dark: Bool

    func makeUIView(context: Context) -> IOSViewport3dUIView {
        let view = IOSViewport3dUIView(frame: .zero)
        view.onResetCamera = actions.resetCamera
        _ = view.renderer.applyProps(props, dark: dark)
        return view
    }

    func updateUIView(_ view: IOSViewport3dUIView, context: Context) {
        view.onResetCamera = actions.resetCamera
        let changed = view.renderer.applyProps(props, dark: dark)
        view.notifyCurrentSize()
        if changed {
            view.setNeedsDisplay()
        }
    }

    static func dismantleUIView(_ uiView: IOSViewport3dUIView, coordinator: ()) {
        uiView.stopLiveRefreshTimer()
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: viewport_3d`)

struct Viewport3dNativeView: View {
    let props: Viewport3dNativeProps
    let actions: Viewport3dNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacViewport3dRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #elseif os(iOS)
        IOSViewport3dRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #else
        Color.clear
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #endif
    }
}
