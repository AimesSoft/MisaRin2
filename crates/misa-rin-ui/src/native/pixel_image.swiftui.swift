import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core`)

@_silgen_name("misarin_pixel_image_meta")
private func misarin_pixel_image_meta(
    _ urlPtr: UnsafePointer<UInt8>?,
    _ urlLen: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?
) -> UInt8

@_silgen_name("misarin_pixel_image_copy_rgba")
private func misarin_pixel_image_copy_rgba(
    _ urlPtr: UnsafePointer<UInt8>?,
    _ urlLen: Int,
    _ dstPtr: UnsafeMutablePointer<UInt8>?,
    _ dstCap: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?
) -> UInt8

// MARK: - Shared Exact Physical-Pixel Renderer (Box/Area Downscale + Nearest Upscale)

private struct BoxSpan {
    let start: Int
    let end: Int
    let wFirst: UInt64
    let wLast: UInt64
}

private func buildBoxSpans(srcLen: Int, dstLen: Int) -> [BoxSpan] {
    let sw = UInt64(srcLen)
    let dw = UInt64(dstLen)
    var spans: [BoxSpan] = []
    spans.reserveCapacity(dstLen)
    for d in 0..<dstLen {
        let p0 = UInt64(d) * sw
        let p1 = UInt64(d + 1) * sw
        let start = Int(p0 / dw)
        let end = Int((p1 - 1) / dw)
        if start == end {
            spans.append(BoxSpan(start: start, end: end, wFirst: p1 - p0, wLast: 0))
        } else {
            let wFirst = (UInt64(start) + 1) * dw - p0
            let wLast = p1 - UInt64(end) * dw
            spans.append(BoxSpan(start: start, end: end, wFirst: wFirst, wLast: wLast))
        }
    }
    return spans
}

@MainActor
private final class PixelImageRenderer {
    private static let maxPhysicalDim: Int = 1024
    private static let maxSourceDim: UInt32 = 16384

    private let colorSpace = CGColorSpaceCreateDeviceRGB()

    private var lastSrc: String = ""
    private var srcW: Int = 0
    private var srcH: Int = 0
    private var srcRgba: [UInt8] = []
    private var srcGeneration: UInt64 = 0

    private var checker: Bool = true
    private var checkerCell: Int64 = 4

    private var renderedW: Int = 0
    private var renderedH: Int = 0
    private var renderedScale: Double = 0.0
    private var renderedChecker: Bool = false
    private var renderedCheckerCell: Int64 = -1
    private var renderedGeneration: UInt64 = 0
    private var cachedImage: CGImage?

    @discardableResult
    func applyProps(_ props: PixelImageNativeProps) -> Bool {
        var changed = false
        if props.src != lastSrc {
            loadSource(props.src)
            changed = true
        }
        if props.checker != checker {
            checker = props.checker
            changed = true
        }
        if props.checkerCell != checkerCell {
            checkerCell = props.checkerCell
            changed = true
        }
        if changed {
            cachedImage = nil
        }
        return changed
    }

    private func loadSource(_ nextSrc: String) {
        lastSrc = nextSrc
        srcW = 0
        srcH = 0
        srcRgba.removeAll(keepingCapacity: false)
        cachedImage = nil
        srcGeneration &+= 1

        guard !nextSrc.isEmpty else { return }

        let urlBytes = Array(nextSrc.utf8)
        var w: UInt32 = 0
        var h: UInt32 = 0
        let metaOk = urlBytes.withUnsafeBufferPointer { buf -> UInt8 in
            misarin_pixel_image_meta(buf.baseAddress, buf.count, &w, &h)
        }
        guard metaOk != 0, w > 0, h > 0, w <= Self.maxSourceDim, h <= Self.maxSourceDim else {
            return
        }

        let need = Int(w) * Int(h) * 4
        var rgba = [UInt8](repeating: 0, count: need)
        var outW: UInt32 = 0
        var outH: UInt32 = 0
        let copyOk = urlBytes.withUnsafeBufferPointer { urlBuf -> UInt8 in
            rgba.withUnsafeMutableBufferPointer { dstBuf -> UInt8 in
                misarin_pixel_image_copy_rgba(
                    urlBuf.baseAddress,
                    urlBuf.count,
                    dstBuf.baseAddress,
                    dstBuf.count,
                    &outW,
                    &outH
                )
            }
        }
        if copyOk != 0, outW > 0, outH > 0 {
            let actualBytes = Int(outW) * Int(outH) * 4
            if rgba.count >= actualBytes {
                srcW = Int(outW)
                srcH = Int(outH)
                srcRgba = rgba
            }
        }
    }

    private func ensureImage(physW: Int, physH: Int, scale: Double) -> CGImage? {
        guard srcW > 0, srcH > 0, srcRgba.count >= srcW * srcH * 4 else {
            cachedImage = nil
            return nil
        }

        if let img = cachedImage,
           renderedW == physW,
           renderedH == physH,
           renderedGeneration == srcGeneration,
           abs(renderedScale - scale) <= 1e-4,
           renderedChecker == checker,
           renderedCheckerCell == checkerCell {
            return img
        }

        let fitScale = min(Double(physW) / Double(srcW), Double(physH) / Double(srcH))
        let dstW = min(physW, max(1, Int((Double(srcW) * fitScale).rounded())))
        let dstH = min(physH, max(1, Int((Double(srcH) * fitScale).rounded())))
        let dstX = (physW - dstW) / 2
        let dstY = (physH - dstH) / 2

        let baseCell = max(Int64(2), checkerCell)
        let cell = max(2, Int((Double(baseCell) * scale).rounded()))
        let drawBorder = checker && dstW >= 4 && dstH >= 4

        var outBuf = [UInt8](repeating: 0, count: physW * physH * 4)
        let useBoxDownscale = srcW > dstW || srcH > dstH

        srcRgba.withUnsafeBufferPointer { srcPtr in
            outBuf.withUnsafeMutableBufferPointer { dstPtr in
                guard let sBase = srcPtr.baseAddress, let dBase = dstPtr.baseAddress else { return }

                if useBoxDownscale {
                    let xSpans = buildBoxSpans(srcLen: srcW, dstLen: dstW)
                    let ySpans = buildBoxSpans(srcLen: srcH, dstLen: dstH)
                    let dw64 = UInt64(dstW)
                    let dh64 = UInt64(dstH)
                    let totalW = UInt64(srcW) * UInt64(srcH)
                    let halfTotalW = totalW / 2

                    var accR = [UInt64](repeating: 0, count: dstW)
                    var accG = [UInt64](repeating: 0, count: dstW)
                    var accB = [UInt64](repeating: 0, count: dstW)
                    var accA = [UInt64](repeating: 0, count: dstW)

                    for ly in 0..<dstH {
                        let dstRowOffset = (dstY + ly) * physW * 4 + dstX * 4
                        let rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1)
                        if rowIsBorder {
                            for lx in 0..<dstW {
                                let dOff = dstRowOffset + lx * 4
                                dBase[dOff] = 62
                                dBase[dOff + 1] = 62
                                dBase[dOff + 2] = 72
                                dBase[dOff + 3] = 255
                            }
                            continue
                        }

                        for lx in 0..<dstW {
                            accR[lx] = 0
                            accG[lx] = 0
                            accB[lx] = 0
                            accA[lx] = 0
                        }

                        let ys = ySpans[ly]
                        for sy in ys.start...ys.end {
                            let wy: UInt64
                            if sy == ys.start {
                                wy = ys.wFirst
                            } else if sy == ys.end {
                                wy = ys.wLast
                            } else {
                                wy = dh64
                            }
                            let srcRowOffset = sy * srcW * 4
                            for lx in 0..<dstW {
                                let xs = xSpans[lx]
                                var hr: UInt64 = 0
                                var hg: UInt64 = 0
                                var hb: UInt64 = 0
                                var ha: UInt64 = 0

                                let o0 = srcRowOffset + xs.start * 4
                                let a0 = UInt64(sBase[o0 + 3])
                                if a0 != 0 {
                                    let wa = a0 * xs.wFirst
                                    hr &+= UInt64(sBase[o0]) * wa
                                    hg &+= UInt64(sBase[o0 + 1]) * wa
                                    hb &+= UInt64(sBase[o0 + 2]) * wa
                                    ha &+= wa
                                }

                                if xs.end > xs.start {
                                    if xs.end > xs.start + 1 {
                                        var mr: UInt64 = 0
                                        var mg: UInt64 = 0
                                        var mb: UInt64 = 0
                                        var ma: UInt64 = 0
                                        for sx in (xs.start + 1)..<xs.end {
                                            let om = srcRowOffset + sx * 4
                                            let am = UInt64(sBase[om + 3])
                                            if am != 0 {
                                                mr &+= UInt64(sBase[om]) * am
                                                mg &+= UInt64(sBase[om + 1]) * am
                                                mb &+= UInt64(sBase[om + 2]) * am
                                                ma &+= am
                                            }
                                        }
                                        hr &+= mr * dw64
                                        hg &+= mg * dw64
                                        hb &+= mb * dw64
                                        ha &+= ma * dw64
                                    }
                                    let o1 = srcRowOffset + xs.end * 4
                                    let a1 = UInt64(sBase[o1 + 3])
                                    if a1 != 0 {
                                        let wa = a1 * xs.wLast
                                        hr &+= UInt64(sBase[o1]) * wa
                                        hg &+= UInt64(sBase[o1 + 1]) * wa
                                        hb &+= UInt64(sBase[o1 + 2]) * wa
                                        ha &+= wa
                                    }
                                }

                                accR[lx] &+= hr * wy
                                accG[lx] &+= hg * wy
                                accB[lx] &+= hb * wy
                                accA[lx] &+= ha * wy
                            }
                        }

                        let cy = ly / cell
                        for lx in 0..<dstW {
                            let dOff = dstRowOffset + lx * 4
                            if drawBorder && (lx == 0 || lx == dstW - 1) {
                                dBase[dOff] = 62
                                dBase[dOff + 1] = 62
                                dBase[dOff + 2] = 72
                                dBase[dOff + 3] = 255
                                continue
                            }

                            let sumA = accA[lx]
                            let outA = Int(min(UInt64(255), (sumA + halfTotalW) / totalW))
                            if outA == 0 || sumA == 0 {
                                if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0
                                    if even {
                                        dBase[dOff] = 252
                                        dBase[dOff + 1] = 252
                                        dBase[dOff + 2] = 252
                                        dBase[dOff + 3] = 255
                                    } else {
                                        dBase[dOff] = 200
                                        dBase[dOff + 1] = 200
                                        dBase[dOff + 2] = 206
                                        dBase[dOff + 3] = 255
                                    }
                                }
                            } else {
                                let halfA = sumA / 2
                                let r = Int(min(UInt64(255), (accR[lx] + halfA) / sumA))
                                let g = Int(min(UInt64(255), (accG[lx] + halfA) / sumA))
                                let b = Int(min(UInt64(255), (accB[lx] + halfA) / sumA))
                                if outA == 255 {
                                    dBase[dOff] = UInt8(r)
                                    dBase[dOff + 1] = UInt8(g)
                                    dBase[dOff + 2] = UInt8(b)
                                    dBase[dOff + 3] = 255
                                } else if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0
                                    let bgR = even ? 252 : 200
                                    let bgG = even ? 252 : 200
                                    let bgB = even ? 252 : 206
                                    let invA = 255 - outA
                                    dBase[dOff] = UInt8((r * outA + bgR * invA + 127) / 255)
                                    dBase[dOff + 1] = UInt8((g * outA + bgG * invA + 127) / 255)
                                    dBase[dOff + 2] = UInt8((b * outA + bgB * invA + 127) / 255)
                                    dBase[dOff + 3] = 255
                                } else {
                                    dBase[dOff] = UInt8((r * outA + 127) / 255)
                                    dBase[dOff + 1] = UInt8((g * outA + 127) / 255)
                                    dBase[dOff + 2] = UInt8((b * outA + 127) / 255)
                                    dBase[dOff + 3] = UInt8(outA)
                                }
                            }
                        }
                    }
                } else {
                    var sxTable = [Int](repeating: 0, count: dstW)
                    let denomW = UInt64(dstW) * 2
                    let uSrcW = UInt64(srcW)
                    for lx in 0..<dstW {
                        let sx = min(uSrcW - 1, ((UInt64(lx) * 2 + 1) * uSrcW) / denomW)
                        sxTable[lx] = Int(sx)
                    }

                    let denomH = UInt64(dstH) * 2
                    let uSrcH = UInt64(srcH)

                    for ly in 0..<dstH {
                        let sy = Int(min(uSrcH - 1, ((UInt64(ly) * 2 + 1) * uSrcH) / denomH))
                        let srcRowOffset = sy * srcW * 4
                        let dstRowOffset = (dstY + ly) * physW * 4 + dstX * 4
                        let rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1)
                        let cy = ly / cell

                        for lx in 0..<dstW {
                            let dOff = dstRowOffset + lx * 4
                            if rowIsBorder || (drawBorder && (lx == 0 || lx == dstW - 1)) {
                                dBase[dOff] = 62
                                dBase[dOff + 1] = 62
                                dBase[dOff + 2] = 72
                                dBase[dOff + 3] = 255
                                continue
                            }

                            let sOff = srcRowOffset + sxTable[lx] * 4
                            let r = Int(sBase[sOff])
                            let g = Int(sBase[sOff + 1])
                            let b = Int(sBase[sOff + 2])
                            let a = Int(sBase[sOff + 3])

                            if a == 255 {
                                dBase[dOff] = UInt8(r)
                                dBase[dOff + 1] = UInt8(g)
                                dBase[dOff + 2] = UInt8(b)
                                dBase[dOff + 3] = 255
                            } else if a == 0 {
                                if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0
                                    if even {
                                        dBase[dOff] = 252
                                        dBase[dOff + 1] = 252
                                        dBase[dOff + 2] = 252
                                        dBase[dOff + 3] = 255
                                    } else {
                                        dBase[dOff] = 200
                                        dBase[dOff + 1] = 200
                                        dBase[dOff + 2] = 206
                                        dBase[dOff + 3] = 255
                                    }
                                }
                            } else {
                                if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0
                                    let bgR = even ? 252 : 200
                                    let bgG = even ? 252 : 200
                                    let bgB = even ? 252 : 206
                                    let invA = 255 - a
                                    dBase[dOff] = UInt8((r * a + bgR * invA + 127) / 255)
                                    dBase[dOff + 1] = UInt8((g * a + bgG * invA + 127) / 255)
                                    dBase[dOff + 2] = UInt8((b * a + bgB * invA + 127) / 255)
                                    dBase[dOff + 3] = 255
                                } else {
                                    dBase[dOff] = UInt8((r * a + 127) / 255)
                                    dBase[dOff + 1] = UInt8((g * a + 127) / 255)
                                    dBase[dOff + 2] = UInt8((b * a + 127) / 255)
                                    dBase[dOff + 3] = UInt8(a)
                                }
                            }
                        }
                    }
                }
            }
        }

        let data = Data(outBuf)
        guard let provider = CGDataProvider(data: data as CFData) else {
            cachedImage = nil
            return nil
        }
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedLast.rawValue
                | CGBitmapInfo.byteOrder32Big.rawValue
        )
        let img = CGImage(
            width: physW,
            height: physH,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: physW * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: false,
            intent: .defaultIntent
        )

        cachedImage = img
        renderedW = physW
        renderedH = physH
        renderedScale = scale
        renderedChecker = checker
        renderedCheckerCell = checkerCell
        renderedGeneration = srcGeneration
        return img
    }

    func draw(in ctx: CGContext, viewSize: CGSize, scale: CGFloat) {
        guard viewSize.width > 0.0, viewSize.height > 0.0 else { return }
        let safeScale = (scale.isFinite && scale > 0.0) ? Double(scale) : 1.0
        let physW = min(Self.maxPhysicalDim, max(1, Int((Double(viewSize.width) * safeScale).rounded())))
        let physH = min(Self.maxPhysicalDim, max(1, Int((Double(viewSize.height) * safeScale).rounded())))

        guard let img = ensureImage(physW: physW, physH: physH, scale: safeScale) else {
            return
        }

        let bounds = CGRect(origin: .zero, size: viewSize)
        ctx.saveGState()
        ctx.interpolationQuality = .none
        ctx.setShouldAntialias(false)
        ctx.translateBy(x: 0.0, y: bounds.height)
        ctx.scaleBy(x: 1.0, y: -1.0)
        ctx.draw(img, in: bounds)
        ctx.restoreGState()
    }
}

// MARK: - macOS AppKit View

#if os(macOS)
@MainActor
private final class MacPixelImageNSView: NSView {
    let renderer = PixelImageRenderer()

    override var isFlipped: Bool { true }
    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        nil
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.backgroundColor = NSColor.clear.cgColor
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        needsDisplay = true
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil {
            needsDisplay = true
        }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 1.0
        renderer.draw(in: ctx, viewSize: bounds.size, scale: scale)
    }
}

private struct MacPixelImageRepresentable: NSViewRepresentable {
    let props: PixelImageNativeProps

    func makeNSView(context: Context) -> MacPixelImageNSView {
        let view = MacPixelImageNSView(frame: .zero)
        _ = view.renderer.applyProps(props)
        return view
    }

    func updateNSView(_ view: MacPixelImageNSView, context: Context) {
        if view.renderer.applyProps(props) {
            view.needsDisplay = true
        }
    }
}
#else
// MARK: - iOS / iPadOS UIKit View

@MainActor
private final class IOSPixelImageUIView: UIView {
    let renderer = PixelImageRenderer()

    override init(frame: CGRect) {
        super.init(frame: frame)
        isOpaque = false
        backgroundColor = .clear
        contentMode = .redraw
        clipsToBounds = true
        isUserInteractionEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        setNeedsDisplay()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            setNeedsDisplay()
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        let scale = contentScaleFactor > 0.0
            ? contentScaleFactor
            : (window?.screen.scale ?? traitCollection.displayScale)
        renderer.draw(in: ctx, viewSize: bounds.size, scale: scale > 0.0 ? scale : 1.0)
    }
}

private struct IOSPixelImageRepresentable: UIViewRepresentable {
    let props: PixelImageNativeProps

    func makeUIView(context: Context) -> IOSPixelImageUIView {
        let view = IOSPixelImageUIView(frame: .zero)
        _ = view.renderer.applyProps(props)
        return view
    }

    func updateUIView(_ view: IOSPixelImageUIView, context: Context) {
        if view.renderer.applyProps(props) {
            view.setNeedsDisplay()
        }
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: pixel_image`)

struct PixelImageNativeView: View {
    let props: PixelImageNativeProps
    let actions: PixelImageNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacPixelImageRepresentable(props: props)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
            .allowsHitTesting(false)
        #else
        IOSPixelImageRepresentable(props: props)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
            .allowsHitTesting(false)
        #endif
    }
}
