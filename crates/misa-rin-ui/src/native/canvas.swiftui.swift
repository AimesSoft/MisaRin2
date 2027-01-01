import SwiftUI
import CoreGraphics
import CoreText
import Foundation
import Metal
import QuartzCore
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
import UIKit.UIGestureRecognizerSubclass
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_canvas_dimensions")
private func misarin_bridge_canvas_dimensions(
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?
) -> Int32

@_silgen_name("misarin_bridge_pull_dirty_bgra_regions")
private func misarin_bridge_pull_dirty_bgra_regions(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?,
    _ regions: UnsafeMutablePointer<UInt32>?,
    _ regionCapacity: Int,
    _ regionCount: UnsafeMutablePointer<UInt32>?,
    _ outPixelRev: UnsafeMutablePointer<UInt64>?
) -> Int32

@_silgen_name("misarin_bridge_invalidate_present")
private func misarin_bridge_invalidate_present() -> Int32

@_silgen_name("misarin_bridge_render_composite_rgba")
private func misarin_bridge_render_composite_rgba(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int,
    _ outW: UnsafeMutablePointer<UInt32>?,
    _ outH: UnsafeMutablePointer<UInt32>?,
    _ outRev: UnsafeMutablePointer<UInt64>?
) -> Int32

@_silgen_name("misarin_bridge_pointer_event")
private func misarin_bridge_pointer_event(
    _ kind: UInt32,
    _ x: Double,
    _ y: Double,
    _ pressure: Double,
    _ tiltX: Double,
    _ tiltY: Double,
    _ deviceType: UInt32,
    _ modifiers: UInt32,
    _ timestampMs: Double
) -> Int32

@_silgen_name("misarin_bridge_pointer_event_ext")
private func misarin_bridge_pointer_event_ext(
    _ kind: UInt32,
    _ x: Double,
    _ y: Double,
    _ pressure: Double,
    _ tiltX: Double,
    _ tiltY: Double,
    _ barrelRotationDeg: Double,
    _ deviceType: UInt32,
    _ modifiers: UInt32,
    _ timestampMs: Double
) -> Int32

@_silgen_name("misarin_bridge_pointer_event_pencil")
private func misarin_bridge_pointer_event_pencil(
    _ kind: UInt32,
    _ x: Double,
    _ y: Double,
    _ pressure: Double,
    _ tiltX: Double,
    _ tiltY: Double,
    _ barrelRotationDeg: Double,
    _ hoverZ: Double,
    _ altitudeDeg: Double,
    _ azimuthDeg: Double,
    _ deviceType: UInt32,
    _ modifiers: UInt32,
    _ timestampMs: Double
) -> Int32

@_silgen_name("misarin_bridge_pencil_interaction")
private func misarin_bridge_pencil_interaction(
    _ interactionKind: UInt32,
    _ phase: UInt32,
    _ preferredAction: UInt32,
    _ hasHoverPose: UInt32,
    _ x: Double,
    _ y: Double,
    _ hoverZ: Double,
    _ altitudeDeg: Double,
    _ azimuthDeg: Double,
    _ barrelRotationDeg: Double
) -> Int32

@_silgen_name("misarin_bridge_gesture")
private func misarin_bridge_gesture(
    _ kind: UInt32,
    _ scale: Double,
    _ rotationRad: Double,
    _ dx: Double,
    _ dy: Double
) -> Int32

@_silgen_name("misarin_bridge_gesture_at")
private func misarin_bridge_gesture_at(
    _ kind: UInt32,
    _ scale: Double,
    _ rotationRad: Double,
    _ dx: Double,
    _ dy: Double,
    _ focalDx: Double,
    _ focalDy: Double
) -> Int32

@_silgen_name("misarin_bridge_spray_tick")
private func misarin_bridge_spray_tick(
    _ timestampMs: Double
) -> Int32

@_silgen_name("misarin_bridge_crop_reveal_rgba")
private func misarin_bridge_crop_reveal_rgba(
    _ dst: UnsafeMutablePointer<UInt8>?, _ len: Int, _ width: UInt32, _ height: UInt32
) -> Int32

@_silgen_name("misarin_bridge_fit_view")
private func misarin_bridge_fit_view(
    _ viewW: Double,
    _ viewH: Double
) -> Int32

@_silgen_name("misarin_bridge_set_canvas_viewport")
private func misarin_bridge_set_canvas_viewport(
    _ viewW: Double,
    _ viewH: Double,
    _ rulerPx: Double
)

@_silgen_name("misarin_bridge_overlay_json")
private func misarin_bridge_overlay_json(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int
) -> Int32

@_silgen_name("misarin_bridge_overlay_metadata_json")
private func misarin_bridge_overlay_metadata_json(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int
) -> Int32

@_silgen_name("misarin_bridge_selection_geometry")
private func misarin_bridge_selection_geometry(
    _ knownGeneration: UInt64,
    _ outGeneration: UnsafeMutablePointer<UInt64>,
    _ outQuads: UnsafeMutablePointer<Float>?,
    _ capacity: Int,
    _ outFillCount: UnsafeMutablePointer<Int>
) -> Int32

@_silgen_name("misarin_bridge_revision")
private func misarin_bridge_revision() -> UInt64

@_silgen_name("misarin_bridge_pixel_revision")
private func misarin_bridge_pixel_revision() -> UInt64

@_silgen_name("misarin_bridge_overlay_revision")
private func misarin_bridge_overlay_revision() -> UInt64

@_silgen_name("misarin_bridge_dark_canvas_bg_rgb")
private func misarin_bridge_dark_canvas_bg_rgb() -> UInt32

@_silgen_name("misarin_bridge_dark_ruler_bg_rgb")
private func misarin_bridge_dark_ruler_bg_rgb() -> UInt32

@_silgen_name("misarin_bridge_live_brush_cursor_diameter")
private func misarin_bridge_live_brush_cursor_diameter() -> Float

private func effectiveBrushCursorDiameter(base: Double) -> Double {
    let live = Double(misarin_bridge_live_brush_cursor_diameter())
    if live.isFinite && live > 0.0 {
        return live
    }
    return base
}

private func misarinResolveColorRGBA(_ color: Color, dark: Bool) -> (rgb: UInt32, alpha: Double) {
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

private struct CanvasChrome: Hashable {
    let backdrop: UInt32
    let paperBorder: UInt32
    let rulerBg: UInt32
    let rulerBorder: UInt32
    let rulerMajor: UInt32
    let rulerMinor: UInt32
    let rulerText: UInt32

    private static func gray(_ value: Int) -> UInt32 {
        let v = UInt32(min(max(value, 0), 255))
        return (v << 16) | (v << 8) | v
    }

    private static func mix(_ a: UInt32, _ b: UInt32, _ t: Double) -> UInt32 {
        let clampedT = min(max(t, 0.0), 1.0)
        func channel(_ x: UInt32, _ y: UInt32) -> UInt32 {
            let value = (Double(x) + (Double(y) - Double(x)) * clampedT).rounded()
            return min(max(UInt32(max(0.0, value)), 0), 255)
        }
        return (channel((a >> 16) & 0xFF, (b >> 16) & 0xFF) << 16)
            | (channel((a >> 8) & 0xFF, (b >> 8) & 0xFF) << 8)
            | channel(a & 0xFF, b & 0xFF)
    }

    private static func over(_ fg: (rgb: UInt32, alpha: Double), over bg: UInt32) -> UInt32 {
        mix(bg, fg.rgb, fg.alpha)
    }

    static func neutral(dark: Bool) -> CanvasChrome {
        if dark {
            let canvas = Int(misarin_bridge_dark_canvas_bg_rgb() & 0xFF)
            let ruler = Int(misarin_bridge_dark_ruler_bg_rgb() & 0xFF)
            return CanvasChrome(
                backdrop: gray(canvas),
                paperBorder: gray(canvas + 46),
                rulerBg: gray(ruler),
                rulerBorder: gray(ruler + 36),
                rulerMajor: gray(ruler + 64),
                rulerMinor: gray(ruler + 30),
                rulerText: gray(ruler + 128)
            )
        }
        return CanvasChrome(
            backdrop: 0xECECEF,
            paperBorder: 0xBCBCC6,
            rulerBg: 0xE5E5E9,
            rulerBorder: 0xBCBCC6,
            rulerMajor: 0x8E8E98,
            rulerMinor: 0xB8B8C2,
            rulerText: 0x52525C
        )
    }

    static func fromTheme(_ theme: BernNativeTheme, dark: Bool) -> CanvasChrome {
        let baseBg: UInt32 = dark ? 0x1E1F25 : 0xF7F7FA
        let canvasSurface = over(misarinResolveColorRGBA(theme.role("surface.canvas"), dark: dark), over: baseBg)
        let panel = over(misarinResolveColorRGBA(theme.role("surface.panel"), dark: dark), over: canvasSurface)
        let accent = over(misarinResolveColorRGBA(theme.role("accent"), dark: dark), over: panel)
        let border = over(misarinResolveColorRGBA(theme.role("control.border"), dark: dark), over: panel)
        let textPrimary = over(misarinResolveColorRGBA(theme.role("text.primary"), dark: dark), over: panel)
        let backdrop = mix(panel, accent, dark ? 0.06 : 0.05)
        let rulerBg = mix(panel, textPrimary, dark ? 0.12 : 0.07)
        let text = over(misarinResolveColorRGBA(theme.role("text.secondary"), dark: dark), over: rulerBg)
        let paperBorder = mix(border, text, 0.15)
        return CanvasChrome(
            backdrop: backdrop,
            paperBorder: paperBorder,
            rulerBg: rulerBg,
            rulerBorder: paperBorder,
            rulerMajor: mix(rulerBg, text, 0.55),
            rulerMinor: mix(rulerBg, paperBorder, 0.82),
            rulerText: text
        )
    }
}

private struct MisarinBridgeViewport {
    var zoom: Double = 1.0
    var pan_x: Double = 0.0
    var pan_y: Double = 0.0
    var rotation_deg: Double = 0.0
    var canvas_w: UInt32 = 0
    var canvas_h: UInt32 = 0
    var flags: UInt32 = 0 // bit 0: show_rulers, bit 1: show_pixel_grid, bit 2: mirror_preview, bit 3: black_white_preview, bit 4: has_active_overlay, bit 5: is_spraying, bit 6: perf_overlay_enabled
    var _pad: UInt32 = 0
    var viewport_rev: UInt64 = 0
    var overlay_rev: UInt64 = 0
    var pixel_rev: UInt64 = 0
}

@_silgen_name("misarin_bridge_viewport_revision")
private func misarin_bridge_viewport_revision() -> UInt64

@_silgen_name("misarin_bridge_read_viewport")
private func misarin_bridge_read_viewport(
    _ outVp: UnsafeMutablePointer<MisarinBridgeViewport>
) -> Int32

@_silgen_name("misarin_bridge_frame_tick")
@discardableResult
private func misarin_bridge_frame_tick(_ timestampMs: Double) -> UInt32

@_silgen_name("misarin_bridge_reset_frame_clock")
private func misarin_bridge_reset_frame_clock()

@_silgen_name("misarin_bridge_set_render_backend")
private func misarin_bridge_set_render_backend(
    _ platformPtr: UnsafePointer<UInt8>?,
    _ platformLen: Int,
    _ backendPtr: UnsafePointer<UInt8>?,
    _ backendLen: Int
)

private func reportRenderBackendToBridge(platform: String, backend: String) {
    let pBytes = Array(platform.utf8)
    let bBytes = Array(backend.utf8)
    pBytes.withUnsafeBufferPointer { pBuf in
        bBytes.withUnsafeBufferPointer { bBuf in
            misarin_bridge_set_render_backend(
                pBuf.baseAddress,
                pBuf.count,
                bBuf.baseAddress,
                bBuf.count
            )
        }
    }
}

// MARK: - Direct Canvas Text Editing C ABI (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_text_is_editing")
private func misarin_bridge_text_is_editing() -> Int32

@_silgen_name("misarin_bridge_is_scene3d_camera_dragging")
private func misarin_bridge_is_scene3d_camera_dragging() -> Int32

@_silgen_name("misarin_bridge_is_freehand_stroke_active")
private func misarin_bridge_is_freehand_stroke_active() -> Int32

@_silgen_name("misarin_bridge_text_insert")
private func misarin_bridge_text_insert(
    _ utf8Ptr: UnsafePointer<UInt8>?,
    _ utf8Len: Int
) -> Int32

@_silgen_name("misarin_bridge_text_set_preedit")
private func misarin_bridge_text_set_preedit(
    _ utf8Ptr: UnsafePointer<UInt8>?,
    _ utf8Len: Int,
    _ selStartUtf16: UInt32,
    _ selLenUtf16: UInt32
) -> Int32

@_silgen_name("misarin_bridge_text_clear_preedit")
private func misarin_bridge_text_clear_preedit() -> Int32

@_silgen_name("misarin_bridge_text_key_action")
private func misarin_bridge_text_key_action(
    _ actionCode: UInt32,
    _ modifiers: UInt32
) -> Int32

@_silgen_name("misarin_bridge_text_pointer_click")
private func misarin_bridge_text_pointer_click(
    _ canvasX: Double,
    _ canvasY: Double,
    _ clickCount: UInt32,
    _ modifiers: UInt32
) -> Int32

@_silgen_name("misarin_bridge_text_copy_selection")
private func misarin_bridge_text_copy_selection(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int,
    _ cut: Int32
) -> Int32

@_silgen_name("misarin_bridge_text_get_content_utf8")
private func misarin_bridge_text_get_content_utf8(
    _ outBuf: UnsafeMutablePointer<UInt8>?,
    _ bufLen: Int
) -> Int32

@_silgen_name("misarin_bridge_text_set_selection_utf16")
private func misarin_bridge_text_set_selection_utf16(
    _ loc: UInt32,
    _ len: UInt32
) -> Int32

@_silgen_name("misarin_bridge_text_get_ime_state")
private func misarin_bridge_text_get_ime_state(
    _ outX0: UnsafeMutablePointer<Float>?,
    _ outY0: UnsafeMutablePointer<Float>?,
    _ outX1: UnsafeMutablePointer<Float>?,
    _ outY1: UnsafeMutablePointer<Float>?,
    _ outSelLoc: UnsafeMutablePointer<UInt32>?,
    _ outSelLen: UnsafeMutablePointer<UInt32>?,
    _ outMarkedLoc: UnsafeMutablePointer<UInt32>?,
    _ outMarkedLen: UnsafeMutablePointer<UInt32>?
) -> Int32

// MARK: - Bridge Constants

private enum BridgeTextAction {
    static let left: UInt32 = 1
    static let right: UInt32 = 2
    static let up: UInt32 = 3
    static let down: UInt32 = 4
    static let home: UInt32 = 5
    static let end: UInt32 = 6
    static let docStart: UInt32 = 7
    static let docEnd: UInt32 = 8
    static let backspace: UInt32 = 9
    static let delete: UInt32 = 10
    static let newline: UInt32 = 11
    static let tab: UInt32 = 12
    static let selectAll: UInt32 = 13
    static let undo: UInt32 = 14
    static let redo: UInt32 = 15
    static let commit: UInt32 = 16
    static let cancel: UInt32 = 17
    static let toggleBold: UInt32 = 18
    static let toggleItalic: UInt32 = 19
    static let toggleUnderline: UInt32 = 20
    static let increaseFontSize: UInt32 = 21
    static let decreaseFontSize: UInt32 = 22
    static let increaseLetterSpacing: UInt32 = 23
    static let decreaseLetterSpacing: UInt32 = 24
    static let increaseLineHeight: UInt32 = 25
    static let decreaseLineHeight: UInt32 = 26
    static let toggleStrikethrough: UInt32 = 27
}

private struct BridgeTextImeState {
    let x0: Float
    let y0: Float
    let x1: Float
    let y1: Float
    let selLoc: UInt32
    let selLen: UInt32
    let markedLoc: UInt32
    let markedLen: UInt32
}

@discardableResult
private func bridgeTextInsert(_ text: String) -> Bool {
    if text.isEmpty {
        return misarin_bridge_text_insert(nil, 0) != 0
    }
    var mutable = text
    return mutable.withUTF8 { buf in
        misarin_bridge_text_insert(buf.baseAddress, buf.count) != 0
    }
}

@discardableResult
private func bridgeTextSetPreedit(_ text: String, selStartUtf16: UInt32, selLenUtf16: UInt32) -> Bool {
    if text.isEmpty {
        return misarin_bridge_text_set_preedit(nil, 0, selStartUtf16, selLenUtf16) != 0
    }
    var mutable = text
    return mutable.withUTF8 { buf in
        misarin_bridge_text_set_preedit(buf.baseAddress, buf.count, selStartUtf16, selLenUtf16) != 0
    }
}

private func bridgeTextCopySelection(cut: Bool) -> String? {
    let probe = misarin_bridge_text_copy_selection(nil, 0, 0)
    guard probe < 0 else { return nil }
    let required = Int(-probe)
    guard required > 0 else { return nil }
    var buf = [UInt8](repeating: 0, count: required)
    let written = buf.withUnsafeMutableBufferPointer { ptr in
        misarin_bridge_text_copy_selection(ptr.baseAddress, ptr.count, cut ? 1 : 0)
    }
    guard written > 0 else { return nil }
    return String(decoding: buf.prefix(Int(written)), as: UTF8.self)
}

private func bridgeTextGetContentUtf8() -> String {
    let probe = misarin_bridge_text_get_content_utf8(nil, 0)
    guard probe < 0 else { return "" }
    let required = Int(-probe)
    guard required > 0 else { return "" }
    var buf = [UInt8](repeating: 0, count: required)
    let written = buf.withUnsafeMutableBufferPointer { ptr in
        misarin_bridge_text_get_content_utf8(ptr.baseAddress, ptr.count)
    }
    guard written > 0 else { return "" }
    return String(decoding: buf.prefix(Int(written)), as: UTF8.self)
}

private func bridgeTextGetImeState() -> BridgeTextImeState? {
    var x0: Float = 0
    var y0: Float = 0
    var x1: Float = 0
    var y1: Float = 0
    var selLoc: UInt32 = 0
    var selLen: UInt32 = 0
    var markedLoc: UInt32 = 0
    var markedLen: UInt32 = 0
    let ok = misarin_bridge_text_get_ime_state(
        &x0,
        &y0,
        &x1,
        &y1,
        &selLoc,
        &selLen,
        &markedLoc,
        &markedLen
    )
    guard ok != 0 else { return nil }
    return BridgeTextImeState(
        x0: x0,
        y0: y0,
        x1: x1,
        y1: y1,
        selLoc: selLoc,
        selLen: selLen,
        markedLoc: markedLoc,
        markedLen: markedLen
    )
}

private enum BridgeViewportFlags {
    static let showRulers: UInt32 = 1 << 0
    static let showPixelGrid: UInt32 = 1 << 1
    static let mirrorPreview: UInt32 = 1 << 2
    static let blackWhitePreview: UInt32 = 1 << 3
    static let hasActiveOverlay: UInt32 = 1 << 4
    static let isSpraying: UInt32 = 1 << 5
    static let perfOverlayEnabled: UInt32 = 1 << 6
}

private enum BridgePointerKind {
    static let down: UInt32 = 0
    static let move: UInt32 = 1
    static let up: UInt32 = 2
    static let cancel: UInt32 = 3
    static let hover: UInt32 = 4
}

private enum BridgeDeviceType {
    static let mouse: UInt32 = 0
    static let stylus: UInt32 = 1
    static let touch: UInt32 = 2
    static let stylusEraser: UInt32 = 3
}

private enum BridgeModifiers {
    static let shift: UInt32 = 1
    static let alt: UInt32 = 2
    static let ctrl: UInt32 = 4
    static let meta: UInt32 = 8
    static let secondary: UInt32 = 32
    static let space: UInt32 = 16
}

private enum BridgeGestureKind {
    static let pinchPanRotate: UInt32 = 0
    static let twoFingerTapUndo: UInt32 = 1
    static let twoFingerFlickReset: UInt32 = 2
    static let pencilDoubleTap: UInt32 = 3
    static let threeFingerTapRedo: UInt32 = 4
}

private enum BridgePencilInteraction {
    static let doubleTap: UInt32 = 0
    static let squeeze: UInt32 = 1
}

private enum BridgePencilPhase {
    static let began: UInt32 = 0
    static let changed: UInt32 = 1
    static let ended: UInt32 = 2
    static let cancelled: UInt32 = 3
}

private enum BridgePencilAction {
    static let defaultAction: UInt32 = 0
    static let switchEraser: UInt32 = 1
    static let switchPrevious: UInt32 = 2
    static let toggleColorPanel: UInt32 = 4
    static let undo: UInt32 = 5
    static let eyedropper: UInt32 = 6
    static let ignore: UInt32 = 7
}

// MARK: - Overlay JSON Model (Sendable)

private struct CanvasOverlayPayload: Decodable, Sendable {
    struct ViewInfo: Decodable, Sendable {
        let zoom: Double
        let pan_x: Double
        let pan_y: Double
        let rotation_deg: Double
        let pixel_grid_visible: Bool
        let pixel_grid_step: Double
        let black_white_preview: Bool
        let mirror_preview: Bool
        let tile_preview: Bool
    }

    struct CursorInfo: Decodable, Sendable {
        let visible: Bool
        let x: Double
        let y: Double
        let diameter: Double
        let resizing: Bool?
        let kind: String?
        let hover_z: Double?
        let tilt_x: Double?
        let tilt_y: Double?
        let altitude_deg: Double?
        let azimuth_deg: Double?
        let barrel_rotation_deg: Double?
        let hover_preview_enabled: Bool?
    }

    struct PerspectiveLine: Decodable, Sendable {
        let x0: Double
        let y0: Double
        let x1: Double
        let y1: Double
        let is_horizon: Bool
    }

    struct PerspectiveHandle: Decodable, Sendable {
        let id: String
        let x: Double
        let y: Double
    }

    struct PerspectiveInfo: Decodable, Sendable {
        let visible: Bool
        let horizon_y: Double
        let lines: [PerspectiveLine]
        let handles: [PerspectiveHandle]
    }

    struct SymmetryLine: Decodable, Sendable {
        let x0: Double
        let y0: Double
        let x1: Double
        let y1: Double
    }

    struct SymmetryInfo: Decodable, Sendable {
        let visible: Bool
        let mode: String?
        let axisX: Double?
        let axisY: Double?
        let radialCount: Int?
        let lines: [SymmetryLine]?
    }

    struct TransformHandle: Decodable, Sendable {
        let kind: String
        let x: Double
        let y: Double
    }

    struct FreeTransformInfo: Decodable, Sendable {
        let active: Bool
        let corners: [[Double]]
        let handles: [TransformHandle]
    }

    struct CurvePoint: Decodable, Sendable {
        let x: Double
        let y: Double
        let pressure: Double
    }

    struct SelectionPreviewInfo: Decodable, Sendable {
        let shape: String
        let additive: Bool
        let subtract: Bool?
        let fill: Bool?
        let closed: Bool
        let bounds: [Double]
        let points: [[Double]]
        let hover: [Double]?
    }

    struct ShapePreviewInfo: Decodable, Sendable {
        let variant: String
        let filled: Bool
        let stroke_width: Double
        let color_argb: UInt32
        let start: [Double]
        let end: [Double]
        let points: [[Double]]
    }

    struct PerspectivePenPreviewInfo: Decodable, Sendable {
        let anchor: [Double]
        let target: [Double]
        let snapped: [Double]
        let valid: Bool
    }

    struct CurvePenInfo: Decodable, Sendable {
        let active: Bool
        let placing: Bool
        let anchor: [Double]?
        let end: [Double]?
        let control: [Double]?
        let preview_points: [[Double]]
    }

    struct VectorPenAnchorInfo: Decodable, Sendable {
        let pos: [Double]
        let handleIn: [Double]?
        let handleOut: [Double]?
        let selected: Bool

        private enum CodingKeys: String, CodingKey {
            case pos
            case handleIn = "in"
            case handleOut = "out"
            case selected
        }
    }

    struct VectorPenInfo: Decodable, Sendable {
        let active: Bool
        let closed: Bool
        let selected: Int?
        let anchors: [VectorPenAnchorInfo]
        let curve_points: [[Double]]
        let rubber_points: [[Double]]
        let hover_kind: String?
        let hover_point: [Double]?
    }

    struct TextHandle: Decodable, Sendable {
        let kind: String
        let pos: [Double]
    }

    struct TextHoverInfo: Decodable, Sendable {
        let layer_id: String?
        let bounds: [Double]
        let corners: [[Double]]?
    }

    struct TextPreviewInfo: Decodable, Sendable {
        let active: Bool
        let session_seq: UInt64?
        let editing_layer_id: String?
        let origin: [Double]
        let bounds: [Double]
        let corners: [[Double]]?
        let caret: [[Double]]?
        let selection_quads: [[[Double]]]?
        let preedit_underlines: [[[Double]]]?
        let handles: [TextHandle]?
        let hover_cursor: String?
        let is_box_mode: Bool?
        let rotation_deg: Double?
        let has_preedit: Bool?
        let has_selection: Bool?
        let creating_box: [Double]?
        let caret_rev: UInt64?
        let text: String
        let font_size: Double
        let vertical: Bool
    }

    let doc_id: String?
    let revision: UInt64
    struct Scene3dGizmoAxes: Decodable {
        let x: [Double]
        let y: [Double]
        let z: [Double]
    }
    struct Scene3dGizmoInfo: Decodable {
        let active: Bool
        let mode: String?
        let active_axis: String?
        let center: [Double]
        let axes: Scene3dGizmoAxes
    }
    struct BucketPlaidDragPreviewInfo: Decodable, Sendable {
        let origin_x: Double
        let origin_y: Double
        let current_x: Double?
        let current_y: Double?
        let angle_deg: Double?
        let tile_size: Double?
        let dragged: Bool?
        let scale_unlocked: Bool?
    }

    let canvas_width: Int
    let canvas_height: Int
    let active_tool: String?
    let cursor_kind: String?
    let view: ViewInfo
    let cursor: CursorInfo
    let selection_polygons: [[[Double]]]
    let selection_fill_alpha: Double?
    let selection_preview: SelectionPreviewInfo?
    let shape_preview: ShapePreviewInfo?
    let perspective: PerspectiveInfo
    let symmetry: SymmetryInfo?
    let perspective_pen_preview: PerspectivePenPreviewInfo?
    let crop: [[Double]]?
    struct CropReveal: Decodable, Equatable, Sendable {
        let x, y, width, height: Double
        let pixel_width, pixel_height: Int
        let revision: UInt64
        let monochrome: Bool
    }
    struct CropExtension: Decodable, Sendable {
        let cx, cy, width, height: Double
        let reveal: CropReveal?
    }
    let crop_extension: CropExtension?
    let free_transform: FreeTransformInfo?
    let curve_points: [CurvePoint]
    let curve_pen: CurvePenInfo?
    let vector_pen: VectorPenInfo?
    let text_hover: TextHoverInfo?
    let text_preview: TextPreviewInfo?
    let scene3d_gizmo: Scene3dGizmoInfo?
    let bucket_plaid_drag_preview: BucketPlaidDragPreviewInfo?
}

// MARK: - Zero-Copy Aligned Persistent Pixel Buffer (Software Fallback)

private final class PersistentPixelBuffer {
    let pointer: UnsafeMutableRawPointer
    let capacity: Int
    let width: Int
    let height: Int

    init(width: Int, height: Int) {
        let safeW = max(1, width)
        let safeH = max(1, height)
        let bytes = safeW * safeH * 4
        self.pointer = UnsafeMutableRawPointer.allocate(byteCount: bytes, alignment: 64)
        self.capacity = bytes
        self.width = safeW
        self.height = safeH
    }

    deinit {
        pointer.deallocate()
    }
}

private enum CanvasFilterTier {
    case nearest
    case bilinear
    case trilinear
}

// MARK: - Metal GPU Canvas Backend (Single-Pass Canvas + 1px Border + Glyph-Atlas Rulers)

private struct MetalCanvasVertex {
    var ndcX: Float
    var ndcY: Float
    var u: Float
    var v: Float
}

private struct MetalUiVertex {
    var ndcX: Float
    var ndcY: Float
    var u: Float
    var v: Float
    var r: Float
    var g: Float
    var b: Float
    var a: Float
}

private struct MetalCanvasUniforms {
    var canvasWidth: Float
    var canvasHeight: Float
    var checkerTile: Float
    var shadowAlpha: Float
    var halfViewW: Float
    var halfViewH: Float
    var blurPts: Float
    var gridZoom: Float
}

private struct MetalSelectionUniforms {
    var halfCanvas: SIMD2<Float>
    var center: SIMD2<Float>
    var ndcScale: SIMD2<Float>
    var rotation: SIMD2<Float>
    var zoom: Float
    var mirrorX: Float
    var pixel: Float
    var phase: Float
    var fillAlpha: Float
    var fillCount: UInt32
}

private struct MetalRulerGlyph {
    var u0: Float = 0
    var v0: Float = 0
    var u1: Float = 0
    var v1: Float = 0
    var widthPts: Double = 0
    var heightPts: Double = 0
    var anchorOffsetX: Double = 0
    var anchorOffsetY: Double = 0
    var advancePts: Double = 0
}

@MainActor
private final class MetalCanvasBackend {
    private struct AtlasCacheKey: Equatable {
        let scaleQ: Int
        let isDark: Bool
        let rulerTextRgb: UInt32
    }

    private struct VertexSlice {
        var start: Int = 0
        var count: Int = 0
    }

    private static let shaderSource = """
    #include <metal_stdlib>
    using namespace metal;

    struct CanvasVertex {
        float2 ndc;
        float2 uv;
    };

    struct UiVertex {
        float2 ndc;
        float2 uv;
        float4 color;
    };

    struct CanvasUniforms {
        float2 canvasSize;
        float checkerTile;
        float shadowAlpha;
        float2 halfViewSize;
        float blurPts;
        float gridZoom;
    };

    struct VertexOut {
        float4 position [[position]];
        float2 uv;
    };

    struct UiVertexOut {
        float4 position [[position]];
        float2 uv;
        float4 color;
    };

    struct SelectionUniforms {
        float2 halfCanvas;
        float2 center;
        float2 ndcScale;
        float2 rotation;
        float zoom;
        float mirrorX;
        float pixel;
        float phase;
        float fillAlpha;
        uint fillCount;
    };

    struct SelectionOut {
        float4 position [[position]];
        float2 edge; // distance along the contour and across the stroke, in points
        float fillAlpha [[flat]];
    };

    // One strip per mask span or axis-aligned edge. Expand strokes in view
    // points before rotation so their width and dash period survive zooming.
    vertex SelectionOut misarin_selection_vs(
        const device float4* quads [[buffer(0)]],
        constant SelectionUniforms& u [[buffer(1)]],
        uint vid [[vertex_id]],
        uint iid [[instance_id]]
    ) {
        float4 q = quads[iid];
        float2 corner = float2(vid & 1u, vid >> 1u);
        SelectionOut out;
        float2 p;
        if (iid < u.fillCount) {
            p = (mix(q.xy, q.zw, corner) - u.halfCanvas) * u.zoom;
            out.edge = float2(0.0);
            out.fillAlpha = u.fillAlpha;
        } else {
            // The sign of w encodes the axis, z is the signed edge length.
            bool vertical = q.w < 0.0;
            float arc = vertical ? -q.w - 1.0 : q.w;
            float radius = 0.625 + 0.5 * u.pixel;
            float across = (corner.y * 2.0 - 1.0) * radius;
            float along = corner.x * abs(q.z) * u.zoom + (corner.x * 2.0 - 1.0) * radius;
            float advance = along * sign(q.z);
            p = (q.xy - u.halfCanvas) * u.zoom;
            p += vertical ? float2(across, advance) : float2(advance, across);
            out.edge = float2(fmod(arc * u.zoom, 12.0) + along + u.phase, across);
            out.fillAlpha = -1.0;
        }
        p.x *= u.mirrorX;
        float2 view = u.center + u.rotation * p.x + float2(-u.rotation.y, u.rotation.x) * p.y;
        out.position = float4(view * u.ndcScale + float2(-1.0, 1.0), 0.0, 1.0);
        return out;
    }

    fragment float4 misarin_selection_fs(
        SelectionOut in [[stage_in]],
        constant SelectionUniforms& u [[buffer(1)]]
    ) {
        if (in.fillAlpha >= 0.0) {
            return float4(float3(138.0, 43.0, 226.0) / 255.0, in.fillAlpha);
        }
        float coverage = saturate(0.5 + (0.625 - abs(in.edge.y)) / u.pixel);
        float d = abs(fract((in.edge.x + 3.0) / 12.0) * 12.0 - 6.0);
        float ink = saturate(0.5 + (3.0 - d) / u.pixel);
        return float4(mix(float3(1.0), float3(0.05, 0.05, 0.08), ink), coverage * 0.95);
    }

    vertex VertexOut misarin_canvas_vs(
        const device CanvasVertex* vertices [[buffer(0)]],
        uint vid [[vertex_id]]
    ) {
        VertexOut out;
        out.position = float4(vertices[vid].ndc, 0.0, 1.0);
        out.uv = vertices[vid].uv;
        return out;
    }

    fragment float4 misarin_canvas_fs(
        VertexOut in [[stage_in]],
        texture2d<float> canvasTex [[texture(0)]],
        sampler canvasSampler [[sampler(0)]],
        constant CanvasUniforms& u [[buffer(0)]]
    ) {
        float2 px = in.uv * u.canvasSize;
        float tile = max(1.0, u.checkerTile);
        int tx = int(floor(px.x / tile));
        int ty = int(floor(px.y / tile));
        bool alt = (((tx + ty) & 1) != 0);
        float3 checker = alt ? float3(0.82, 0.82, 0.85) : float3(0.95, 0.95, 0.96);
        float4 src = canvasTex.sample(canvasSampler, in.uv);
        // Texture pixels are Premultiplied BGRA8.
        float3 rgb = src.rgb + checker * (1.0 - src.a);
        // The grid and the ants share pixel boundaries. Keep the grid below
        // the selection even at high zoom, without a second presentation.
        if (u.gridZoom > 0.0) {
            float2 nearest = round(px);
            float2 dist = abs(px - nearest) * u.gridZoom;
            float pixel = max(0.001, length(dfdx(px)) * u.gridZoom);
            float2 lines = saturate(0.5 + (0.5 - dist) / pixel);
            if (nearest.x <= 0.0 || nearest.x >= u.canvasSize.x) lines.x = 0.0;
            if (nearest.y <= 0.0 || nearest.y >= u.canvasSize.y) lines.y = 0.0;
            rgb = mix(rgb, float3(0.5, 0.5, 0.55), 0.32 * max(lines.x, lines.y));
        }
        return float4(rgb, 1.0);
    }

    fragment float4 misarin_shadow_fs(
        VertexOut in [[stage_in]],
        constant CanvasUniforms& u [[buffer(0)]]
    ) {
        float2 q = abs(in.uv) - u.halfViewSize;
        float outside = length(max(q, float2(0.0)));
        float t = clamp(1.0 - outside / max(1.0, u.blurPts), 0.0, 1.0);
        float a = t * t * t * u.shadowAlpha;
        return float4(0.0, 0.0, 0.0, a);
    }

    vertex UiVertexOut misarin_ui_vs(
        const device UiVertex* vertices [[buffer(0)]],
        uint vid [[vertex_id]]
    ) {
        UiVertexOut out;
        out.position = float4(vertices[vid].ndc, 0.0, 1.0);
        out.uv = vertices[vid].uv;
        out.color = vertices[vid].color;
        return out;
    }

    fragment float4 misarin_solid_fs(
        UiVertexOut in [[stage_in]]
    ) {
        return in.color;
    }

    fragment float4 misarin_glyph_fs(
        UiVertexOut in [[stage_in]],
        texture2d<float> atlasTex [[texture(0)]],
        sampler atlasSampler [[sampler(0)]]
    ) {
        // Atlas texels are Premultiplied BGRA8 baked via CoreText.
        return atlasTex.sample(atlasSampler, in.uv) * in.color;
    }
    """

    let device: MTLDevice
    private let commandQueue: MTLCommandQueue
    private let canvasPipeline: MTLRenderPipelineState
    private let shadowPipeline: MTLRenderPipelineState
    private let solidPipeline: MTLRenderPipelineState
    private let glyphPipeline: MTLRenderPipelineState
    private let selectionPipeline: MTLRenderPipelineState
    private var selectionBuffer: MTLBuffer?
    private var selectionGeneration: UInt64 = 0
    private var selectionCount = 0
    private var selectionFillCount = 0
    private var selectionNeedsClear = false
    var selectionNeedsFrame: Bool { selectionBuffer != nil || selectionNeedsClear }
    private let nearestSampler: MTLSamplerState
    private let linearSampler: MTLSamplerState
    private let trilinearSampler: MTLSamplerState

    private(set) var texture: MTLTexture?
    private(set) var textureWidth: Int = 0
    private(set) var textureHeight: Int = 0
    private var mipmapsDirty: Bool = true

    // Pre-baked ruler glyph atlas (rebuilt only when scale / isDark / ruler text color changes).
    private let rulerFont: CTFont = CTFontCreateUIFontForLanguage(.userFixedPitch, 8.5, nil)
        ?? CTFontCreateWithName("Menlo" as CFString, 8.5, nil)
    private let cornerFont: CTFont = CTFontCreateUIFontForLanguage(.userFixedPitch, 8.0, nil)
        ?? CTFontCreateWithName("Menlo" as CFString, 8.0, nil)
    private var atlasCacheKey: AtlasCacheKey?
    private var glyphAtlasTexture: MTLTexture?
    private var horizontalGlyphs: [MetalRulerGlyph] = Array(repeating: MetalRulerGlyph(), count: 11)
    private var verticalGlyphs: [MetalRulerGlyph] = Array(repeating: MetalRulerGlyph(), count: 11)
    private var cornerPxGlyph = MetalRulerGlyph()

    // Triple-buffered reusable vertex buffer ring for 1px border + ruler geometry (zero per-frame heap churn).
    private var uiVertexBuffers: [MTLBuffer?] = [nil, nil, nil]
    private var uiVertexBufferIndex: Int = 0
    private var uiVertices: [MetalUiVertex] = []
    private var labelAsciiScratch: [UInt8] = []

    init?() {
        guard let device = MTLCreateSystemDefaultDevice(),
              let queue = device.makeCommandQueue(),
              let library = try? device.makeLibrary(source: Self.shaderSource, options: nil),
              let vs = library.makeFunction(name: "misarin_canvas_vs"),
              let canvasFs = library.makeFunction(name: "misarin_canvas_fs"),
              let shadowFs = library.makeFunction(name: "misarin_shadow_fs"),
              let uiVs = library.makeFunction(name: "misarin_ui_vs"),
              let selectionVs = library.makeFunction(name: "misarin_selection_vs"),
              let selectionFs = library.makeFunction(name: "misarin_selection_fs"),
              let solidFs = library.makeFunction(name: "misarin_solid_fs"),
              let glyphFs = library.makeFunction(name: "misarin_glyph_fs") else {
            return nil
        }

        let canvasDesc = MTLRenderPipelineDescriptor()
        canvasDesc.vertexFunction = vs
        canvasDesc.fragmentFunction = canvasFs
        canvasDesc.colorAttachments[0].pixelFormat = .bgra8Unorm

        let shadowDesc = MTLRenderPipelineDescriptor()
        shadowDesc.vertexFunction = vs
        shadowDesc.fragmentFunction = shadowFs
        shadowDesc.colorAttachments[0].pixelFormat = .bgra8Unorm
        shadowDesc.colorAttachments[0].isBlendingEnabled = true
        shadowDesc.colorAttachments[0].sourceRGBBlendFactor = .sourceAlpha
        shadowDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
        shadowDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
        shadowDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha

        let solidDesc = MTLRenderPipelineDescriptor()
        solidDesc.vertexFunction = uiVs
        solidDesc.fragmentFunction = solidFs
        solidDesc.colorAttachments[0].pixelFormat = .bgra8Unorm
        solidDesc.colorAttachments[0].isBlendingEnabled = true
        solidDesc.colorAttachments[0].sourceRGBBlendFactor = .sourceAlpha
        solidDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
        solidDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
        solidDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha

        let selectionDesc = solidDesc.copy() as! MTLRenderPipelineDescriptor
        selectionDesc.vertexFunction = selectionVs
        selectionDesc.fragmentFunction = selectionFs

        let glyphDesc = MTLRenderPipelineDescriptor()
        glyphDesc.vertexFunction = uiVs
        glyphDesc.fragmentFunction = glyphFs
        glyphDesc.colorAttachments[0].pixelFormat = .bgra8Unorm
        glyphDesc.colorAttachments[0].isBlendingEnabled = true
        // Premultiplied alpha blending (matches CoreText premultipliedFirst BGRA8 output).
        glyphDesc.colorAttachments[0].sourceRGBBlendFactor = .one
        glyphDesc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
        glyphDesc.colorAttachments[0].sourceAlphaBlendFactor = .one
        glyphDesc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha

        let nearestDesc = MTLSamplerDescriptor()
        nearestDesc.minFilter = .nearest
        nearestDesc.magFilter = .nearest
        nearestDesc.mipFilter = .notMipmapped
        nearestDesc.sAddressMode = .clampToEdge
        nearestDesc.tAddressMode = .clampToEdge

        let linearDesc = MTLSamplerDescriptor()
        linearDesc.minFilter = .linear
        linearDesc.magFilter = .linear
        linearDesc.mipFilter = .notMipmapped
        linearDesc.sAddressMode = .clampToEdge
        linearDesc.tAddressMode = .clampToEdge

        let trilinearDesc = MTLSamplerDescriptor()
        trilinearDesc.minFilter = .linear
        trilinearDesc.magFilter = .linear
        trilinearDesc.mipFilter = .linear
        trilinearDesc.sAddressMode = .clampToEdge
        trilinearDesc.tAddressMode = .clampToEdge

        guard let canvasPipeline = try? device.makeRenderPipelineState(descriptor: canvasDesc),
              let shadowPipeline = try? device.makeRenderPipelineState(descriptor: shadowDesc),
              let solidPipeline = try? device.makeRenderPipelineState(descriptor: solidDesc),
              let selectionPipeline = try? device.makeRenderPipelineState(descriptor: selectionDesc),
              let glyphPipeline = try? device.makeRenderPipelineState(descriptor: glyphDesc),
              let nearestSampler = device.makeSamplerState(descriptor: nearestDesc),
              let linearSampler = device.makeSamplerState(descriptor: linearDesc),
              let trilinearSampler = device.makeSamplerState(descriptor: trilinearDesc) else {
            return nil
        }

        self.device = device
        self.commandQueue = queue
        self.canvasPipeline = canvasPipeline
        self.shadowPipeline = shadowPipeline
        self.solidPipeline = solidPipeline
        self.selectionPipeline = selectionPipeline
        self.glyphPipeline = glyphPipeline
        self.nearestSampler = nearestSampler
        self.linearSampler = linearSampler
        self.trilinearSampler = trilinearSampler
        self.uiVertices.reserveCapacity(4096)
        self.labelAsciiScratch.reserveCapacity(16)
    }

    var hasTexture: Bool { texture != nil }

    // Called on overlay changes only. Write directly into a new shared buffer
    // so in-flight frames keep their immutable copy of the previous selection.
    func syncSelection() -> Bool {
        var generation: UInt64 = 0
        var fillCount = 0
        let status = misarin_bridge_selection_geometry(
            selectionGeneration, &generation, nil, 0, &fillCount
        )
        if generation == selectionGeneration { return true }
        selectionNeedsClear = selectionNeedsFrame
        selectionBuffer = nil
        selectionGeneration = 0
        selectionCount = 0
        selectionFillCount = 0
        if generation == 0 { return true }

        let capacity = -Int(status)
        let length = capacity * MemoryLayout<SIMD4<Float>>.stride
        guard capacity > 0, length <= device.maxBufferLength,
              let buffer = device.makeBuffer(length: length, options: .storageModeShared) else {
            return false
        }
        let count = misarin_bridge_selection_geometry(
            0, &generation, buffer.contents().assumingMemoryBound(to: Float.self), capacity, &fillCount
        )
        guard count > 0 else { return generation == 0 }
        selectionGeneration = generation
        selectionBuffer = buffer
        selectionCount = Int(count)
        selectionFillCount = fillCount
        return true
    }

    func hasValidTexture(width: Int, height: Int) -> Bool {
        texture != nil && textureWidth == width && textureHeight == height
    }

    func uploadDirty(
        bytes: UnsafeRawPointer,
        width: Int,
        height: Int,
        x: Int,
        y: Int,
        rw: Int,
        rh: Int,
        isFull: Bool
    ) -> Bool {
        guard width > 0, height > 0, rw > 0, rh > 0 else { return false }
        if texture == nil || textureWidth != width || textureHeight != height {
            let desc = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: .bgra8Unorm,
                width: width,
                height: height,
                mipmapped: true
            )
            desc.usage = [.shaderRead]
            guard let created = device.makeTexture(descriptor: desc) else {
                return false
            }
            created.replace(
                region: MTLRegionMake2D(0, 0, width, height),
                mipmapLevel: 0,
                withBytes: bytes,
                bytesPerRow: width * 4
            )
            texture = created
            textureWidth = width
            textureHeight = height
            mipmapsDirty = true
            return true
        }
        guard let tex = texture else { return false }
        if isFull {
            tex.replace(
                region: MTLRegionMake2D(0, 0, width, height),
                mipmapLevel: 0,
                withBytes: bytes,
                bytesPerRow: width * 4
            )
            mipmapsDirty = true
            return true
        }
        let clampedX = min(max(0, x), width - 1)
        let clampedY = min(max(0, y), height - 1)
        let clampedW = min(rw, width - clampedX)
        let clampedH = min(rh, height - clampedY)
        guard clampedW > 0, clampedH > 0 else { return false }
        tex.replace(
            region: MTLRegionMake2D(clampedX, clampedY, clampedW, clampedH),
            mipmapLevel: 0,
            withBytes: bytes,
            bytesPerRow: rw * 4
        )
        mipmapsDirty = true
        return true
    }

    private func ensureGlyphAtlas(scale: CGFloat, isDark: Bool, rulerTextRgb: UInt32) -> MTLTexture? {
        let clampedScale = max(1.0, min(4.0, scale))
        let key = AtlasCacheKey(
            scaleQ: Int((clampedScale * 4.0).rounded()),
            isDark: isDark,
            rulerTextRgb: rulerTextRgb
        )
        if key == atlasCacheKey, let existing = glyphAtlasTexture {
            return existing
        }

        let textColor = CGColor(
            red: CGFloat((rulerTextRgb >> 16) & 0xFF) / 255.0,
            green: CGFloat((rulerTextRgb >> 8) & 0xFF) / 255.0,
            blue: CGFloat(rulerTextRgb & 0xFF) / 255.0,
            alpha: 1.0
        )

        let chars: [String] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "-"]
        let rulerAttrs: [CFString: Any] = [
            kCTFontAttributeName: rulerFont,
            kCTForegroundColorAttributeName: textColor,
        ]
        let cornerAttrs: [CFString: Any] = [
            kCTFontAttributeName: cornerFont,
            kCTForegroundColorAttributeName: textColor,
        ]

        struct MeasuredGlyph {
            let line: CTLine
            let advance: Double
            let ascent: Double
            let descent: Double
        }

        func measure(_ text: String, attrs: [CFString: Any]) -> MeasuredGlyph? {
            guard let attrStr = CFAttributedStringCreate(
                kCFAllocatorDefault,
                text as CFString,
                attrs as CFDictionary
            ) else { return nil }
            let line = CTLineCreateWithAttributedString(attrStr)
            var asc: CGFloat = 0
            var desc: CGFloat = 0
            var lead: CGFloat = 0
            let adv = CGFloat(CTLineGetTypographicBounds(line, &asc, &desc, &lead))
            return MeasuredGlyph(
                line: line,
                advance: max(1.0, Double(adv)),
                ascent: max(1.0, Double(asc)),
                descent: max(0.0, Double(desc))
            )
        }

        var measuredChars: [MeasuredGlyph] = []
        measuredChars.reserveCapacity(chars.count)
        for ch in chars {
            guard let m = measure(ch, attrs: rulerAttrs) else { return nil }
            measuredChars.append(m)
        }
        let unitText = "px" // bern-ignore-l10n
        guard let measuredPx = measure(unitText, attrs: cornerAttrs) else { return nil }

        let pad = 2.0
        let gutter = 2.0

        struct CellPlacement {
            let x: Double
            let y: Double
            let w: Double
            let h: Double
            let anchorX: Double
            let anchorY: Double
            let advance: Double
            let line: CTLine
            let vertical: Bool
        }

        var placements: [CellPlacement] = []
        placements.reserveCapacity(23)

        // Row 0: 11 horizontal digits/minus + "px" corner badge
        var penX = gutter
        var row0Height = 0.0
        for m in measuredChars {
            let cw = ceil(m.advance) + pad * 2.0
            let ch = ceil(m.ascent + m.descent) + pad * 2.0
            placements.append(CellPlacement(
                x: penX,
                y: gutter,
                w: cw,
                h: ch,
                anchorX: pad,
                anchorY: pad + ceil(m.ascent),
                advance: m.advance,
                line: m.line,
                vertical: false
            ))
            penX += cw + gutter
            row0Height = max(row0Height, ch)
        }
        let pxW = ceil(measuredPx.advance) + pad * 2.0
        let pxH = ceil(measuredPx.ascent + measuredPx.descent) + pad * 2.0
        placements.append(CellPlacement(
            x: penX,
            y: gutter,
            w: pxW,
            h: pxH,
            anchorX: pad,
            anchorY: pad + ceil(measuredPx.ascent),
            advance: measuredPx.advance,
            line: measuredPx.line,
            vertical: false
        ))
        let row0Width = penX + pxW + gutter
        row0Height = max(row0Height, pxH)

        // Row 1: 11 vertical pre-rotated (-90 deg) digits/minus for left ruler
        let row1Y = gutter + row0Height + gutter
        var penX1 = gutter
        var row1Height = 0.0
        for m in measuredChars {
            let cw = ceil(m.ascent + m.descent) + pad * 2.0
            let ch = ceil(m.advance) + pad * 2.0
            placements.append(CellPlacement(
                x: penX1,
                y: row1Y,
                w: cw,
                h: ch,
                anchorX: pad + ceil(m.ascent),
                anchorY: pad + ceil(m.advance),
                advance: m.advance,
                line: m.line,
                vertical: true
            ))
            penX1 += cw + gutter
            row1Height = max(row1Height, ch)
        }
        let row1Width = penX1

        let totalPtsW = max(row0Width, row1Width)
        let totalPtsH = row1Y + row1Height + gutter
        let atlasPxW = max(1, Int(ceil(totalPtsW * Double(clampedScale))))
        let atlasPxH = max(1, Int(ceil(totalPtsH * Double(clampedScale))))
        let atlasPtsW = Double(atlasPxW) / Double(clampedScale)
        let atlasPtsH = Double(atlasPxH) / Double(clampedScale)

        let bytesPerRow = atlasPxW * 4
        var pixels = [UInt8](repeating: 0, count: bytesPerRow * atlasPxH)
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        )
        let colorSpace = CGColorSpaceCreateDeviceRGB()

        let drawn: Bool = pixels.withUnsafeMutableBytes { raw in
            guard let base = raw.baseAddress,
                  let ctx = CGContext(
                      data: base,
                      width: atlasPxW,
                      height: atlasPxH,
                      bitsPerComponent: 8,
                      bytesPerRow: bytesPerRow,
                      space: colorSpace,
                      bitmapInfo: bitmapInfo.rawValue
                  ) else {
                return false
            }
            ctx.setAllowsAntialiasing(true)
            ctx.setShouldAntialias(true)
            ctx.setAllowsFontSmoothing(false)
            ctx.setShouldSmoothFonts(false)

            // Flip to top-left origin in logical points so row 0 in memory matches UV v = 0 (upright in Metal).
            ctx.translateBy(x: 0, y: CGFloat(atlasPxH))
            ctx.scaleBy(x: clampedScale, y: -clampedScale)

            for p in placements {
                ctx.saveGState()
                ctx.translateBy(x: CGFloat(p.x + p.anchorX), y: CGFloat(p.y + p.anchorY))
                if p.vertical {
                    ctx.rotate(by: -.pi / 2.0)
                }
                ctx.scaleBy(x: 1.0, y: -1.0)
                ctx.textMatrix = .identity
                ctx.textPosition = .zero
                CTLineDraw(p.line, ctx)
                ctx.restoreGState()
            }
            return true
        }
        guard drawn else { return nil }

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm,
            width: atlasPxW,
            height: atlasPxH,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        guard let tex = device.makeTexture(descriptor: desc) else { return nil }
        pixels.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            tex.replace(
                region: MTLRegionMake2D(0, 0, atlasPxW, atlasPxH),
                mipmapLevel: 0,
                withBytes: base,
                bytesPerRow: bytesPerRow
            )
        }

        for i in 0..<11 {
            let p = placements[i]
            horizontalGlyphs[i] = MetalRulerGlyph(
                u0: Float(p.x / atlasPtsW),
                v0: Float(p.y / atlasPtsH),
                u1: Float((p.x + p.w) / atlasPtsW),
                v1: Float((p.y + p.h) / atlasPtsH),
                widthPts: p.w,
                heightPts: p.h,
                anchorOffsetX: p.anchorX,
                anchorOffsetY: p.anchorY,
                advancePts: p.advance
            )
        }
        do {
            let p = placements[11]
            cornerPxGlyph = MetalRulerGlyph(
                u0: Float(p.x / atlasPtsW),
                v0: Float(p.y / atlasPtsH),
                u1: Float((p.x + p.w) / atlasPtsW),
                v1: Float((p.y + p.h) / atlasPtsH),
                widthPts: p.w,
                heightPts: p.h,
                anchorOffsetX: p.anchorX,
                anchorOffsetY: p.anchorY,
                advancePts: p.advance
            )
        }
        for i in 0..<11 {
            let p = placements[12 + i]
            verticalGlyphs[i] = MetalRulerGlyph(
                u0: Float(p.x / atlasPtsW),
                v0: Float(p.y / atlasPtsH),
                u1: Float((p.x + p.w) / atlasPtsW),
                v1: Float((p.y + p.h) / atlasPtsH),
                widthPts: p.w,
                heightPts: p.h,
                anchorOffsetX: p.anchorX,
                anchorOffsetY: p.anchorY,
                advancePts: p.advance
            )
        }

        glyphAtlasTexture = tex
        atlasCacheKey = key
        return tex
    }

    @inline(__always)
    private static func glyphIndex(forAscii byte: UInt8) -> Int? {
        if byte >= 48 && byte <= 57 {
            return Int(byte - 48)
        }
        if byte == 45 {
            return 10
        }
        return nil
    }

    private func formatIntAscii(_ value: Int) {
        labelAsciiScratch.removeAll(keepingCapacity: true)
        if value == 0 {
            labelAsciiScratch.append(48)
            return
        }
        let negative = value < 0
        if negative {
            labelAsciiScratch.append(45)
        }
        let startIdx = labelAsciiScratch.count
        var n: UInt64 = negative ? UInt64(bitPattern: -Int64(value)) : UInt64(value)
        while n > 0 {
            labelAsciiScratch.append(UInt8(48 + (n % 10)))
            n /= 10
        }
        var lo = startIdx
        var hi = labelAsciiScratch.count - 1
        while lo < hi {
            labelAsciiScratch.swapAt(lo, hi)
            lo += 1
            hi -= 1
        }
    }

    private func ensureUiVertexBuffer(byteCount: Int) -> MTLBuffer? {
        guard byteCount > 0 else { return nil }
        let idx = uiVertexBufferIndex
        uiVertexBufferIndex = (uiVertexBufferIndex + 1) % uiVertexBuffers.count
        if let existing = uiVertexBuffers[idx], existing.length >= byteCount {
            return existing
        }
        var allocSize = 16384
        while allocSize < byteCount {
            allocSize *= 2
        }
        let buf = device.makeBuffer(length: allocSize, options: .storageModeShared)
        uiVertexBuffers[idx] = buf
        return buf
    }

    private func encodeRenderPass(
        into cmdBuf: MTLCommandBuffer,
        targetTexture: MTLTexture,
        viewSize: CGSize,
        scale: CGFloat,
        renderer: CanvasSurfaceRenderer
    ) -> Bool {
        let vw = Double(viewSize.width)
        let vh = Double(viewSize.height)
        guard vw >= 1.0, vh >= 1.0 else { return false }
        let safeScale = max(1.0, scale)
        let drawableW = targetTexture.width
        let drawableH = targetTexture.height
        guard drawableW >= 1, drawableH >= 1 else { return false }

        let z = max(0.05, renderer.zoom)

        let chrome = renderer.chrome
        let clearColor = MTLClearColor(
            red: Double((chrome.backdrop >> 16) & 0xFF) / 255.0,
            green: Double((chrome.backdrop >> 8) & 0xFF) / 255.0,
            blue: Double(chrome.backdrop & 0xFF) / 255.0,
            alpha: 1.0
        )

        let r = CanvasSurfaceRenderer.rulerThicknessDouble
        let paintW = max(1.0, vw - r)
        let paintH = max(1.0, vh - r)
        let showRulers = renderer.showRulers && vw > r && vh > r

        let rulerPxX = min(drawableW, max(0, Int((r * Double(safeScale)).rounded(.down))))
        let rulerPxY = min(drawableH, max(0, Int((r * Double(safeScale)).rounded(.down))))
        let scissorX = showRulers ? rulerPxX : 0
        let scissorY = showRulers ? rulerPxY : 0
        let scissorW = max(0, drawableW - scissorX)
        let scissorH = max(0, drawableH - scissorY)

        let cw = Double(max(1, renderer.canvasWidth))
        let ch = Double(max(1, renderer.canvasHeight))
        let rotRad = renderer.rotationDeg * .pi / 180.0
        let cosR = cos(rotRad)
        let sinR = sin(rotRad)
        let centerX = r + paintW * 0.5 + renderer.panX
        let centerY = r + paintH * 0.5 + renderer.panY
        let halfViewW = cw * 0.5 * z
        let halfViewH = ch * 0.5 * z

        @inline(__always)
        func toNdc(_ vx: Double, _ vy: Double) -> (Float, Float) {
            (Float((vx / vw) * 2.0 - 1.0), Float(1.0 - (vy / vh) * 2.0))
        }

        @inline(__always)
        func appendRect(
            x0: Double, y0: Double, x1: Double, y1: Double,
            u0: Float = 0, v0: Float = 0, u1: Float = 0, v1: Float = 0,
            cr: Float, cg: Float, cb: Float, ca: Float = 1.0
        ) {
            let (nx0, ny0) = toNdc(x0, y0)
            let (nx1, ny1) = toNdc(x1, y1)
            let vTL = MetalUiVertex(ndcX: nx0, ndcY: ny0, u: u0, v: v0, r: cr, g: cg, b: cb, a: ca)
            let vTR = MetalUiVertex(ndcX: nx1, ndcY: ny0, u: u1, v: v0, r: cr, g: cg, b: cb, a: ca)
            let vBL = MetalUiVertex(ndcX: nx0, ndcY: ny1, u: u0, v: v1, r: cr, g: cg, b: cb, a: ca)
            let vBR = MetalUiVertex(ndcX: nx1, ndcY: ny1, u: u1, v: v1, r: cr, g: cg, b: cb, a: ca)
            uiVertices.append(vTL)
            uiVertices.append(vTR)
            uiVertices.append(vBL)
            uiVertices.append(vTR)
            uiVertices.append(vBR)
            uiVertices.append(vBL)
        }

        @inline(__always)
        func appendRotatedCanvasEdge(
            ox0: Double, oy0: Double, ox1: Double, oy1: Double,
            cr: Float, cg: Float, cb: Float
        ) {
            let p00x = centerX + (ox0 * cosR - oy0 * sinR)
            let p00y = centerY + (ox0 * sinR + oy0 * cosR)
            let p10x = centerX + (ox1 * cosR - oy0 * sinR)
            let p10y = centerY + (ox1 * sinR + oy0 * cosR)
            let p01x = centerX + (ox0 * cosR - oy1 * sinR)
            let p01y = centerY + (ox0 * sinR + oy1 * cosR)
            let p11x = centerX + (ox1 * cosR - oy1 * sinR)
            let p11y = centerY + (ox1 * sinR + oy1 * cosR)
            let (n00x, n00y) = toNdc(p00x, p00y)
            let (n10x, n10y) = toNdc(p10x, p10y)
            let (n01x, n01y) = toNdc(p01x, p01y)
            let (n11x, n11y) = toNdc(p11x, p11y)
            let vTL = MetalUiVertex(ndcX: n00x, ndcY: n00y, u: 0, v: 0, r: cr, g: cg, b: cb, a: 1.0)
            let vTR = MetalUiVertex(ndcX: n10x, ndcY: n10y, u: 0, v: 0, r: cr, g: cg, b: cb, a: 1.0)
            let vBL = MetalUiVertex(ndcX: n01x, ndcY: n01y, u: 0, v: 0, r: cr, g: cg, b: cb, a: 1.0)
            let vBR = MetalUiVertex(ndcX: n11x, ndcY: n11y, u: 0, v: 0, r: cr, g: cg, b: cb, a: 1.0)
            uiVertices.append(vTL)
            uiVertices.append(vTR)
            uiVertices.append(vBL)
            uiVertices.append(vTR)
            uiVertices.append(vBR)
            uiVertices.append(vBL)
        }

        uiVertices.removeAll(keepingCapacity: true)

        // A. 1px Canvas Frame Border (exact same transform as canvas quad -> 0-frame phase tearing)
        var borderSlice = VertexSlice()
        if scissorW > 0, scissorH > 0, texture != nil {
            borderSlice.start = uiVertices.count
            let frameR = Float((chrome.paperBorder >> 16) & 0xFF) / 255.0
            let frameG = Float((chrome.paperBorder >> 8) & 0xFF) / 255.0
            let frameB = Float(chrome.paperBorder & 0xFF) / 255.0
            let halfT = 0.5
            // Top edge
            appendRotatedCanvasEdge(
                ox0: -halfViewW - halfT, oy0: -halfViewH - halfT,
                ox1: halfViewW + halfT, oy1: -halfViewH + halfT,
                cr: frameR, cg: frameG, cb: frameB
            )
            // Bottom edge
            appendRotatedCanvasEdge(
                ox0: -halfViewW - halfT, oy0: halfViewH - halfT,
                ox1: halfViewW + halfT, oy1: halfViewH + halfT,
                cr: frameR, cg: frameG, cb: frameB
            )
            // Left edge
            appendRotatedCanvasEdge(
                ox0: -halfViewW - halfT, oy0: -halfViewH + halfT,
                ox1: -halfViewW + halfT, oy1: halfViewH - halfT,
                cr: frameR, cg: frameG, cb: frameB
            )
            // Right edge
            appendRotatedCanvasEdge(
                ox0: halfViewW - halfT, oy0: -halfViewH + halfT,
                ox1: halfViewW + halfT, oy1: halfViewH - halfT,
                cr: frameR, cg: frameG, cb: frameB
            )
            borderSlice.count = uiVertices.count - borderSlice.start
        }

        // B. Single-pass GPU Rulers (top 18pt, left 18pt, top-left 18x18 "px" corner)
        var topSolidSlice = VertexSlice()
        var topGlyphSlice = VertexSlice()
        var leftSolidSlice = VertexSlice()
        var leftGlyphSlice = VertexSlice()
        var cornerSolidSlice = VertexSlice()
        var cornerGlyphSlice = VertexSlice()
        var activeAtlasTex: MTLTexture?

        if showRulers {
            activeAtlasTex = ensureGlyphAtlas(
                scale: safeScale,
                isDark: renderer.isDark,
                rulerTextRgb: chrome.rulerText
            )
            func rgb(_ color: UInt32) -> (Float, Float, Float) {
                (Float((color >> 16) & 0xFF) / 255.0,
                 Float((color >> 8) & 0xFF) / 255.0,
                 Float(color & 0xFF) / 255.0)
            }
            let (bgR, bgG, bgB) = rgb(chrome.rulerBg)
            let (borderR, borderG, borderB) = rgb(chrome.rulerBorder)
            let (majorR, majorG, majorB) = rgb(chrome.rulerMajor)
            let (minorR, minorG, minorB) = rgb(chrome.rulerMinor)

            let step = CanvasSurfaceRenderer.selectRulerStep(zoom: z)
            let subCount: Int = step >= 4.0 ? (Int(step) % 4 == 0 ? 4 : 5) : 1
            let subStep = step / Double(subCount)
            let invScale = 1.0 / Double(safeScale)

            @inline(__always)
            func snapPt(_ v: Double) -> Double {
                (v * Double(safeScale)).rounded() * invScale
            }

            // 1. Top ruler solid geometry (bg + ticks + bottom 1px hairline)
            let originX = r + paintW * 0.5 + renderer.panX - cw * 0.5 * z
            let minCanvasX = (r - originX) / z
            let maxCanvasX = (vw - originX) / z
            let startMajorX = floor(minCanvasX / step) * step - step
            let endMajorX = ceil(maxCanvasX / step) * step + step

            topSolidSlice.start = uiVertices.count
            appendRect(x0: r, y0: 0.0, x1: vw, y1: r, cr: bgR, cg: bgG, cb: bgB)
            var cxVal = startMajorX
            while cxVal <= endMajorX {
                for s in 0..<subCount {
                    let tickCanvas = cxVal + Double(s) * subStep
                    let sx = (originX + tickCanvas * z).rounded()
                    if sx < r - 1.0 || sx > vw + 1.0 { continue }
                    let isMajor = (s == 0)
                    let isMid = (!isMajor && subCount == 4 && s == 2)
                    let tickH = isMajor ? 7.0 : (isMid ? 5.0 : 3.0)
                    appendRect(
                        x0: sx,
                        y0: r - tickH,
                        x1: sx + 1.0,
                        y1: r,
                        cr: isMajor ? majorR : minorR,
                        cg: isMajor ? majorG : minorG,
                        cb: isMajor ? majorB : minorB
                    )
                }
                cxVal += step
            }
            appendRect(x0: r, y0: r - 1.0, x1: vw, y1: r, cr: borderR, cg: borderG, cb: borderB)
            topSolidSlice.count = uiVertices.count - topSolidSlice.start

            // 2. Top ruler horizontal digit labels (from pre-baked glyph atlas)
            if activeAtlasTex != nil {
                topGlyphSlice.start = uiVertices.count
                cxVal = startMajorX
                while cxVal <= endMajorX {
                    let sx = (originX + cxVal * z).rounded() + 0.5
                    if sx >= r - 48.0 && sx <= vw + 1.0 {
                        let displayVal = renderer.mirrorPreview ? (cw - cxVal) : cxVal
                        formatIntAscii(Int(displayVal.rounded()))
                        var cursorX = sx + 2.5
                        let baselineY = 9.5
                        for byte in labelAsciiScratch {
                            guard let gi = Self.glyphIndex(forAscii: byte) else { continue }
                            let g = horizontalGlyphs[gi]
                            let vx0 = snapPt(cursorX - g.anchorOffsetX)
                            let vy0 = snapPt(baselineY - g.anchorOffsetY)
                            appendRect(
                                x0: vx0,
                                y0: vy0,
                                x1: vx0 + g.widthPts,
                                y1: vy0 + g.heightPts,
                                u0: g.u0, v0: g.v0, u1: g.u1, v1: g.v1,
                                cr: 1.0, cg: 1.0, cb: 1.0, ca: 1.0
                            )
                            cursorX += g.advancePts
                        }
                    }
                    cxVal += step
                }
                topGlyphSlice.count = uiVertices.count - topGlyphSlice.start
            }

            // 3. Left ruler solid geometry (bg + ticks + right 1px hairline)
            let originY = r + paintH * 0.5 + renderer.panY - ch * 0.5 * z
            let minCanvasY = (r - originY) / z
            let maxCanvasY = (vh - originY) / z
            let startMajorY = floor(minCanvasY / step) * step - step
            let endMajorY = ceil(maxCanvasY / step) * step + step

            leftSolidSlice.start = uiVertices.count
            appendRect(x0: 0.0, y0: r, x1: r, y1: vh, cr: bgR, cg: bgG, cb: bgB)
            var cyVal = startMajorY
            while cyVal <= endMajorY {
                for s in 0..<subCount {
                    let tickCanvas = cyVal + Double(s) * subStep
                    let sy = (originY + tickCanvas * z).rounded()
                    if sy < r - 1.0 || sy > vh + 1.0 { continue }
                    let isMajor = (s == 0)
                    let isMid = (!isMajor && subCount == 4 && s == 2)
                    let tickW = isMajor ? 7.0 : (isMid ? 5.0 : 3.0)
                    appendRect(
                        x0: r - tickW,
                        y0: sy,
                        x1: r,
                        y1: sy + 1.0,
                        cr: isMajor ? majorR : minorR,
                        cg: isMajor ? majorG : minorG,
                        cb: isMajor ? majorB : minorB
                    )
                }
                cyVal += step
            }
            appendRect(x0: r - 1.0, y0: r, x1: r, y1: vh, cr: borderR, cg: borderG, cb: borderB)
            leftSolidSlice.count = uiVertices.count - leftSolidSlice.start

            // 4. Left ruler vertical (-90 deg) digit labels (reads bottom-to-top, matching CoreText)
            if activeAtlasTex != nil {
                leftGlyphSlice.start = uiVertices.count
                cyVal = startMajorY
                while cyVal <= endMajorY {
                    let sy = (originY + cyVal * z).rounded() + 0.5
                    if sy >= r - 1.0 && sy <= vh + 48.0 {
                        formatIntAscii(Int(cyVal.rounded()))
                        let baselineX = 9.5
                        var cursorY = sy - 2.5
                        for byte in labelAsciiScratch {
                            guard let gi = Self.glyphIndex(forAscii: byte) else { continue }
                            let g = verticalGlyphs[gi]
                            let vx0 = snapPt(baselineX - g.anchorOffsetX)
                            let vy0 = snapPt(cursorY - g.anchorOffsetY)
                            appendRect(
                                x0: vx0,
                                y0: vy0,
                                x1: vx0 + g.widthPts,
                                y1: vy0 + g.heightPts,
                                u0: g.u0, v0: g.v0, u1: g.u1, v1: g.v1,
                                cr: 1.0, cg: 1.0, cb: 1.0, ca: 1.0
                            )
                            cursorY -= g.advancePts
                        }
                    }
                    cyVal += step
                }
                leftGlyphSlice.count = uiVertices.count - leftGlyphSlice.start
            }

            // 5. Top-left 18x18 corner box + "px" badge
            cornerSolidSlice.start = uiVertices.count
            appendRect(x0: 0.0, y0: 0.0, x1: r, y1: r, cr: bgR, cg: bgG, cb: bgB)
            appendRect(x0: r - 1.0, y0: 0.0, x1: r, y1: r, cr: borderR, cg: borderG, cb: borderB)
            appendRect(x0: 0.0, y0: r - 1.0, x1: r, y1: r, cr: borderR, cg: borderG, cb: borderB)
            cornerSolidSlice.count = uiVertices.count - cornerSolidSlice.start

            if activeAtlasTex != nil {
                cornerGlyphSlice.start = uiVertices.count
                let g = cornerPxGlyph
                let vx0 = snapPt(3.5 - g.anchorOffsetX)
                let vy0 = snapPt(11.5 - g.anchorOffsetY)
                appendRect(
                    x0: vx0,
                    y0: vy0,
                    x1: vx0 + g.widthPts,
                    y1: vy0 + g.heightPts,
                    u0: g.u0, v0: g.v0, u1: g.u1, v1: g.v1,
                    cr: 1.0, cg: 1.0, cb: 1.0, ca: 1.0
                )
                cornerGlyphSlice.count = uiVertices.count - cornerGlyphSlice.start
            }
        }

        // Upload batched UI vertices once into triple-buffered MTLBuffer (no 4KB setVertexBytes limit).
        var uiVertexBuf: MTLBuffer?
        if !uiVertices.isEmpty {
            let byteCount = uiVertices.count * MemoryLayout<MetalUiVertex>.stride
            if let buf = ensureUiVertexBuffer(byteCount: byteCount) {
                uiVertices.withUnsafeBytes { raw in
                    if let base = raw.baseAddress {
                        memcpy(buf.contents(), base, byteCount)
                    }
                }
                uiVertexBuf = buf
            }
        }

        let canvasWInt = max(1, renderer.canvasWidth)
        let canvasHInt = max(1, renderer.canvasHeight)
        let effectiveScale = Double(z) * Double(safeScale)
        let filterTier = CanvasSurfaceRenderer.resolveFilterTier(
            mode: renderer.canvasFilterMode,
            effectiveScale: effectiveScale,
            canvasWidth: canvasWInt,
            canvasHeight: canvasHInt,
            rotationDeg: renderer.rotationDeg
        )

        if scissorW > 0, scissorH > 0,
           filterTier == .trilinear,
           mipmapsDirty,
           let tex = texture,
           tex.mipmapLevelCount > 1,
           let blit = cmdBuf.makeBlitCommandEncoder() {
            blit.generateMipmaps(for: tex)
            blit.endEncoding()
            mipmapsDirty = false
        }

        let passDesc = MTLRenderPassDescriptor()
        passDesc.colorAttachments[0].texture = targetTexture
        passDesc.colorAttachments[0].loadAction = .clear
        passDesc.colorAttachments[0].storeAction = .store
        passDesc.colorAttachments[0].clearColor = clearColor

        guard let encoder = cmdBuf.makeRenderCommandEncoder(descriptor: passDesc) else {
            return false
        }

        // 1. Paintable viewport: ambient drop shadow + canvas texture + 1px border (0-frame phase tearing)
        if scissorW > 0, scissorH > 0, let tex = texture {
            encoder.setScissorRect(MTLScissorRect(
                x: scissorX,
                y: scissorY,
                width: scissorW,
                height: scissorH
            ))

            let blurPts = 24.0
            let checkerTile = max(4.0, (12.0 / z).rounded(.up))
            var uniforms = MetalCanvasUniforms(
                canvasWidth: Float(cw),
                canvasHeight: Float(ch),
                checkerTile: Float(checkerTile),
                shadowAlpha: renderer.isDark ? 0.52 : 0.22,
                halfViewW: Float(halfViewW),
                halfViewH: Float(halfViewH),
                blurPts: Float(blurPts),
                gridZoom: renderer.pixelGridVisible && z >= 4.0 ? Float(z) : 0.0
            )

            // 1a. Ambient drop shadow quad behind paper edge
            let shHalfW = halfViewW + blurPts
            let shHalfH = halfViewH + blurPts
            let shadowOffsetY = 6.0
            let shadowCorners: [(Double, Double)] = [
                (-shHalfW, -shHalfH),
                (shHalfW, -shHalfH),
                (-shHalfW, shHalfH),
                (shHalfW, shHalfH),
            ]
            var shadowVerts: [MetalCanvasVertex] = shadowCorners.map { ox, oy in
                let vx = centerX + (ox * cosR - oy * sinR)
                let vy = centerY + shadowOffsetY + (ox * sinR + oy * cosR)
                let (nx, ny) = toNdc(vx, vy)
                return MetalCanvasVertex(ndcX: nx, ndcY: ny, u: Float(ox), v: Float(oy))
            }
            encoder.setRenderPipelineState(shadowPipeline)
            encoder.setVertexBytes(&shadowVerts, length: MemoryLayout<MetalCanvasVertex>.stride * 4, index: 0)
            encoder.setFragmentBytes(&uniforms, length: MemoryLayout<MetalCanvasUniforms>.stride, index: 0)
            encoder.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)

            // 1b. Canvas quad (checkerboard + premultiplied BGRA8 MTLTexture)
            let canvasCorners: [(Double, Double, Float, Float)] = [
                (-halfViewW, -halfViewH, 0.0, 0.0),
                (halfViewW, -halfViewH, 1.0, 0.0),
                (-halfViewW, halfViewH, 0.0, 1.0),
                (halfViewW, halfViewH, 1.0, 1.0),
            ]
            var canvasVerts: [MetalCanvasVertex] = canvasCorners.map { ox, oy, u, v in
                let vx = centerX + (ox * cosR - oy * sinR)
                let vy = centerY + (ox * sinR + oy * cosR)
                let (nx, ny) = toNdc(vx, vy)
                return MetalCanvasVertex(ndcX: nx, ndcY: ny, u: u, v: v)
            }
            encoder.setRenderPipelineState(canvasPipeline)
            encoder.setVertexBytes(&canvasVerts, length: MemoryLayout<MetalCanvasVertex>.stride * 4, index: 0)
            encoder.setFragmentTexture(tex, index: 0)
            let canvasSampler: MTLSamplerState
            switch filterTier {
            case .nearest:
                canvasSampler = nearestSampler
            case .bilinear:
                canvasSampler = linearSampler
            case .trilinear:
                canvasSampler = trilinearSampler
            }
            encoder.setFragmentSamplerState(canvasSampler, index: 0)
            encoder.setFragmentBytes(&uniforms, length: MemoryLayout<MetalCanvasUniforms>.stride, index: 0)
            encoder.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)

            // 1c. 1px Canvas Frame Border inside same paintRect scissor
            if let buf = uiVertexBuf, borderSlice.count > 0 {
                encoder.setRenderPipelineState(solidPipeline)
                encoder.setVertexBuffer(buf, offset: 0, index: 0)
                encoder.drawPrimitives(
                    type: .triangle,
                    vertexStart: borderSlice.start,
                    vertexCount: borderSlice.count
                )
            }

            // 1d. Selection tint and marching ants share this frame's exact
            // paper transform, clipping and presentation (including snapshots).
            if let buffer = selectionBuffer {
                var selection = MetalSelectionUniforms(
                    halfCanvas: SIMD2(Float(cw * 0.5), Float(ch * 0.5)),
                    center: SIMD2(Float(centerX), Float(centerY)),
                    ndcScale: SIMD2(Float(2.0 / vw), Float(-2.0 / vh)),
                    rotation: SIMD2(Float(cosR), Float(sinR)),
                    zoom: Float(z),
                    mirrorX: renderer.mirrorPreview ? -1 : 1,
                    pixel: 1 / Float(safeScale),
                    phase: Float(renderer.marchingPhase),
                    fillAlpha: Float(renderer.overlay?.selection_fill_alpha ?? 0),
                    fillCount: UInt32(selectionFillCount)
                )
                let bytes = MemoryLayout<MetalSelectionUniforms>.stride
                encoder.setRenderPipelineState(selectionPipeline)
                encoder.setVertexBuffer(buffer, offset: 0, index: 0)
                encoder.setVertexBytes(&selection, length: bytes, index: 1)
                encoder.setFragmentBytes(&selection, length: bytes, index: 1)
                encoder.drawPrimitives(
                    type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: selectionCount
                )
            }
        }

        // 2. Single-pass GPU Rulers & "px" corner badge
        if showRulers, let buf = uiVertexBuf {
            encoder.setVertexBuffer(buf, offset: 0, index: 0)

            let topW = max(0, drawableW - rulerPxX)
            if topW > 0, rulerPxY > 0 {
                encoder.setScissorRect(MTLScissorRect(
                    x: rulerPxX,
                    y: 0,
                    width: topW,
                    height: rulerPxY
                ))
                if topSolidSlice.count > 0 {
                    encoder.setRenderPipelineState(solidPipeline)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: topSolidSlice.start,
                        vertexCount: topSolidSlice.count
                    )
                }
                if topGlyphSlice.count > 0, let atlas = activeAtlasTex {
                    encoder.setRenderPipelineState(glyphPipeline)
                    encoder.setFragmentTexture(atlas, index: 0)
                    encoder.setFragmentSamplerState(linearSampler, index: 0)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: topGlyphSlice.start,
                        vertexCount: topGlyphSlice.count
                    )
                }
            }

            let leftH = max(0, drawableH - rulerPxY)
            if rulerPxX > 0, leftH > 0 {
                encoder.setScissorRect(MTLScissorRect(
                    x: 0,
                    y: rulerPxY,
                    width: rulerPxX,
                    height: leftH
                ))
                if leftSolidSlice.count > 0 {
                    encoder.setRenderPipelineState(solidPipeline)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: leftSolidSlice.start,
                        vertexCount: leftSolidSlice.count
                    )
                }
                if leftGlyphSlice.count > 0, let atlas = activeAtlasTex {
                    encoder.setRenderPipelineState(glyphPipeline)
                    encoder.setFragmentTexture(atlas, index: 0)
                    encoder.setFragmentSamplerState(linearSampler, index: 0)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: leftGlyphSlice.start,
                        vertexCount: leftGlyphSlice.count
                    )
                }
            }

            if rulerPxX > 0, rulerPxY > 0 {
                encoder.setScissorRect(MTLScissorRect(
                    x: 0,
                    y: 0,
                    width: rulerPxX,
                    height: rulerPxY
                ))
                if cornerSolidSlice.count > 0 {
                    encoder.setRenderPipelineState(solidPipeline)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: cornerSolidSlice.start,
                        vertexCount: cornerSolidSlice.count
                    )
                }
                if cornerGlyphSlice.count > 0, let atlas = activeAtlasTex {
                    encoder.setRenderPipelineState(glyphPipeline)
                    encoder.setFragmentTexture(atlas, index: 0)
                    encoder.setFragmentSamplerState(linearSampler, index: 0)
                    encoder.drawPrimitives(
                        type: .triangle,
                        vertexStart: cornerGlyphSlice.start,
                        vertexCount: cornerGlyphSlice.count
                    )
                }
            }
        }

        encoder.endEncoding()
        return true
    }

    @discardableResult
    func render(
        to metalLayer: CAMetalLayer,
        viewSize: CGSize,
        scale: CGFloat,
        renderer: CanvasSurfaceRenderer
    ) -> Bool {
        let vw = Double(viewSize.width)
        let vh = Double(viewSize.height)
        guard vw >= 1.0, vh >= 1.0 else { return false }

        let safeScale = max(1.0, scale)
        let drawableW = max(1, Int((vw * Double(safeScale)).rounded()))
        let drawableH = max(1, Int((vh * Double(safeScale)).rounded()))
        if metalLayer.device !== device {
            metalLayer.device = device
        }
        if metalLayer.contentsScale != safeScale {
            metalLayer.contentsScale = safeScale
        }
        let desiredDrawableSize = CGSize(width: drawableW, height: drawableH)
        if metalLayer.drawableSize != desiredDrawableSize {
            metalLayer.drawableSize = desiredDrawableSize
        }

        guard let drawable = metalLayer.nextDrawable(),
              let cmdBuf = commandQueue.makeCommandBuffer() else {
            return false
        }
        guard encodeRenderPass(
            into: cmdBuf,
            targetTexture: drawable.texture,
            viewSize: viewSize,
            scale: safeScale,
            renderer: renderer
        ) else {
            return false
        }
        cmdBuf.present(drawable)
        cmdBuf.commit()
        selectionNeedsClear = false
        return true
    }

    /// Offscreen snapshot path (used only when AppKit `cacheDisplay` / printing draws offscreen,
    /// since `CAMetalLayer` drawables are composited by WindowServer and omitted by `cacheDisplay`).
    func renderOffscreenCGImage(
        viewSize: CGSize,
        scale: CGFloat,
        renderer: CanvasSurfaceRenderer
    ) -> CGImage? {
        let vw = Double(viewSize.width)
        let vh = Double(viewSize.height)
        guard vw >= 1.0, vh >= 1.0 else { return nil }
        let safeScale = max(1.0, scale)
        let w = max(1, Int((vw * Double(safeScale)).rounded()))
        let h = max(1, Int((vh * Double(safeScale)).rounded()))

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        #if os(macOS)
        desc.storageMode = device.hasUnifiedMemory ? .shared : .managed
        #else
        desc.storageMode = .shared
        #endif
        guard let targetTex = device.makeTexture(descriptor: desc),
              let cmdBuf = commandQueue.makeCommandBuffer(),
              encodeRenderPass(
                into: cmdBuf,
                targetTexture: targetTex,
                viewSize: viewSize,
                scale: safeScale,
                renderer: renderer
              ) else {
            return nil
        }
        #if os(macOS)
        if targetTex.storageMode == .managed, let blit = cmdBuf.makeBlitCommandEncoder() {
            blit.synchronize(resource: targetTex)
            blit.endEncoding()
        }
        #endif
        cmdBuf.commit()
        cmdBuf.waitUntilCompleted()

        let bytesPerRow = w * 4
        var data = Data(count: bytesPerRow * h)
        data.withUnsafeMutableBytes { raw in
            guard let base = raw.baseAddress else { return }
            targetTex.getBytes(
                base,
                bytesPerRow: bytesPerRow,
                from: MTLRegionMake2D(0, 0, w, h),
                mipmapLevel: 0
            )
        }
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        )
        return CGImage(
            width: w,
            height: h,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: bytesPerRow,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: false,
            intent: .defaultIntent
        )
    }
}

// MARK: - Metal Canvas Layer with Offscreen `render(in:)` Snapshot Support

private final class CanvasMetalLayer: CAMetalLayer {
    nonisolated(unsafe) weak var renderer: CanvasSurfaceRenderer?

    override func render(in ctx: CGContext) {
        let rect = bounds
        let scale = max(1.0, contentsScale)
        let isTopLeftOrigin = contentsAreFlipped()
        let targetRenderer = renderer
        nonisolated(unsafe) let targetCtx = ctx
        MainActor.assumeIsolated {
            guard let targetRenderer,
                  let img = targetRenderer.metalBackend?.renderOffscreenCGImage(
                      viewSize: rect.size,
                      scale: scale,
                      renderer: targetRenderer
                  ) else {
                return
            }
            if isTopLeftOrigin {
                targetCtx.saveGState()
                targetCtx.translateBy(x: 0, y: rect.height)
                targetCtx.scaleBy(x: 1.0, y: -1.0)
                targetCtx.draw(img, in: rect)
                targetCtx.restoreGState()
            } else {
                targetCtx.draw(img, in: rect)
            }
        }
    }
}

// MARK: - Narrow 18px Pixel Ruler Strip CALayer (Top + Left Strips, ~0.4 MB vs 25.6 MB Fullscreen)

private final class CanvasRulerStripLayer: CALayer {
    enum Strip {
        case top
        case left
    }

    let strip: Strip
    nonisolated(unsafe) weak var renderer: CanvasSurfaceRenderer?
    nonisolated(unsafe) var fullViewSize: CGSize = .zero

    init(strip: Strip) {
        self.strip = strip
        super.init()
    }

    override init(layer: Any) {
        if let other = layer as? CanvasRulerStripLayer {
            self.strip = other.strip
            self.renderer = other.renderer
            self.fullViewSize = other.fullViewSize
        } else {
            self.strip = .top
        }
        super.init(layer: layer)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func draw(in ctx: CGContext) {
        let localSize = bounds.size
        let capturedViewSize = fullViewSize
        let fallbackSize = superlayer?.bounds.size ?? localSize
        let viewSize = (capturedViewSize.width >= 1.0 && capturedViewSize.height >= 1.0)
            ? capturedViewSize
            : fallbackSize
        let isTopLeftOrigin = contentsAreFlipped()
        let targetRenderer = renderer
        let stripKind = strip
        nonisolated(unsafe) let targetCtx = ctx
        MainActor.assumeIsolated {
            guard let targetRenderer else { return }
            if !isTopLeftOrigin {
                // Guarantee top-left-origin (y-down) coordinates even if rendered in a non-flipped layer tree.
                targetCtx.saveGState()
                targetCtx.translateBy(x: 0, y: localSize.height)
                targetCtx.scaleBy(x: 1.0, y: -1.0)
            }
            switch stripKind {
            case .top:
                targetRenderer.drawTopPixelRuler(in: targetCtx, viewSize: viewSize)
            case .left:
                targetRenderer.drawLeftPixelRuler(in: targetCtx, viewSize: viewSize)
            }
            if !isTopLeftOrigin {
                targetCtx.restoreGState()
            }
        }
    }
}

// MARK: - Lightweight GPU Canvas Border (`CAShapeLayer`, Zero Backing Bitmap)

@MainActor
private final class CanvasBorderLayerController {
    private struct BorderKey: Equatable {
        let widthQ: Int
        let heightQ: Int
        let canvasWidth: Int
        let canvasHeight: Int
        let zoomBits: UInt64
        let panXBits: UInt64
        let panYBits: UInt64
        let rotationBits: UInt64
        let isDark: Bool
        let paperBorder: UInt32
    }

    // Clipping container aligned strictly to `paintRect` (x >= 18, y >= 18) so the canvas frame
    // border never bleeds over the 18px studio rulers.
    let clipLayer = CALayer()
    let borderLayer = CAShapeLayer()
    private var lastKey: BorderKey?

    func attach(to rootLayer: CALayer, bounds: CGRect, scale: CGFloat) {
        // Keep `isGeometryFlipped = false` on every sublayer so macOS `isFlipped == true` rootLayer
        // is NEVER double-flipped back to bottom-left origin.
        clipLayer.isOpaque = false
        clipLayer.backgroundColor = nil
        clipLayer.masksToBounds = true
        clipLayer.isGeometryFlipped = false
        clipLayer.zPosition = 0.5

        borderLayer.fillColor = nil
        borderLayer.lineWidth = 1.0
        borderLayer.isOpaque = false
        borderLayer.backgroundColor = nil
        borderLayer.isGeometryFlipped = false
        borderLayer.bounds = .zero
        borderLayer.position = .zero

        clipLayer.addSublayer(borderLayer)
        rootLayer.addSublayer(clipLayer)
        updateLayout(bounds: bounds, scale: scale)
    }

    func updateLayout(bounds: CGRect, scale: CGFloat) {
        let r = CanvasSurfaceRenderer.rulerThickness
        clipLayer.frame = CGRect(
            x: r,
            y: r,
            width: max(0.0, bounds.width - r),
            height: max(0.0, bounds.height - r)
        )
        clipLayer.contentsScale = scale
        borderLayer.contentsScale = scale
    }

    func sync(renderer: CanvasSurfaceRenderer, viewSize: CGSize) {
        let key = BorderKey(
            widthQ: Int((viewSize.width * 2.0).rounded()),
            heightQ: Int((viewSize.height * 2.0).rounded()),
            canvasWidth: renderer.canvasWidth,
            canvasHeight: renderer.canvasHeight,
            zoomBits: renderer.zoom.bitPattern,
            panXBits: renderer.panX.bitPattern,
            panYBits: renderer.panY.bitPattern,
            rotationBits: renderer.rotationDeg.bitPattern,
            isDark: renderer.isDark,
            paperBorder: renderer.chrome.paperBorder
        )
        guard key != lastKey else { return }
        lastKey = key

        let r = CanvasSurfaceRenderer.rulerThickness
        let cw = CGFloat(max(1, renderer.canvasWidth))
        let ch = CGFloat(max(1, renderer.canvasHeight))
        let p0 = renderer.canvasToView(CGPoint(x: 0, y: 0), viewSize: viewSize)
        let p1 = renderer.canvasToView(CGPoint(x: cw, y: 0), viewSize: viewSize)
        let p2 = renderer.canvasToView(CGPoint(x: cw, y: ch), viewSize: viewSize)
        let p3 = renderer.canvasToView(CGPoint(x: 0, y: ch), viewSize: viewSize)

        let path = CGMutablePath()
        path.move(to: CGPoint(x: p0.x - r, y: p0.y - r))
        path.addLine(to: CGPoint(x: p1.x - r, y: p1.y - r))
        path.addLine(to: CGPoint(x: p2.x - r, y: p2.y - r))
        path.addLine(to: CGPoint(x: p3.x - r, y: p3.y - r))
        path.closeSubpath()

        let border = renderer.chrome.paperBorder
        let strokeColor = CGColor(
            red: CGFloat((border >> 16) & 0xFF) / 255.0,
            green: CGFloat((border >> 8) & 0xFF) / 255.0,
            blue: CGFloat(border & 0xFF) / 255.0,
            alpha: 1.0
        )

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        borderLayer.path = path
        borderLayer.strokeColor = strokeColor
        CATransaction.commit()
    }
}

// MARK: - Transparent Vector Overlay CALayer (Sits Above Ruler Layer, Zero Rulers / Zero Cursor / Zero Border)

private final class CanvasOverlayLayer: CALayer {
    nonisolated(unsafe) weak var renderer: CanvasSurfaceRenderer?

    override func draw(in ctx: CGContext) {
        let size = bounds.size
        let isTopLeftOrigin = contentsAreFlipped()
        let targetRenderer = renderer
        nonisolated(unsafe) let targetCtx = ctx
        MainActor.assumeIsolated {
            guard let targetRenderer else { return }
            if isTopLeftOrigin {
                targetRenderer.drawVectorOverlays(in: targetCtx, viewSize: size, includeCanvasBorder: false)
            } else {
                // Guarantee top-left-origin (y-down) coordinates even if rendered in a non-flipped layer tree.
                targetCtx.saveGState()
                targetCtx.translateBy(x: 0, y: size.height)
                targetCtx.scaleBy(x: 1.0, y: -1.0)
                targetRenderer.drawVectorOverlays(in: targetCtx, viewSize: size, includeCanvasBorder: false)
                targetCtx.restoreGState()
            }
        }
    }
}

// MARK: - Lightweight GPU Cursor (`CAShapeLayer`) & Ruler Hover Hairline Controller

@MainActor
private final class CanvasCursorLayerController {
    private struct ShapeKey: Equatable {
        let mode: UInt8 // 0 = hidden, 1 = brush ring, 2 = crosshair
        let radiusQ: Int
        let hasTick: Bool
        let tickAngleDegQ: Int // quantized to 1° in [0, 360)
        let hoverZQ: Int       // quantized to 0.05 in [0, 20]
    }

    // Clipping container aligned strictly to `paintRect` (x >= 18, y >= 18) so large brush circles
    // never bleed over the 18px studio rulers.
    let clipLayer = CALayer()
    // Outer dark stroke CAShapeLayer; positioned in O(1) GPU coordinates on hover/drag.
    let cursorLayer = CAShapeLayer()
    private let innerLayer = CAShapeLayer()
    private let dotLayer = CAShapeLayer()

    // 1px GPU hairline indicators on top & left rulers (zero CoreGraphics / CoreText redraws).
    let rulerIndicatorXLayer = CALayer()
    let rulerIndicatorYLayer = CALayer()

    private var lastShapeKey = ShapeKey(mode: 0, radiusQ: 0, hasTick: false, tickAngleDegQ: 0, hoverZQ: 0)
    private var lastCursorVisible: Bool = false
    private var lastCursorPos = CGPoint(x: -10000, y: -10000)
    private var lastIndicatorXVisible: Bool = false
    private var lastIndicatorX: CGFloat = -10000
    private var lastIndicatorYVisible: Bool = false
    private var lastIndicatorY: CGFloat = -10000
    private var lastIndicatorDark: Bool?

    func attach(to rootLayer: CALayer, bounds: CGRect, scale: CGFloat) {
        let r = CanvasSurfaceRenderer.rulerThickness

        // Keep `isGeometryFlipped = false` on every sublayer so macOS `isFlipped == true` rootLayer
        // is NEVER double-flipped back to bottom-left origin.
        clipLayer.isOpaque = false
        clipLayer.backgroundColor = nil
        clipLayer.masksToBounds = true
        clipLayer.isGeometryFlipped = false
        clipLayer.zPosition = 3

        cursorLayer.fillColor = nil
        cursorLayer.isOpaque = false
        cursorLayer.backgroundColor = nil
        cursorLayer.isGeometryFlipped = false
        cursorLayer.bounds = .zero
        cursorLayer.isHidden = true

        innerLayer.fillColor = nil
        innerLayer.isOpaque = false
        innerLayer.backgroundColor = nil
        innerLayer.isGeometryFlipped = false
        innerLayer.bounds = .zero
        innerLayer.position = .zero

        dotLayer.strokeColor = nil
        dotLayer.fillColor = CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
        dotLayer.path = CGPath(ellipseIn: CGRect(x: -1.25, y: -1.25, width: 2.5, height: 2.5), transform: nil)
        dotLayer.isOpaque = false
        dotLayer.backgroundColor = nil
        dotLayer.isGeometryFlipped = false
        dotLayer.bounds = .zero
        dotLayer.position = .zero
        dotLayer.isHidden = true

        cursorLayer.addSublayer(innerLayer)
        cursorLayer.addSublayer(dotLayer)
        clipLayer.addSublayer(cursorLayer)
        rootLayer.addSublayer(clipLayer)

        rulerIndicatorXLayer.isOpaque = false
        rulerIndicatorXLayer.isGeometryFlipped = false
        rulerIndicatorXLayer.zPosition = 3
        rulerIndicatorXLayer.bounds = CGRect(x: 0, y: 0, width: 1.0, height: r)
        rulerIndicatorXLayer.isHidden = true
        rootLayer.addSublayer(rulerIndicatorXLayer)

        rulerIndicatorYLayer.isOpaque = false
        rulerIndicatorYLayer.isGeometryFlipped = false
        rulerIndicatorYLayer.zPosition = 3
        rulerIndicatorYLayer.bounds = CGRect(x: 0, y: 0, width: r, height: 1.0)
        rulerIndicatorYLayer.isHidden = true
        rootLayer.addSublayer(rulerIndicatorYLayer)

        updateLayout(bounds: bounds, scale: scale)
    }

    /// Updates clipping bounds and `contentsScale`. Call inside the caller's disabled-action `CATransaction`.
    func updateLayout(bounds: CGRect, scale: CGFloat) {
        let r = CanvasSurfaceRenderer.rulerThickness
        clipLayer.frame = CGRect(
            x: r,
            y: r,
            width: max(0.0, bounds.width - r),
            height: max(0.0, bounds.height - r)
        )
        clipLayer.contentsScale = scale
        cursorLayer.contentsScale = scale
        innerLayer.contentsScale = scale
        dotLayer.contentsScale = scale
        rulerIndicatorXLayer.contentsScale = scale
        rulerIndicatorYLayer.contentsScale = scale
    }

    /// O(1) GPU update for brush/crosshair cursor and ruler hover hairlines.
    /// Rebuilds `CGPath` ONLY when radius or cursor mode changes; skips `CATransaction` entirely when unchanged.
    func sync(renderer: CanvasSurfaceRenderer, viewSize: CGSize) {
        let r = CanvasSurfaceRenderer.rulerThickness
        let indicatorPt: CGPoint? = renderer.hoverViewPoint ?? renderer.overlay.flatMap { ov in
            ov.cursor.resizing == true
                ? renderer.canvasToView(CGPoint(x: ov.cursor.x, y: ov.cursor.y), viewSize: viewSize)
                : nil
        }

        var wantCursorVisible = false
        var wantMode: UInt8 = 0
        var wantRadiusQ = 0
        var wantHasTick = false
        var wantTickAngleDegQ = 0
        var wantHoverZQ = 0
        var wantCursorPos = lastCursorPos

        if !renderer.suppressCursorOverlay, let ov = renderer.overlay {
            let kind = ov.cursor_kind ?? ov.cursor.kind ?? "brush"
            if kind == "brush" || kind == "crosshair" || kind == "eyedropper" || kind == "bucket" || kind == "wand" {
                let center: CGPoint?
                if ov.cursor.resizing == true {
                    center = renderer.canvasToView(
                        CGPoint(x: ov.cursor.x, y: ov.cursor.y),
                        viewSize: viewSize
                    )
                } else if let hoverPt = renderer.hoverViewPoint {
                    center = hoverPt
                } else {
                    center = nil
                }
                if let c = center {
                    wantCursorVisible = true
                    wantCursorPos = CGPoint(x: c.x - r, y: c.y - r)
                    if kind == "brush" {
                        wantMode = 1
                        let effDiam = effectiveBrushCursorDiameter(base: ov.cursor.diameter)
                        let screenDiam = (effDiam.isFinite && effDiam > 0.0)
                            ? (effDiam * renderer.zoom)
                            : 1.0
                        let radius = max(0.5, CGFloat(screenDiam * 0.5))
                        wantRadiusQ = Int((radius * 4.0).rounded())

                        if ov.cursor.hover_preview_enabled != false {
                            let rawHoverZ = ov.cursor.hover_z ?? 0.0
                            if rawHoverZ.isFinite && rawHoverZ > 0.001 {
                                let clampedZ = min(max(rawHoverZ, 0.0), 1.0)
                                wantHoverZQ = min(20, max(1, Int((clampedZ * 20.0).rounded())))
                            }

                            let rawRoll = ov.cursor.barrel_rotation_deg ?? 0.0
                            let rollDeg = rawRoll.isFinite ? rawRoll : 0.0
                            let hasRoll = abs(rollDeg) > 0.5

                            let tx = ov.cursor.tilt_x ?? 0.0
                            let ty = ov.cursor.tilt_y ?? 0.0
                            let tiltMag = (tx.isFinite && ty.isFinite) ? hypot(tx, ty) : 0.0
                            let altTilted = ov.cursor.altitude_deg.map { $0.isFinite && $0 < 88.0 } ?? false
                            let hasTilt = tiltMag > 0.05 || altTilted

                            if hasRoll || hasTilt {
                                let baseAngleDeg: Double
                                if hasRoll {
                                    baseAngleDeg = rollDeg
                                } else if let az = ov.cursor.azimuth_deg, az.isFinite, abs(az) > 1e-4 {
                                    baseAngleDeg = az
                                } else if tiltMag > 0.05 {
                                    baseAngleDeg = atan2(ty, tx) * 180.0 / .pi
                                } else {
                                    baseAngleDeg = rollDeg
                                }
                                let viewRot = renderer.rotationDeg.isFinite ? renderer.rotationDeg : 0.0
                                let combined = baseAngleDeg + viewRot
                                if combined.isFinite {
                                    let norm = ((combined.truncatingRemainder(dividingBy: 360.0)) + 360.0)
                                        .truncatingRemainder(dividingBy: 360.0)
                                    wantHasTick = true
                                    wantTickAngleDegQ = Int(norm.rounded()) % 360
                                }
                            }
                        }
                    } else {
                        wantMode = 2
                        wantRadiusQ = 0
                    }
                }
            }
        }
        let wantShapeKey = ShapeKey(
            mode: wantMode,
            radiusQ: wantRadiusQ,
            hasTick: wantHasTick,
            tickAngleDegQ: wantTickAngleDegQ,
            hoverZQ: wantHoverZQ
        )

        let wantIndXVisible: Bool
        let wantIndX: CGFloat
        let wantIndYVisible: Bool
        let wantIndY: CGFloat
        if renderer.showRulers, let pt = indicatorPt, viewSize.width > r, viewSize.height > r {
            if pt.x >= r && pt.x <= viewSize.width {
                wantIndXVisible = true
                wantIndX = pt.x.rounded() + 0.5
            } else {
                wantIndXVisible = false
                wantIndX = lastIndicatorX
            }
            if pt.y >= r && pt.y <= viewSize.height {
                wantIndYVisible = true
                wantIndY = pt.y.rounded() + 0.5
            } else {
                wantIndYVisible = false
                wantIndY = lastIndicatorY
            }
        } else {
            wantIndXVisible = false
            wantIndX = lastIndicatorX
            wantIndYVisible = false
            wantIndY = lastIndicatorY
        }

        let shapeChanged = wantCursorVisible && (wantShapeKey != lastShapeKey)
        let cursorVisChanged = (wantCursorVisible != lastCursorVisible)
        let cursorPosChanged = wantCursorVisible
            && (abs(wantCursorPos.x - lastCursorPos.x) > 0.01 || abs(wantCursorPos.y - lastCursorPos.y) > 0.01)
        let indXVisChanged = (wantIndXVisible != lastIndicatorXVisible)
        let indXPosChanged = wantIndXVisible && (abs(wantIndX - lastIndicatorX) > 0.01)
        let indYVisChanged = (wantIndYVisible != lastIndicatorYVisible)
        let indYPosChanged = wantIndYVisible && (abs(wantIndY - lastIndicatorY) > 0.01)
        let indColorChanged = (lastIndicatorDark != renderer.isDark)

        guard shapeChanged
            || cursorVisChanged
            || cursorPosChanged
            || indXVisChanged
            || indXPosChanged
            || indYVisChanged
            || indYPosChanged
            || indColorChanged
        else {
            return
        }

        CATransaction.begin()
        CATransaction.setDisableActions(true)

        if shapeChanged {
            let pathChanged = (wantShapeKey.mode != lastShapeKey.mode)
                || (wantShapeKey.radiusQ != lastShapeKey.radiusQ)
                || (wantShapeKey.hasTick != lastShapeKey.hasTick)
                || (wantShapeKey.tickAngleDegQ != lastShapeKey.tickAngleDegQ)
            let opacityChanged = (wantShapeKey.hoverZQ != lastShapeKey.hoverZQ)
                || (wantShapeKey.mode != lastShapeKey.mode)

            if pathChanged {
                if wantMode == 1 {
                    let radius = max(0.5, CGFloat(wantRadiusQ) * 0.25)
                    let outerRadius = radius + 1.0
                    let innerRadius = max(radius - 1.0, 0.0)
                    let whiteRings = CGMutablePath()
                    whiteRings.addEllipse(in: CGRect(
                        x: -outerRadius,
                        y: -outerRadius,
                        width: outerRadius * 2.0,
                        height: outerRadius * 2.0
                    ))
                    if innerRadius > 0.0 {
                        whiteRings.addEllipse(in: CGRect(
                            x: -innerRadius,
                            y: -innerRadius,
                            width: innerRadius * 2.0,
                            height: innerRadius * 2.0
                        ))
                        dotLayer.isHidden = true
                    } else {
                        dotLayer.fillColor = CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                        dotLayer.path = CGPath(rect: CGRect(x: -0.5, y: -0.5, width: 1.0, height: 1.0), transform: nil)
                        dotLayer.isHidden = false
                    }

                    let blackRing = CGMutablePath()
                    blackRing.addEllipse(in: CGRect(
                        x: -radius,
                        y: -radius,
                        width: radius * 2.0,
                        height: radius * 2.0
                    ))

                    if wantShapeKey.hasTick {
                        let rad = CGFloat(wantShapeKey.tickAngleDegQ) * .pi / 180.0
                        let ux = cos(rad)
                        let uy = sin(rad)
                        let nx = -uy
                        let ny = ux
                        let tickLen = min(6.0, max(3.5, radius * 0.22))
                        let r0 = radius
                        let r1 = radius + tickLen

                        // Subtle 1px black directional tick mark with crisp 1px white flanking outline.
                        blackRing.move(to: CGPoint(x: ux * r0, y: uy * r0))
                        blackRing.addLine(to: CGPoint(x: ux * r1, y: uy * r1))

                        let wr0 = r0 + 0.5
                        let wr1 = r1 + 0.8
                        let lp0 = CGPoint(x: ux * wr0 + nx, y: uy * wr0 + ny)
                        let lp1 = CGPoint(x: ux * wr1 + nx, y: uy * wr1 + ny)
                        let rp1 = CGPoint(x: ux * wr1 - nx, y: uy * wr1 - ny)
                        let rp0 = CGPoint(x: ux * wr0 - nx, y: uy * wr0 - ny)
                        whiteRings.move(to: lp0)
                        whiteRings.addLine(to: lp1)
                        whiteRings.addLine(to: rp1)
                        whiteRings.addLine(to: rp0)
                    }

                    cursorLayer.path = whiteRings
                    cursorLayer.strokeColor = CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                    cursorLayer.lineWidth = 1.0
                    innerLayer.path = blackRing
                    innerLayer.strokeColor = CGColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0)
                    innerLayer.lineWidth = 1.0
                } else if wantMode == 2 {
                    let gap: CGFloat = 3.0
                    let arm: CGFloat = 10.0
                    let cross = CGMutablePath()
                    cross.move(to: CGPoint(x: -arm, y: 0))
                    cross.addLine(to: CGPoint(x: -gap, y: 0))
                    cross.move(to: CGPoint(x: gap, y: 0))
                    cross.addLine(to: CGPoint(x: arm, y: 0))
                    cross.move(to: CGPoint(x: 0, y: -arm))
                    cross.addLine(to: CGPoint(x: 0, y: -gap))
                    cross.move(to: CGPoint(x: 0, y: gap))
                    cross.addLine(to: CGPoint(x: 0, y: arm))
                    cursorLayer.path = cross
                    cursorLayer.strokeColor = CGColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.78)
                    cursorLayer.lineWidth = 2.5
                    innerLayer.path = cross
                    innerLayer.strokeColor = CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
                    innerLayer.lineWidth = 1.1
                    dotLayer.fillColor = CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
                    dotLayer.path = CGPath(ellipseIn: CGRect(x: -1.25, y: -1.25, width: 2.5, height: 2.5), transform: nil)
                    dotLayer.isHidden = false
                }
            }

            if opacityChanged {
                if wantMode == 1 && wantShapeKey.hoverZQ > 0 {
                    let z = Float(wantShapeKey.hoverZQ) * 0.05
                    cursorLayer.opacity = max(0.45, 1.0 - z * 0.45)
                } else {
                    cursorLayer.opacity = 1.0
                }
            }

            lastShapeKey = wantShapeKey
        }

        if cursorVisChanged {
            cursorLayer.isHidden = !wantCursorVisible
            lastCursorVisible = wantCursorVisible
        }
        if cursorPosChanged {
            cursorLayer.position = wantCursorPos
            lastCursorPos = wantCursorPos
        }

        if indColorChanged {
            let color = renderer.isDark
                ? CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.94)
                : CGColor(red: 17.0 / 255.0, green: 17.0 / 255.0, blue: 21.0 / 255.0, alpha: 0.92)
            rulerIndicatorXLayer.backgroundColor = color
            rulerIndicatorYLayer.backgroundColor = color
            lastIndicatorDark = renderer.isDark
        }
        if indXVisChanged {
            rulerIndicatorXLayer.isHidden = !wantIndXVisible
            lastIndicatorXVisible = wantIndXVisible
        }
        if indXPosChanged {
            rulerIndicatorXLayer.position = CGPoint(x: wantIndX, y: r * 0.5)
            lastIndicatorX = wantIndX
        }
        if indYVisChanged {
            rulerIndicatorYLayer.isHidden = !wantIndYVisible
            lastIndicatorYVisible = wantIndYVisible
        }
        if indYPosChanged {
            rulerIndicatorYLayer.position = CGPoint(x: r * 0.5, y: wantIndY)
            lastIndicatorY = wantIndY
        }

        CATransaction.commit()
    }
}

// MARK: - Shared High-Refresh Canvas State, Metal Texture Sync & Vector Overlay Renderer

@MainActor
private final class CanvasSurfaceRenderer {
    struct RulerSignature: Equatable {
        let widthQ: Int
        let heightQ: Int
        let scaleQ: Int
        let zoomBits: UInt64
        let panXBits: UInt64
        let panYBits: UInt64
        let rotationBits: UInt64
        let canvasWidth: Int
        let canvasHeight: Int
        let showRulers: Bool
        let isDark: Bool
        let chrome: CanvasChrome
        let mirrorPreview: Bool
    }

    struct PropsChange {
        var viewportOrAppearanceChanged: Bool = false
        var revisionChanged: Bool = false
        var needsSync: Bool { viewportOrAppearanceChanged || revisionChanged }
    }

    struct OverlayRefreshResult {
        var overlayChanged: Bool = false
        var viewportChanged: Bool = false
    }

    struct ViewportFastSyncResult {
        var didRead: Bool = false
        var viewportChanged: Bool = false
        var overlayRevChanged: Bool = false
        var pixelRevChanged: Bool = false
    }

    struct PollSyncResult {
        var pixelsChanged: Bool = false
        var overlayChanged: Bool = false
        var viewportChanged: Bool = false
        var canvasPaletteChanged: Bool = false
        var rulerPaletteChanged: Bool = false
        var metalAntsTicked: Bool = false
        var overlayAntsTicked: Bool = false

        var needsMetal: Bool {
            pixelsChanged || viewportChanged || canvasPaletteChanged || rulerPaletteChanged || metalAntsTicked
        }
        var needsOverlay: Bool { overlayChanged || viewportChanged || canvasPaletteChanged || overlayAntsTicked }
        var needsRulerCheck: Bool { viewportChanged || rulerPaletteChanged || overlayChanged }
        var anyChanged: Bool { needsMetal || needsOverlay || needsRulerCheck }
    }

    static let rulerThickness: CGFloat = 18.0
    static let rulerThicknessDouble: Double = 18.0

    let metalBackend: MetalCanvasBackend? = MetalCanvasBackend()
    var hasMetalBackend: Bool { metalBackend != nil }

    // Reusable scratch buffer for localized dirty-rect BGRA8 Premul pulls (typically a few KB).
    private var dirtyBuffer: [UInt8] = []
    private var dirtyRegions = [UInt32](repeating: 0, count: 16 * 4)
    // Software fallback persistent BGRA8 Premul buffer (only allocated if Metal is unavailable).
    private var fallbackBuffer: PersistentPixelBuffer?
    private var jsonBuffer: [UInt8] = []
    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private let decoder = JSONDecoder()
    private struct RulerLabelCacheKey: Hashable {
        let text: String
        let chrome: CanvasChrome
        let isCorner: Bool
        let vertical: Bool
    }

    private struct CachedRulerLine {
        let line: CTLine
        let width: CGFloat
        let height: CGFloat
    }

    private let rulerFont: CTFont = CTFontCreateUIFontForLanguage(.userFixedPitch, 8.5, nil)
        ?? CTFontCreateWithName("Menlo" as CFString, 8.5, nil)
    private let cornerFont: CTFont = CTFontCreateUIFontForLanguage(.userFixedPitch, 8.0, nil)
        ?? CTFontCreateWithName("Menlo" as CFString, 8.0, nil)
    private var rulerLabelCache: [RulerLabelCacheKey: CachedRulerLine] = [:]

    var lastBridgeRevision: UInt64 = 0
    var lastPropRevision: Int64 = -1
    private var lastViewportRevision: UInt64 = 0
    private var lastPixelRevision: UInt64 = 0
    private var cropSource: CanvasOverlayPayload.CropReveal?
    private var cropImage: CGImage?
    private var lastOverlayRevision: UInt64 = 0
    private(set) var hasActiveOverlayFromBridge: Bool = false
    private(set) var isSprayingFromBridge: Bool = false
    private(set) var perfOverlayEnabled: Bool = false
    private(set) var hasAutoFitted: Bool = false
    private var lastAutoFitDocId: String = ""
    private var lastAutoFitWidth: Int = 0
    private var lastAutoFitHeight: Int = 0
    private var lastReportedViewportW: Double = -1.0
    private var lastReportedViewportH: Double = -1.0
    private var lastReportedViewportR: Double = -1.0

    var cachedImage: CGImage?
    var canvasWidth: Int = 1024
    var canvasHeight: Int = 1024
    var overlay: CanvasOverlayPayload?
    var marchingPhase: CGFloat = 0
    var hoverViewPoint: CGPoint?
    var suppressCursorOverlay: Bool = false
    var caretVisible: Bool = true

    var activeTool: String { overlay?.active_tool ?? "pen" }
    var cursorKind: String { overlay?.cursor_kind ?? overlay?.cursor.kind ?? "brush" }
    var textHoverCursor: String { overlay?.text_preview?.hover_cursor ?? "ibeam" }
    var hasSurface: Bool { metalBackend?.hasTexture ?? (cachedImage != nil) }
    private var hasOverlayAnts: Bool {
        !(overlay?.selection_polygons.isEmpty ?? true)
            || (overlay?.selection_preview?.shape == "lasso")
    }
    var hasMarchingAnts: Bool { metalBackend?.selectionNeedsFrame == true || hasOverlayAnts }

    var pixelGridVisible: Bool { showPixelGrid || (overlay?.view.pixel_grid_visible ?? false) }

    /// The Metal pass handles the border, grid and committed selection. Keep
    /// the full-size overlay backing store idle unless a vector tool needs it.
    var hasActiveVectorOverlay: Bool {
        guard let ov = overlay else { return false }
        if ov.perspective.visible { return true }
        if let sym = ov.symmetry, sym.visible, !(sym.lines?.isEmpty ?? true) { return true }
        if !ov.selection_polygons.isEmpty { return true }
        if ov.selection_preview != nil { return true }
        if ov.shape_preview != nil { return true }
        if ov.crop?.isEmpty == false { return true }
        if let ft = ov.free_transform, ft.active, ft.corners.count == 4 { return true }
        if let gz = ov.scene3d_gizmo, gz.active, gz.center.count >= 2 { return true }
        if let pp = ov.perspective_pen_preview, pp.anchor.count >= 2, pp.snapped.count >= 2 {
            return true
        }
        if ov.bucket_plaid_drag_preview != nil { return true }
        if !ov.curve_points.isEmpty || ov.curve_pen?.active == true { return true }
        if ov.vector_pen?.active == true { return true }
        if let th = ov.text_hover, th.bounds.count >= 4 || (th.corners?.count == 4) { return true }
        if let tp = ov.text_preview,
           tp.active,
           tp.bounds.count >= 4 || tp.corners?.count == 4 || tp.creating_box?.count == 4 {
            return true
        }
        return false
    }

    func isHoveringActiveTextBounds(viewSize: CGSize) -> Bool {
        guard let hoverPt = hoverViewPoint,
              let tp = overlay?.text_preview,
              tp.active,
              tp.bounds.count >= 4 else {
            return false
        }
        let canvasPt = viewToCanvas(hoverPt, viewSize: viewSize)
        let minX = min(tp.bounds[0], tp.bounds[2])
        let maxX = max(tp.bounds[0], tp.bounds[2])
        let minY = min(tp.bounds[1], tp.bounds[3])
        let maxY = max(tp.bounds[1], tp.bounds[3])
        return Double(canvasPt.x) >= minX && Double(canvasPt.x) <= maxX
            && Double(canvasPt.y) >= minY && Double(canvasPt.y) <= maxY
    }

    func focalOffset(for point: CGPoint, viewSize: CGSize) -> (Double, Double) {
        let r = Self.rulerThicknessDouble
        let paintW = max(1.0, Double(viewSize.width) - r)
        let paintH = max(1.0, Double(viewSize.height) - r)
        let focalDx = Double(point.x) - (r + paintW * 0.5)
        let focalDy = Double(point.y) - (r + paintH * 0.5)
        return (focalDx, focalDy)
    }

    // Effective viewport parameters synced from props & overlay.
    var zoom: Double = 1.0
    var panX: Double = 0.0
    var panY: Double = 0.0
    var rotationDeg: Double = 0.0
    var showPixelGrid: Bool = false
    var showRulers: Bool = true
    var monochromePreview: Bool = false
    var mirrorPreview: Bool = false
    var touchDrawingEnabled: Bool = true
    var blockUiTouchWhileDrawing: Bool = true
    var stylusPressureEnabled: Bool = true
    var isDark: Bool = true
    var darkBrightness: Double = 0.50
    var canvasFilterMode: Int = 0
    var chrome: CanvasChrome = .neutral(dark: true)

    static func resolveFilterTier(
        mode: Int,
        effectiveScale: Double,
        canvasWidth: Int,
        canvasHeight: Int,
        rotationDeg: Double
    ) -> CanvasFilterTier {
        if mode == 2 {
            return .nearest
        }
        let rotRem = ((rotationDeg.truncatingRemainder(dividingBy: 90.0)) + 90.0)
            .truncatingRemainder(dividingBy: 90.0)
        let isOrthogonal = rotRem < 0.05 || rotRem > 89.95
        let isExactOneToOne = isOrthogonal && abs(effectiveScale - 1.0) < 0.01
        if mode == 0 && max(canvasWidth, canvasHeight) <= 512 {
            return .nearest
        }
        if effectiveScale >= 2.0 {
            return .nearest
        }
        if isExactOneToOne {
            return .nearest
        }
        if effectiveScale < 1.0 {
            return .trilinear
        }
        return .bilinear
    }

    func currentRulerSignature(viewSize: CGSize, scale: CGFloat) -> RulerSignature {
        RulerSignature(
            widthQ: Int((viewSize.width * 2.0).rounded()),
            heightQ: Int((viewSize.height * 2.0).rounded()),
            scaleQ: Int((max(1.0, scale) * 4.0).rounded()),
            zoomBits: zoom.bitPattern,
            panXBits: panX.bitPattern,
            panYBits: panY.bitPattern,
            rotationBits: rotationDeg.bitPattern,
            canvasWidth: canvasWidth,
            canvasHeight: canvasHeight,
            showRulers: showRulers,
            isDark: isDark,
            chrome: chrome,
            mirrorPreview: mirrorPreview
        )
    }

    /// Lock-free atomic revision check for the idle fast-path (zero heap allocations).
    func hasBridgeChanges() -> Bool {
        if !hasSurface || overlay == nil {
            return true
        }
        if misarin_bridge_viewport_revision() != lastViewportRevision {
            return true
        }
        if misarin_bridge_revision() != lastBridgeRevision {
            return true
        }
        if misarin_bridge_pixel_revision() != lastPixelRevision {
            return true
        }
        if misarin_bridge_overlay_revision() != lastOverlayRevision {
            return true
        }
        return false
    }

    /// Zero-JSON `< 5 µs` C ABI viewport read: updates `zoom / panX / panY / rotationDeg`,
    /// dimensions, and boolean flags without touching `overlay_json` or `JSONDecoder`.
    @discardableResult
    func syncViewportFast(force: Bool = false) -> ViewportFastSyncResult {
        var res = ViewportFastSyncResult()
        var vp = MisarinBridgeViewport()
        guard misarin_bridge_read_viewport(&vp) != 0 else {
            return res
        }
        res.didRead = true

        let newZoom = max(0.05, vp.zoom)
        let newPanX = vp.pan_x
        let newPanY = vp.pan_y
        let newRot = vp.rotation_deg
        let newW = vp.canvas_w > 0 ? Int(vp.canvas_w) : canvasWidth
        let newH = vp.canvas_h > 0 ? Int(vp.canvas_h) : canvasHeight
        let newShowRulers = (vp.flags & BridgeViewportFlags.showRulers) != 0
        let newShowPixelGrid = (vp.flags & BridgeViewportFlags.showPixelGrid) != 0
        let newMirror = (vp.flags & BridgeViewportFlags.mirrorPreview) != 0
        let newMono = (vp.flags & BridgeViewportFlags.blackWhitePreview) != 0
        hasActiveOverlayFromBridge = (vp.flags & BridgeViewportFlags.hasActiveOverlay) != 0
        isSprayingFromBridge = (vp.flags & BridgeViewportFlags.isSpraying) != 0
        perfOverlayEnabled = (vp.flags & BridgeViewportFlags.perfOverlayEnabled) != 0

        let changed = force
            || (vp.viewport_rev != lastViewportRevision)
            || (newZoom != zoom)
            || (newPanX != panX)
            || (newPanY != panY)
            || (newRot != rotationDeg)
            || (newW != canvasWidth)
            || (newH != canvasHeight)
            || (newShowRulers != showRulers)
            || (newShowPixelGrid != showPixelGrid)
            || (newMirror != mirrorPreview)
            || (newMono != monochromePreview)

        zoom = newZoom
        panX = newPanX
        panY = newPanY
        rotationDeg = newRot
        canvasWidth = newW
        canvasHeight = newH
        showRulers = newShowRulers
        showPixelGrid = newShowPixelGrid
        mirrorPreview = newMirror
        monochromePreview = newMono
        lastViewportRevision = vp.viewport_rev

        res.viewportChanged = changed
        res.overlayRevChanged = (overlay == nil) || (vp.overlay_rev != lastOverlayRevision)
        res.pixelRevChanged = !hasSurface || (vp.pixel_rev != lastPixelRevision)
        return res
    }

    func applyProps(_ props: CanvasSurfaceNativeProps, dark: Bool, chrome: CanvasChrome) -> PropsChange {
        var change = PropsChange()
        if props.canvasWidth > 0 && Int(props.canvasWidth) != canvasWidth {
            canvasWidth = Int(props.canvasWidth)
            change.viewportOrAppearanceChanged = true
        }
        if props.canvasHeight > 0 && Int(props.canvasHeight) != canvasHeight {
            canvasHeight = Int(props.canvasHeight)
            change.viewportOrAppearanceChanged = true
        }
        if abs(props.zoom - zoom) > 1e-6 && overlay == nil {
            zoom = max(0.05, props.zoom)
            change.viewportOrAppearanceChanged = true
        }
        if abs(props.rotationDeg - rotationDeg) > 1e-6 && overlay == nil {
            rotationDeg = props.rotationDeg
            change.viewportOrAppearanceChanged = true
        }
        if props.showPixelGrid != showPixelGrid {
            showPixelGrid = props.showPixelGrid
            change.viewportOrAppearanceChanged = true
        }
        if props.monochromePreview != monochromePreview {
            monochromePreview = props.monochromePreview
            change.viewportOrAppearanceChanged = true
        }
        if props.mirrorPreview != mirrorPreview {
            mirrorPreview = props.mirrorPreview
            change.viewportOrAppearanceChanged = true
        }
        touchDrawingEnabled = props.touchDrawingEnabled
        blockUiTouchWhileDrawing = props.blockUiTouchWhileDrawing
        stylusPressureEnabled = props.stylusPressureEnabled
        if dark != isDark {
            isDark = dark
            change.viewportOrAppearanceChanged = true
        }
        if chrome != self.chrome {
            self.chrome = chrome
            change.viewportOrAppearanceChanged = true
        }
        if abs(props.darkBrightness - darkBrightness) > 1e-6 {
            darkBrightness = props.darkBrightness
            change.viewportOrAppearanceChanged = true
        }
        let nextFilterMode = Int(props.canvasFilterMode)
        if nextFilterMode != canvasFilterMode {
            canvasFilterMode = nextFilterMode
            change.viewportOrAppearanceChanged = true
        }
        if props.revision != lastPropRevision {
            lastPropRevision = props.revision
            change.revisionChanged = true
        }
        return change
    }

    private func makeZeroCopyBgraPremulCGImage(from buffer: PersistentPixelBuffer) -> CGImage? {
        let retained = Unmanaged.passRetained(buffer).toOpaque()
        guard let provider = CGDataProvider(
            dataInfo: retained,
            data: buffer.pointer,
            size: buffer.capacity,
            releaseData: { info, _, _ in
                if let info {
                    Unmanaged<PersistentPixelBuffer>.fromOpaque(info).release()
                }
            }
        ) else {
            Unmanaged<PersistentPixelBuffer>.fromOpaque(retained).release()
            return nil
        }
        // Native little-endian Premultiplied BGRA8: zero CPU swizzle in CoreGraphics.
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        )
        return CGImage(
            width: buffer.width,
            height: buffer.height,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: buffer.width * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        )
    }

    private func updateFallbackBgraPremul(
        bytes: UnsafeRawPointer,
        width: Int,
        height: Int,
        x: Int,
        y: Int,
        rw: Int,
        rh: Int,
        isFull: Bool
    ) {
        let buf: PersistentPixelBuffer
        if let existing = fallbackBuffer, existing.width == width, existing.height == height {
            buf = existing
        } else {
            let created = PersistentPixelBuffer(width: width, height: height)
            fallbackBuffer = created
            buf = created
        }
        if isFull {
            memcpy(buf.pointer, bytes, width * height * 4)
        } else {
            let clampedX = min(max(0, x), width - 1)
            let clampedY = min(max(0, y), height - 1)
            let copyW = min(rw, width - clampedX)
            let copyH = min(rh, height - clampedY)
            let srcStride = rw * 4
            let dstStride = width * 4
            let copyBytes = copyW * 4
            for row in 0..<copyH {
                let srcPtr = bytes.advanced(by: row * srcStride)
                let dstPtr = buf.pointer.advanced(by: (clampedY + row) * dstStride + clampedX * 4)
                memcpy(dstPtr, srcPtr, copyBytes)
            }
        }
        cachedImage = makeZeroCopyBgraPremulCGImage(from: buf)
    }

    /// Report the full logical canvas view size and ruler thickness to Rust Core
    /// only when dimensions or ruler thickness change (zero per-frame overhead).
    func reportViewportSizeIfNeeded(viewSize: CGSize) {
        let vw = Double(viewSize.width)
        let vh = Double(viewSize.height)
        guard vw.isFinite, vh.isFinite, vw >= 1.0, vh >= 1.0 else { return }
        let r = Self.rulerThicknessDouble
        if abs(vw - lastReportedViewportW) > 1e-3
            || abs(vh - lastReportedViewportH) > 1e-3
            || abs(r - lastReportedViewportR) > 1e-3
        {
            lastReportedViewportW = vw
            lastReportedViewportH = vh
            lastReportedViewportR = r
            misarin_bridge_set_canvas_viewport(vw, vh, r)
        }
    }

    /// On first valid viewport layout (or when switching documents / canvas dimensions),
    /// ask Rust to compute and store the authoritative Fit-to-Viewport zoom for the
    /// paintable area inside the 18px pixel rulers so status bar, scroll zoom, and
    /// viewToCanvas / canvasToView stay 100% single-source-of-truth.
    func maybeAutoFitViewport(viewSize: CGSize) -> Bool {
        reportViewportSizeIfNeeded(viewSize: viewSize)
        let vw = Double(viewSize.width) - Self.rulerThicknessDouble
        let vh = Double(viewSize.height) - Self.rulerThicknessDouble
        guard vw > 64.0, vh > 64.0 else { return false }
        if overlay == nil {
            _ = refreshOverlayDetailed(force: true)
        }
        let docId = overlay?.doc_id ?? ""
        if hasAutoFitted
            && docId == lastAutoFitDocId
            && canvasWidth == lastAutoFitWidth
            && canvasHeight == lastAutoFitHeight
        {
            return false
        }
        hasAutoFitted = true
        lastAutoFitDocId = docId
        lastAutoFitWidth = canvasWidth
        lastAutoFitHeight = canvasHeight
        if misarin_bridge_fit_view(vw, vh) != 0 {
            _ = syncViewportFast(force: true)
            _ = refreshOverlayDetailed(force: true)
            lastAutoFitDocId = overlay?.doc_id ?? docId
            lastAutoFitWidth = canvasWidth
            lastAutoFitHeight = canvasHeight
            return true
        }
        return false
    }

    /// Reads the compact C ABI viewport struct in `< 5 µs` every active frame;
    /// parses `overlay_json` ONLY when `vp.overlay_rev != lastOverlayRevision` (zero JSON during
    /// pan/zoom/rotate/brush strokes) and pulls dirty BGRA8 pixels ONLY when `pixel_rev` advances.
    func pollAndSyncDetailed(force: Bool = false) -> PollSyncResult {
        var result = PollSyncResult()
        let rev = misarin_bridge_revision()
        if hasMarchingAnts {
            marchingPhase = (marchingPhase + 0.45).truncatingRemainder(dividingBy: 12.0)
            result.metalAntsTicked = metalBackend?.selectionNeedsFrame == true
            result.overlayAntsTicked = hasOverlayAnts
        }

        let vpSync = syncViewportFast(force: force)
        if vpSync.didRead {
            if vpSync.viewportChanged {
                result.viewportChanged = true
            }
            if force || vpSync.overlayRevChanged {
                let ovRes = refreshOverlayDetailed(force: force)
                result.overlayChanged = ovRes.overlayChanged
                if ovRes.viewportChanged {
                    result.viewportChanged = true
                }
            }
            if force || vpSync.pixelRevChanged {
                let prevW = canvasWidth
                let prevH = canvasHeight
                result.pixelsChanged = syncCanvasPixelsIfDirty()
                if canvasWidth != prevW || canvasHeight != prevH {
                    result.viewportChanged = true
                }
            }
            lastBridgeRevision = rev
            if force {
                result.pixelsChanged = true
                result.overlayChanged = true
                result.viewportChanged = true
            }
            return result
        }

        // Fallback if bridge viewport read returned 0 (e.g. engine not yet registered).
        let pixRev = misarin_bridge_pixel_revision()
        let ovRev = misarin_bridge_overlay_revision()
        if !force
            && !result.canvasPaletteChanged
            && !result.rulerPaletteChanged
            && rev == lastBridgeRevision
            && pixRev == lastPixelRevision
            && ovRev == lastOverlayRevision
            && hasSurface
            && overlay != nil
        {
            return result
        }

        let ovRes = refreshOverlayDetailed(force: force)
        result.overlayChanged = ovRes.overlayChanged
        result.viewportChanged = ovRes.viewportChanged

        let prevW = canvasWidth
        let prevH = canvasHeight
        result.pixelsChanged = syncCanvasPixelsIfDirty()
        if canvasWidth != prevW || canvasHeight != prevH {
            result.viewportChanged = true
        }
        lastBridgeRevision = rev

        if force {
            result.pixelsChanged = true
            result.overlayChanged = true
            result.viewportChanged = true
        }
        return result
    }

    /// Pull localized dirty rectangle (or full frame on first mount / resize) as Premultiplied BGRA8
    /// and upload only `[x..x+rw) × [y..y+rh)` directly to the persistent `MTLTexture`.
    @discardableResult
    func syncCanvasPixelsIfDirty() -> Bool {
        let pixRev = misarin_bridge_pixel_revision()
        let surfaceReady = hasSurface
        if surfaceReady && pixRev == lastPixelRevision {
            return false
        }
        if !surfaceReady {
            _ = misarin_bridge_invalidate_present()
        }

        var outW: UInt32 = 0
        var outH: UInt32 = 0
        var count: UInt32 = 0
        var outPixRev: UInt64 = pixRev

        func pullOnce() -> Int32 {
            dirtyRegions.withUnsafeMutableBufferPointer { rects in
                dirtyBuffer.withUnsafeMutableBytes { raw in
                    misarin_bridge_pull_dirty_bgra_regions(
                        raw.baseAddress?.assumingMemoryBound(to: UInt8.self),
                        raw.count, &outW, &outH, rects.baseAddress, rects.count / 4,
                        &count, &outPixRev
                    )
                }
            }
        }

        var status = pullOnce()
        if status < 0 {
            let required = Int(-status)
            if required > dirtyBuffer.count {
                dirtyBuffer = [UInt8](repeating: 0, count: required)
            }
            status = pullOnce()
        }

        if status == 0 {
            lastPixelRevision = outPixRev
            return false
        }
        guard status > 0, outW > 0, outH > 0, count > 0 else {
            return false
        }

        let w = Int(outW)
        let h = Int(outH)
        let sizeChanged: Bool
        if let metal = metalBackend {
            sizeChanged = !metal.hasValidTexture(width: w, height: h)
        } else {
            sizeChanged = (fallbackBuffer == nil || fallbackBuffer?.width != w || fallbackBuffer?.height != h)
        }

        if sizeChanged && status == 1 {
            // Canvas dimensions changed; request a full frame so the new texture is completely populated.
            _ = misarin_bridge_invalidate_present()
            status = pullOnce()
            if status < 0 {
                let required = Int(-status)
                if required > dirtyBuffer.count {
                    dirtyBuffer = [UInt8](repeating: 0, count: required)
                }
                status = pullOnce()
            }
            guard status > 0, outW > 0, outH > 0, count > 0 else {
                return false
            }
        }

        let finalW = Int(outW)
        let finalH = Int(outH)
        let isFull = (status == 2)
        let uploaded: Bool = dirtyBuffer.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return false }
            var offset = 0
            for i in 0..<Int(count) {
                let x = Int(dirtyRegions[i * 4])
                let y = Int(dirtyRegions[i * 4 + 1])
                let rw = Int(dirtyRegions[i * 4 + 2])
                let rh = Int(dirtyRegions[i * 4 + 3])
                let length = rw * rh * 4
                guard rw > 0, rh > 0, x + rw <= finalW, y + rh <= finalH,
                      offset + length <= raw.count else { return false }
                let bytes = base.advanced(by: offset)
                if let metal = metalBackend {
                    guard metal.uploadDirty(
                        bytes: bytes, width: finalW, height: finalH,
                        x: x, y: y, rw: rw, rh: rh, isFull: isFull
                    ) else { return false }
                } else {
                    updateFallbackBgraPremul(
                        bytes: bytes, width: finalW, height: finalH,
                        x: x, y: y, rw: rw, rh: rh, isFull: isFull
                    )
                }
                offset += length
            }
            return true
        }
        if uploaded {
            canvasWidth = finalW
            canvasHeight = finalH
            lastPixelRevision = outPixRev
            return true
        }
        _ = misarin_bridge_invalidate_present()
        return false
    }

    /// Pull & parse `overlay_json` strictly when `misarin_bridge_overlay_revision()` advances
    /// (zero JSON fetching or decoding during pure 120Hz brush strokes).
    @discardableResult
    func refreshOverlayDetailed(force: Bool = false) -> OverlayRefreshResult {
        let ovRev = misarin_bridge_overlay_revision()
        if !force && overlay != nil && ovRev == lastOverlayRevision {
            return OverlayRefreshResult()
        }
        // Only the software path needs the nested polygon arrays. The Metal
        // bridge streams the same contours and mask spans as packed float4s.
        let readOverlay = metalBackend?.syncSelection() == true
            ? misarin_bridge_overlay_metadata_json
            : misarin_bridge_overlay_json
        var needed: Int32 = 0
        if jsonBuffer.isEmpty {
            needed = readOverlay(nil, 0)
        } else {
            let cap = jsonBuffer.count
            needed = jsonBuffer.withUnsafeMutableBytes { raw in
                readOverlay(
                    raw.baseAddress?.assumingMemoryBound(to: UInt8.self),
                    cap
                )
            }
        }
        if needed < 0 {
            let required = Int(-needed)
            if required > 0 {
                jsonBuffer = [UInt8](repeating: 0, count: required)
                needed = jsonBuffer.withUnsafeMutableBytes { raw in
                    readOverlay(
                        raw.baseAddress?.assumingMemoryBound(to: UInt8.self),
                        required
                    )
                }
            }
        }
        if needed > 0 {
            let count = Int(needed)
            let parsed: CanvasOverlayPayload? = jsonBuffer.withUnsafeMutableBytes { raw in
                guard let base = raw.baseAddress else { return nil }
                let slice = Data(bytesNoCopy: base, count: count, deallocator: .none)
                return try? decoder.decode(CanvasOverlayPayload.self, from: slice)
            }
            if let parsed {
                let prevZoom = zoom
                let prevPanX = panX
                let prevPanY = panY
                let prevRot = rotationDeg
                let prevW = canvasWidth
                let prevH = canvasHeight
                let prevMirror = mirrorPreview

                if parsed.crop?.isEmpty != false || parsed.doc_id != overlay?.doc_id {
                    cropSource = nil
                    cropImage = nil
                }
                overlay = parsed
                zoom = max(0.05, parsed.view.zoom)
                panX = parsed.view.pan_x
                panY = parsed.view.pan_y
                rotationDeg = parsed.view.rotation_deg
                showPixelGrid = parsed.view.pixel_grid_visible || showPixelGrid
                mirrorPreview = parsed.view.mirror_preview
                monochromePreview = parsed.view.black_white_preview
                if parsed.canvas_width > 0 && parsed.canvas_height > 0 {
                    canvasWidth = parsed.canvas_width
                    canvasHeight = parsed.canvas_height
                }
                lastOverlayRevision = ovRev

                let viewportChanged = (zoom != prevZoom)
                    || (panX != prevPanX)
                    || (panY != prevPanY)
                    || (rotationDeg != prevRot)
                    || (canvasWidth != prevW)
                    || (canvasHeight != prevH)
                    || (mirrorPreview != prevMirror)
                return OverlayRefreshResult(overlayChanged: true, viewportChanged: viewportChanged)
            }
        }
        return OverlayRefreshResult()
    }

    @discardableResult
    func renderMetal(
        to metalLayer: CAMetalLayer,
        viewSize: CGSize,
        scale: CGFloat
    ) -> Bool {
        metalBackend?.render(
            to: metalLayer,
            viewSize: viewSize,
            scale: scale,
            renderer: self
        ) ?? false
    }

    /// Map a point in view coordinates (top-left origin, logical points) into canvas pixel coordinates,
    /// aligned strictly to the paintable viewport inside the 18px top & left pixel rulers.
    func viewToCanvas(_ point: CGPoint, viewSize: CGSize) -> CGPoint {
        reportViewportSizeIfNeeded(viewSize: viewSize)
        // A crop drag changes the viewport for every sample, including
        // multiple pencil samples delivered before the next display frame.
        if activeTool == "crop" { syncViewportFast() }
        let r = Self.rulerThicknessDouble
        let paintW = max(1.0, Double(viewSize.width) - r)
        let paintH = max(1.0, Double(viewSize.height) - r)
        let cx = r + paintW * 0.5 + panX
        let cy = r + paintH * 0.5 + panY
        let dx = Double(point.x) - cx
        let dy = Double(point.y) - cy
        let rad = -rotationDeg * .pi / 180.0
        let cosR = cos(rad)
        let sinR = sin(rad)
        let invZoom = 1.0 / max(0.05, zoom)
        let rx = (dx * cosR - dy * sinR) * invZoom
        let ry = (dx * sinR + dy * cosR) * invZoom
        var canvasX = rx + Double(canvasWidth) * 0.5
        let canvasY = ry + Double(canvasHeight) * 0.5
        if mirrorPreview {
            canvasX = Double(canvasWidth) - canvasX
        }
        return CGPoint(x: canvasX, y: canvasY)
    }

    /// Map a point in canvas coordinates into view coordinates (top-left origin),
    /// aligned strictly to the paintable viewport inside the 18px top & left pixel rulers.
    func canvasToView(_ pt: CGPoint, viewSize: CGSize) -> CGPoint {
        let r = Self.rulerThicknessDouble
        let paintW = max(1.0, Double(viewSize.width) - r)
        let paintH = max(1.0, Double(viewSize.height) - r)
        var lx = Double(pt.x)
        if mirrorPreview {
            lx = Double(canvasWidth) - lx
        }
        let ox = (lx - Double(canvasWidth) * 0.5) * zoom
        let oy = (Double(pt.y) - Double(canvasHeight) * 0.5) * zoom
        let rad = rotationDeg * .pi / 180.0
        let cosR = cos(rad)
        let sinR = sin(rad)
        let vx = r + paintW * 0.5 + panX + (ox * cosR - oy * sinR)
        let vy = r + paintH * 0.5 + panY + (ox * sinR + oy * cosR)
        return CGPoint(x: vx, y: vy)
    }

    private func loadCropImage(_ source: CanvasOverlayPayload.CropReveal) -> CGImage? {
        if cropSource == source { return cropImage }
        let w = source.pixel_width, h = source.pixel_height
        guard (1...2048).contains(w), (1...2048).contains(h) else { return nil }
        var bytes = Data(count: w * h * 4)
        let ok = bytes.withUnsafeMutableBytes { raw in
            misarin_bridge_crop_reveal_rgba(raw.bindMemory(to: UInt8.self).baseAddress,
                                            raw.count, UInt32(w), UInt32(h))
        }
        guard ok != 0, let provider = CGDataProvider(data: bytes as CFData) else { return nil }
        cropImage = CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32,
                            bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(),
                            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
                            provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        cropSource = source
        return cropImage
    }

    /// Only paint the extension. The regular canvas, including its real-time
    /// Metal presentation and any pixel grid, stays visible at full resolution.
    private func drawCropExtension(_ ext: CanvasOverlayPayload.CropExtension,
                                   in ctx: CGContext, viewSize: CGSize, clip: CGRect) {
        let center = canvasToView(CGPoint(x: ext.cx, y: ext.cy), viewSize: viewSize)
        let w = ext.width * zoom, h = ext.height * zoom
        let frame = CGRect(x: center.x - w / 2, y: center.y - h / 2, width: w, height: h)
        let visible = frame.intersection(clip)
        guard !visible.isEmpty else { return }
        ctx.saveGState()
        defer { ctx.restoreGState() }
        ctx.clip(to: visible)
        ctx.beginPath()
        ctx.addRect(visible)
        let cw = CGFloat(canvasWidth), ch = CGFloat(canvasHeight)
        let corners = [CGPoint.zero, CGPoint(x: cw, y: 0), CGPoint(x: cw, y: ch), CGPoint(x: 0, y: ch)]
        ctx.addLines(between: corners.map { canvasToView($0, viewSize: viewSize) })
        ctx.closePath()
        ctx.clip(using: .evenOdd)
        drawCheckerboard(in: ctx, rect: visible, zoom: 1)
        if let src = ext.reveal, let image = loadCropImage(src) {
            let origin = canvasToView(CGPoint(x: src.x, y: src.y), viewSize: viewSize)
            ctx.translateBy(x: origin.x, y: origin.y)
            ctx.rotate(by: rotationDeg * .pi / 180)
            ctx.scaleBy(x: zoom, y: -zoom)
            ctx.draw(image, in: CGRect(x: 0, y: -src.height, width: src.width, height: src.height))
        }
    }

    /// Draw dynamic vector overlays and the software renderer's grid and border.
    func drawVectorOverlays(in ctx: CGContext, viewSize: CGSize, includeCanvasBorder: Bool = true) {
        let r = Self.rulerThickness
        let paintW = max(1.0, viewSize.width - r)
        let paintH = max(1.0, viewSize.height - r)
        let paintRect = CGRect(x: r, y: r, width: paintW, height: paintH)
        let cw = CGFloat(max(1, canvasWidth))
        let ch = CGFloat(max(1, canvasHeight))
        let z = CGFloat(max(0.05, zoom))
        let rotRad = CGFloat(rotationDeg * .pi / 180.0)

        ctx.saveGState()
        ctx.clip(to: paintRect)

        // Canvas-space pixel grid (viewport-culled) & optional software 1px frame border
        let drawGrid = !hasMetalBackend && pixelGridVisible && z >= 4.0
        if drawGrid || includeCanvasBorder {
            ctx.saveGState()
            ctx.translateBy(
                x: r + paintW * 0.5 + CGFloat(panX),
                y: r + paintH * 0.5 + CGFloat(panY)
            )
            ctx.rotate(by: rotRad)
            ctx.scaleBy(x: z, y: z)
            ctx.translateBy(x: -cw * 0.5, y: -ch * 0.5)

            let canvasRect = CGRect(x: 0, y: 0, width: cw, height: ch)
            if drawGrid {
                ctx.saveGState()
                ctx.clip(to: canvasRect)
                drawPixelGrid(in: ctx, width: canvasWidth, height: canvasHeight, zoom: z, viewSize: viewSize)
                ctx.restoreGState()
            }

            if includeCanvasBorder {
                let border = chrome.paperBorder
                ctx.setStrokeColor(
                    red: CGFloat((border >> 16) & 0xFF) / 255.0,
                    green: CGFloat((border >> 8) & 0xFF) / 255.0,
                    blue: CGFloat(border & 0xFF) / 255.0,
                    alpha: 1.0
                )
                ctx.setLineWidth(1.0 / z)
                ctx.stroke(canvasRect)
            }
            ctx.restoreGState()
        }

        // View-space crisp vector overlays (no brush cursor, no pixel rulers)
        if let ov = overlay {
            drawPerspectiveOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawSymmetryOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawSelectionAnts(in: ctx, overlay: ov, viewSize: viewSize)
            drawSelectionPreviewOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawShapePreviewOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawFreeTransformOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawScene3dGizmoOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawPerspectivePenPreviewOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawBucketPlaidDragPreviewOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawCurvePenOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawVectorPenOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawTextHoverOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            drawTextPreviewOverlay(in: ctx, overlay: ov, viewSize: viewSize)
            if let crop = ov.crop, !crop.isEmpty {
                if let ext = ov.crop_extension {
                    drawCropExtension(ext, in: ctx, viewSize: viewSize, clip: paintRect)
                }
                ctx.saveGState()
                ctx.setLineCap(.butt)
                // Fill the entire shade in one pass. Independent translucent
                // rectangles otherwise leave hairlines at fractional zoom.
                ctx.beginPath()
                for item in crop where item.count == 6 && item[4] == 0 {
                    let a = canvasToView(CGPoint(x: item[0], y: item[1]), viewSize: viewSize)
                    let b = canvasToView(CGPoint(x: item[2], y: item[3]), viewSize: viewSize)
                    ctx.setFillColor(gray: item[5] < 0 ? 0 : 1, alpha: abs(item[5]))
                    ctx.addRect(CGRect(x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y).standardized)
                }
                ctx.fillPath()
                for item in crop where item.count == 6 && item[4] > 0 {
                    let a = canvasToView(CGPoint(x: item[0], y: item[1]), viewSize: viewSize)
                    let b = canvasToView(CGPoint(x: item[2], y: item[3]), viewSize: viewSize)
                    ctx.setStrokeColor(gray: item[5] < 0 ? 0 : 1, alpha: abs(item[5]))
                    ctx.setLineWidth(item[4])
                    ctx.beginPath()
                    ctx.move(to: a)
                    ctx.addLine(to: b)
                    ctx.strokePath()
                }
                ctx.restoreGState()
            }
        }

        ctx.restoreGState() // End paintRect clip
    }

    /// Software fallback renderer (used only when Metal device is unavailable): renders darkroom
    /// backdrop, checkerboard, composited BGRA8 canvas, overlays, brush cursor, and 18px rulers into `CGContext`.
    func draw(in ctx: CGContext, viewSize: CGSize, scale: CGFloat = 1.0) {
        let bounds = CGRect(origin: .zero, size: viewSize)
        let r = Self.rulerThickness
        let paintW = max(1.0, viewSize.width - r)
        let paintH = max(1.0, viewSize.height - r)
        let paintRect = CGRect(x: r, y: r, width: paintW, height: paintH)

        // 1. Darkroom backdrop resolved from the active (neutral or dynamic) chrome palette.
        let backdrop = chrome.backdrop
        ctx.setFillColor(
            red: CGFloat((backdrop >> 16) & 0xFF) / 255.0,
            green: CGFloat((backdrop >> 8) & 0xFF) / 255.0,
            blue: CGFloat(backdrop & 0xFF) / 255.0,
            alpha: 1.0
        )
        ctx.fill(bounds)

        let cw = CGFloat(max(1, canvasWidth))
        let ch = CGFloat(max(1, canvasHeight))
        let z = CGFloat(max(0.05, zoom))
        let rotRad = CGFloat(rotationDeg * .pi / 180.0)

        // Clip canvas & overlays strictly inside the paintable region (right/below 18px rulers).
        ctx.saveGState()
        ctx.clip(to: paintRect)

        // 2. Transformed canvas space (checkerboard + composited pixels)
        ctx.saveGState()
        ctx.translateBy(
            x: r + paintW * 0.5 + CGFloat(panX),
            y: r + paintH * 0.5 + CGFloat(panY)
        )
        ctx.rotate(by: rotRad)
        ctx.scaleBy(x: z, y: z)
        ctx.translateBy(x: -cw * 0.5, y: -ch * 0.5)

        let canvasRect = CGRect(x: 0, y: 0, width: cw, height: ch)

        // Refined darkroom ambient drop shadow behind paper edge
        ctx.saveGState()
        ctx.setShadow(
            offset: CGSize(width: 0, height: 6),
            blur: 24,
            color: CGColor(red: 0, green: 0, blue: 0, alpha: isDark ? 0.65 : 0.28)
        )
        ctx.setFillColor(red: 0.94, green: 0.94, blue: 0.95, alpha: 1.0)
        ctx.fill(canvasRect)
        ctx.restoreGState()

        // Checkerboard transparency backdrop clipped to canvas bounds
        ctx.saveGState()
        ctx.clip(to: canvasRect)
        drawCheckerboard(in: ctx, rect: canvasRect, zoom: z)

        // Composited Premultiplied BGRA8 bitmap with Smart / Smooth / Nearest viewport filtering
        if let cgImage = cachedImage {
            ctx.saveGState()
            let safeScale = max(1.0, Double(scale))
            let effectiveScale = Double(z) * safeScale
            let filterTier = Self.resolveFilterTier(
                mode: canvasFilterMode,
                effectiveScale: effectiveScale,
                canvasWidth: max(1, canvasWidth),
                canvasHeight: max(1, canvasHeight),
                rotationDeg: rotationDeg
            )
            switch filterTier {
            case .nearest:
                ctx.interpolationQuality = .none
            case .bilinear:
                ctx.interpolationQuality = .medium
            case .trilinear:
                ctx.interpolationQuality = .high
            }
            // Flip locally so row 0 renders at top-left in a top-left-origin context.
            ctx.translateBy(x: 0, y: ch)
            ctx.scaleBy(x: 1.0, y: -1.0)
            ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: cw, height: ch))
            ctx.restoreGState()
        }
        ctx.restoreGState()
        ctx.restoreGState()
        ctx.restoreGState() // End paintRect clip

        // 3 & 4. Pixel grid, canvas border, vector overlays, cursor, and 18px pixel rulers
        drawVectorOverlays(in: ctx, viewSize: viewSize)
        if let ov = overlay {
            ctx.saveGState()
            ctx.clip(to: paintRect)
            drawBrushCursor(in: ctx, overlay: ov, viewSize: viewSize)
            ctx.restoreGState()
        }
        drawStaticPixelRulers(in: ctx, viewSize: viewSize)
        drawRulerHoverIndicators(in: ctx, viewSize: viewSize)
    }

    static func selectRulerStep(zoom: Double) -> Double {
        let candidates: [Double] = [
            1, 2, 5, 10, 20, 25, 50, 100, 200, 400, 500, 800, 1000, 2000, 4000, 8000,
        ]
        let z = max(0.05, zoom)
        for step in candidates {
            if step * z >= 72.0 {
                return step
            }
        }
        return 8000.0
    }

    private func drawRulerLabel(
        _ text: String,
        at point: CGPoint,
        vertical: Bool,
        isCorner: Bool,
        chrome: CanvasChrome,
        font: CTFont,
        color: CGColor,
        in ctx: CGContext
    ) {
        let key = RulerLabelCacheKey(
            text: text,
            chrome: chrome,
            isCorner: isCorner,
            vertical: vertical
        )
        let entry: CachedRulerLine
        if let cached = rulerLabelCache[key] {
            entry = cached
        } else {
            let attrs: [CFString: Any] = [
                kCTFontAttributeName: font,
                kCTForegroundColorAttributeName: color,
            ]
            guard let attrStr = CFAttributedStringCreate(
                kCFAllocatorDefault,
                text as CFString,
                attrs as CFDictionary
            ) else { return }
            let line = CTLineCreateWithAttributedString(attrStr)
            var ascent: CGFloat = 0
            var descent: CGFloat = 0
            var leading: CGFloat = 0
            let width = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
            let height = ascent + descent
            let created = CachedRulerLine(line: line, width: width, height: height)
            if rulerLabelCache.count >= 256 {
                rulerLabelCache.removeAll(keepingCapacity: true)
            }
            rulerLabelCache[key] = created
            entry = created
        }
        ctx.saveGState()
        ctx.translateBy(x: point.x, y: point.y)
        if vertical {
            ctx.rotate(by: -.pi / 2.0)
        }
        ctx.scaleBy(x: 1.0, y: -1.0)
        ctx.textMatrix = .identity
        ctx.textPosition = .zero
        CTLineDraw(entry.line, ctx)
        ctx.restoreGState()
    }

    private struct RulerPalette {
        let chrome: CanvasChrome
        let bgR: CGFloat
        let bgG: CGFloat
        let bgB: CGFloat
        let borderR: CGFloat
        let borderG: CGFloat
        let borderB: CGFloat
        let majorR: CGFloat
        let majorG: CGFloat
        let majorB: CGFloat
        let minorR: CGFloat
        let minorG: CGFloat
        let minorB: CGFloat
        let textColor: CGColor
    }

    private func resolveRulerPalette() -> RulerPalette {
        func channel(_ color: UInt32, _ shift: UInt32) -> CGFloat {
            CGFloat((color >> shift) & 0xFF) / 255.0
        }
        return RulerPalette(
            chrome: chrome,
            bgR: channel(chrome.rulerBg, 16),
            bgG: channel(chrome.rulerBg, 8),
            bgB: channel(chrome.rulerBg, 0),
            borderR: channel(chrome.rulerBorder, 16),
            borderG: channel(chrome.rulerBorder, 8),
            borderB: channel(chrome.rulerBorder, 0),
            majorR: channel(chrome.rulerMajor, 16),
            majorG: channel(chrome.rulerMajor, 8),
            majorB: channel(chrome.rulerMajor, 0),
            minorR: channel(chrome.rulerMinor, 16),
            minorG: channel(chrome.rulerMinor, 8),
            minorB: channel(chrome.rulerMinor, 0),
            textColor: CGColor(
                red: channel(chrome.rulerText, 16),
                green: channel(chrome.rulerText, 8),
                blue: channel(chrome.rulerText, 0),
                alpha: 1.0
            )
        )
    }

    /// Render the narrow top 18px ruler strip (`x: 18..<viewSize.width, y: 0..<18`) together with
    /// the top-left 18×18 `"px"` corner box (`0..<18, 0..<18`) into `topRulerLayer`.
    func drawTopPixelRuler(in ctx: CGContext, viewSize: CGSize) {
        guard showRulers else { return }
        let r = Self.rulerThickness
        guard viewSize.width > r && viewSize.height > r else { return }

        let paintW = Double(viewSize.width - r)
        let z = max(0.05, zoom)
        let step = Self.selectRulerStep(zoom: z)
        let subCount: Int = step >= 4.0 ? (Int(step) % 4 == 0 ? 4 : 5) : 1
        let subStep = step / Double(subCount)
        let pal = resolveRulerPalette()

        let originX = Double(r) + paintW * 0.5 + panX - Double(canvasWidth) * 0.5 * z

        // 1. Top Ruler Strip
        let topRect = CGRect(x: r, y: 0, width: viewSize.width - r, height: r)
        ctx.saveGState()
        ctx.clip(to: topRect)
        ctx.setFillColor(red: pal.bgR, green: pal.bgG, blue: pal.bgB, alpha: 1.0)
        ctx.fill(topRect)

        let minCanvasX = (Double(r) - originX) / z
        let maxCanvasX = (Double(viewSize.width) - originX) / z
        let startMajorX = floor(minCanvasX / step) * step - step
        let endMajorX = ceil(maxCanvasX / step) * step + step

        var cxVal = startMajorX
        while cxVal <= endMajorX {
            for s in 0..<subCount {
                let tickCanvas = cxVal + Double(s) * subStep
                let sx = CGFloat((originX + tickCanvas * z).rounded()) + 0.5
                if sx < r - 1.0 || sx > viewSize.width + 1.0 { continue }
                let isMajor = (s == 0)
                let isMid = (!isMajor && subCount == 4 && s == 2)
                let tickH: CGFloat = isMajor ? 7.0 : (isMid ? 5.0 : 3.0)
                ctx.setStrokeColor(
                    red: isMajor ? pal.majorR : pal.minorR,
                    green: isMajor ? pal.majorG : pal.minorG,
                    blue: isMajor ? pal.majorB : pal.minorB,
                    alpha: 1.0
                )
                ctx.setLineWidth(1.0)
                ctx.beginPath()
                ctx.move(to: CGPoint(x: sx, y: r - tickH))
                ctx.addLine(to: CGPoint(x: sx, y: r))
                ctx.strokePath()
                if isMajor {
                    let displayVal = mirrorPreview ? (Double(canvasWidth) - tickCanvas) : tickCanvas
                    let label = "\(Int(displayVal.rounded()))"
                    drawRulerLabel(
                        label,
                        at: CGPoint(x: sx + 2.5, y: 9.5),
                        vertical: false,
                        isCorner: false,
                        chrome: pal.chrome,
                        font: rulerFont,
                        color: pal.textColor,
                        in: ctx
                    )
                }
            }
            cxVal += step
        }

        // Top ruler bottom hairline (#26262C)
        ctx.setStrokeColor(red: pal.borderR, green: pal.borderG, blue: pal.borderB, alpha: 1.0)
        ctx.setLineWidth(1.0)
        ctx.beginPath()
        ctx.move(to: CGPoint(x: r, y: r - 0.5))
        ctx.addLine(to: CGPoint(x: viewSize.width, y: r - 0.5))
        ctx.strokePath()
        ctx.restoreGState()

        // 2. Top-Left 18x18 Corner Box with micro "px" badge
        let cornerRect = CGRect(x: 0, y: 0, width: r, height: r)
        ctx.saveGState()
        ctx.setFillColor(red: pal.bgR, green: pal.bgG, blue: pal.bgB, alpha: 1.0)
        ctx.fill(cornerRect)
        ctx.setStrokeColor(red: pal.borderR, green: pal.borderG, blue: pal.borderB, alpha: 1.0)
        ctx.setLineWidth(1.0)
        ctx.beginPath()
        ctx.move(to: CGPoint(x: r - 0.5, y: 0))
        ctx.addLine(to: CGPoint(x: r - 0.5, y: r - 0.5))
        ctx.addLine(to: CGPoint(x: 0, y: r - 0.5))
        ctx.strokePath()
        let unitText = "px" // bern-ignore-l10n
        drawRulerLabel(
            unitText,
            at: CGPoint(x: 3.5, y: 11.5),
            vertical: false,
            isCorner: true,
            chrome: pal.chrome,
            font: cornerFont,
            color: pal.textColor,
            in: ctx
        )
        ctx.restoreGState()
    }

    /// Render the narrow left 18px ruler strip in local layer coordinates
    /// (`x: 0..<18, y: 0..<(viewSize.height - 18)`) into `leftRulerLayer`.
    func drawLeftPixelRuler(in ctx: CGContext, viewSize: CGSize) {
        guard showRulers else { return }
        let r = Self.rulerThickness
        guard viewSize.width > r && viewSize.height > r else { return }

        let paintH = Double(viewSize.height - r)
        let stripH = viewSize.height - r
        let z = max(0.05, zoom)
        let step = Self.selectRulerStep(zoom: z)
        let subCount: Int = step >= 4.0 ? (Int(step) % 4 == 0 ? 4 : 5) : 1
        let subStep = step / Double(subCount)
        let pal = resolveRulerPalette()

        // Local originY = viewOriginY - r so local y = 0 aligns with view y = r (18px).
        let localOriginY = paintH * 0.5 + panY - Double(canvasHeight) * 0.5 * z

        let leftRect = CGRect(x: 0, y: 0, width: r, height: stripH)
        ctx.saveGState()
        ctx.clip(to: leftRect)
        ctx.setFillColor(red: pal.bgR, green: pal.bgG, blue: pal.bgB, alpha: 1.0)
        ctx.fill(leftRect)

        let minCanvasY = (0.0 - localOriginY) / z
        let maxCanvasY = (paintH - localOriginY) / z
        let startMajorY = floor(minCanvasY / step) * step - step
        let endMajorY = ceil(maxCanvasY / step) * step + step

        var cyVal = startMajorY
        while cyVal <= endMajorY {
            for s in 0..<subCount {
                let tickCanvas = cyVal + Double(s) * subStep
                let sy = CGFloat((localOriginY + tickCanvas * z).rounded()) + 0.5
                if sy < -1.0 || sy > stripH + 1.0 { continue }
                let isMajor = (s == 0)
                let isMid = (!isMajor && subCount == 4 && s == 2)
                let tickW: CGFloat = isMajor ? 7.0 : (isMid ? 5.0 : 3.0)
                ctx.setStrokeColor(
                    red: isMajor ? pal.majorR : pal.minorR,
                    green: isMajor ? pal.majorG : pal.minorG,
                    blue: isMajor ? pal.majorB : pal.minorB,
                    alpha: 1.0
                )
                ctx.setLineWidth(1.0)
                ctx.beginPath()
                ctx.move(to: CGPoint(x: r - tickW, y: sy))
                ctx.addLine(to: CGPoint(x: r, y: sy))
                ctx.strokePath()
                if isMajor {
                    let label = "\(Int(tickCanvas.rounded()))"
                    drawRulerLabel(
                        label,
                        at: CGPoint(x: 9.5, y: sy - 2.5),
                        vertical: true,
                        isCorner: false,
                        chrome: pal.chrome,
                        font: rulerFont,
                        color: pal.textColor,
                        in: ctx
                    )
                }
            }
            cyVal += step
        }

        // Left ruler right hairline (#26262C)
        ctx.setStrokeColor(red: pal.borderR, green: pal.borderG, blue: pal.borderB, alpha: 1.0)
        ctx.setLineWidth(1.0)
        ctx.beginPath()
        ctx.move(to: CGPoint(x: r - 0.5, y: 0))
        ctx.addLine(to: CGPoint(x: r - 0.5, y: stripH))
        ctx.strokePath()
        ctx.restoreGState()
    }

    /// Software fallback helper: render top + left 18px pixel rulers into a full-viewport `CGContext`.
    func drawStaticPixelRulers(in ctx: CGContext, viewSize: CGSize) {
        guard showRulers else { return }
        let r = Self.rulerThickness
        guard viewSize.width > r && viewSize.height > r else { return }
        drawTopPixelRuler(in: ctx, viewSize: viewSize)
        ctx.saveGState()
        ctx.translateBy(x: 0, y: r)
        drawLeftPixelRuler(in: ctx, viewSize: viewSize)
        ctx.restoreGState()
    }

    /// Software fallback helper: draws the 1px bright hover coordinate hairlines onto rulers.
    /// In the Metal path, these are handled by GPU `CALayer`s in `CanvasCursorLayerController`.
    private func drawRulerHoverIndicators(in ctx: CGContext, viewSize: CGSize) {
        guard showRulers else { return }
        let r = Self.rulerThickness
        guard viewSize.width > r && viewSize.height > r else { return }
        let indicatorPt: CGPoint? = hoverViewPoint ?? overlay.flatMap { ov in
            ov.cursor.resizing == true
                ? canvasToView(CGPoint(x: ov.cursor.x, y: ov.cursor.y), viewSize: viewSize)
                : nil
        }
        guard let pt = indicatorPt else { return }
        ctx.saveGState()
        if isDark {
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.94)
        } else {
            ctx.setStrokeColor(red: 17.0 / 255.0, green: 17.0 / 255.0, blue: 21.0 / 255.0, alpha: 0.92)
        }
        ctx.setLineWidth(1.0)
        if pt.x >= r && pt.x <= viewSize.width {
            let ix = pt.x.rounded() + 0.5
            ctx.beginPath()
            ctx.move(to: CGPoint(x: ix, y: 0))
            ctx.addLine(to: CGPoint(x: ix, y: r))
            ctx.strokePath()
        }
        if pt.y >= r && pt.y <= viewSize.height {
            let iy = pt.y.rounded() + 0.5
            ctx.beginPath()
            ctx.move(to: CGPoint(x: 0, y: iy))
            ctx.addLine(to: CGPoint(x: r, y: iy))
            ctx.strokePath()
        }
        ctx.restoreGState()
    }

    private func drawCheckerboard(in ctx: CGContext, rect: CGRect, zoom: CGFloat) {
        let tile = max(4.0, (12.0 / zoom).rounded(.up))
        ctx.setFillColor(red: 0.95, green: 0.95, blue: 0.96, alpha: 1.0)
        ctx.fill(rect)
        ctx.setFillColor(red: 0.82, green: 0.82, blue: 0.85, alpha: 1.0)
        var y = rect.minY
        var row = 0
        while y < rect.maxY {
            var x = rect.minX + ((row % 2 == 0) ? 0 : tile)
            while x < rect.maxX {
                ctx.fill(CGRect(x: x, y: y, width: tile, height: tile))
                x += tile * 2.0
            }
            y += tile
            row += 1
        }
    }

    private func drawPixelGrid(
        in ctx: CGContext,
        width: Int,
        height: Int,
        zoom: CGFloat,
        viewSize: CGSize
    ) {
        let r = Self.rulerThickness
        let c0 = viewToCanvas(CGPoint(x: r, y: r), viewSize: viewSize)
        let c1 = viewToCanvas(CGPoint(x: viewSize.width, y: r), viewSize: viewSize)
        let c2 = viewToCanvas(CGPoint(x: r, y: viewSize.height), viewSize: viewSize)
        let c3 = viewToCanvas(CGPoint(x: viewSize.width, y: viewSize.height), viewSize: viewSize)

        let minX = min(min(c0.x, c1.x), min(c2.x, c3.x))
        let maxX = max(max(c0.x, c1.x), max(c2.x, c3.x))
        let minY = min(min(c0.y, c1.y), min(c2.y, c3.y))
        let maxY = max(max(c0.y, c1.y), max(c2.y, c3.y))

        let minGx = max(1, Int(floor(minX)))
        let maxGx = min(width - 1, Int(ceil(maxX)))
        let minGy = max(1, Int(floor(minY)))
        let maxGy = min(height - 1, Int(ceil(maxY)))
        guard minGx <= maxGx || minGy <= maxGy else { return }

        let lineY0 = max(CGFloat(0), floor(minY))
        let lineY1 = min(CGFloat(height), ceil(maxY))
        let lineX0 = max(CGFloat(0), floor(minX))
        let lineX1 = min(CGFloat(width), ceil(maxX))

        ctx.setStrokeColor(red: 0.5, green: 0.5, blue: 0.55, alpha: 0.32)
        ctx.setLineWidth(1.0 / zoom)
        ctx.beginPath()
        if minGx <= maxGx {
            for x in minGx...maxGx {
                let fx = CGFloat(x)
                ctx.move(to: CGPoint(x: fx, y: lineY0))
                ctx.addLine(to: CGPoint(x: fx, y: lineY1))
            }
        }
        if minGy <= maxGy {
            for y in minGy...maxGy {
                let fy = CGFloat(y)
                ctx.move(to: CGPoint(x: lineX0, y: fy))
                ctx.addLine(to: CGPoint(x: lineX1, y: fy))
            }
        }
        ctx.strokePath()
    }

    private func drawPerspectiveOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard overlay.perspective.visible else { return }
        ctx.saveGState()
        for line in overlay.perspective.lines {
            let p0 = canvasToView(CGPoint(x: line.x0, y: line.y0), viewSize: viewSize)
            let p1 = canvasToView(CGPoint(x: line.x1, y: line.y1), viewSize: viewSize)
            if line.is_horizon {
                // High-contrast monochrome horizon: dark backing + light silver-gray dashed line
                ctx.setLineDash(phase: 0, lengths: [7.0, 5.0])
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.05, alpha: 0.72)
                ctx.setLineWidth(2.5)
                ctx.beginPath()
                ctx.move(to: p0)
                ctx.addLine(to: p1)
                ctx.strokePath()

                ctx.setStrokeColor(red: 0.83, green: 0.83, blue: 0.85, alpha: 0.94)
                ctx.setLineWidth(1.25)
                ctx.beginPath()
                ctx.move(to: p0)
                ctx.addLine(to: p1)
                ctx.strokePath()
            } else {
                // Perspective guide rays: subtle black 1px outer contour + crisp white solid line
                ctx.setLineDash(phase: 0, lengths: [])
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.05, alpha: 0.42)
                ctx.setLineWidth(2.0)
                ctx.beginPath()
                ctx.move(to: p0)
                ctx.addLine(to: p1)
                ctx.strokePath()

                ctx.setStrokeColor(red: 0.94, green: 0.94, blue: 0.96, alpha: 0.76)
                ctx.setLineWidth(1.0)
                ctx.beginPath()
                ctx.move(to: p0)
                ctx.addLine(to: p1)
                ctx.strokePath()
            }
        }

        ctx.setLineDash(phase: 0, lengths: [])
        for handle in overlay.perspective.handles {
            let p = canvasToView(CGPoint(x: handle.x, y: handle.y), viewSize: viewSize)
            let r: CGFloat = 6.5
            let circle = CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
            ctx.fillEllipse(in: circle)
            ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.07, alpha: 0.96)
            ctx.setLineWidth(1.8)
            ctx.strokeEllipse(in: circle)
            let dotR: CGFloat = 2.0
            let dot = CGRect(x: p.x - dotR, y: p.y - dotR, width: dotR * 2, height: dotR * 2)
            ctx.setFillColor(red: 0.08, green: 0.08, blue: 0.10, alpha: 1.0)
            ctx.fillEllipse(in: dot)
        }
        ctx.restoreGState()
    }

    private func drawSymmetryOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let sym = overlay.symmetry,
              sym.visible,
              let lines = sym.lines,
              !lines.isEmpty else { return }
        ctx.saveGState()
        ctx.setLineDash(phase: 0, lengths: [6.0, 4.0])
        for line in lines {
            let p0 = canvasToView(CGPoint(x: line.x0, y: line.y0), viewSize: viewSize)
            let p1 = canvasToView(CGPoint(x: line.x1, y: line.y1), viewSize: viewSize)
            ctx.setStrokeColor(red: 0.04, green: 0.06, blue: 0.09, alpha: 0.28)
            ctx.setLineWidth(2.4)
            ctx.beginPath()
            ctx.move(to: p0)
            ctx.addLine(to: p1)
            ctx.strokePath()

            ctx.setStrokeColor(red: 56.0 / 255.0, green: 189.0 / 255.0, blue: 248.0 / 255.0, alpha: 0.78)
            ctx.setLineWidth(1.4)
            ctx.beginPath()
            ctx.move(to: p0)
            ctx.addLine(to: p1)
            ctx.strokePath()
        }

        if let ax = sym.axisX, let ay = sym.axisY, ax.isFinite, ay.isFinite {
            ctx.setLineDash(phase: 0, lengths: [])
            let c = canvasToView(CGPoint(x: ax, y: ay), viewSize: viewSize)
            let r: CGFloat = 5.0
            let ring = CGRect(x: c.x - r, y: c.y - r, width: r * 2.0, height: r * 2.0)
            ctx.setStrokeColor(red: 0.04, green: 0.06, blue: 0.09, alpha: 0.36)
            ctx.setLineWidth(2.6)
            ctx.strokeEllipse(in: ring)
            ctx.setStrokeColor(red: 56.0 / 255.0, green: 189.0 / 255.0, blue: 248.0 / 255.0, alpha: 0.92)
            ctx.setLineWidth(1.5)
            ctx.strokeEllipse(in: ring)

            let arm: CGFloat = 3.0
            ctx.beginPath()
            ctx.move(to: CGPoint(x: c.x - arm, y: c.y))
            ctx.addLine(to: CGPoint(x: c.x + arm, y: c.y))
            ctx.move(to: CGPoint(x: c.x, y: c.y - arm))
            ctx.addLine(to: CGPoint(x: c.x, y: c.y + arm))
            ctx.strokePath()
        }
        ctx.restoreGState()
    }

    private func drawSelectionAnts(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard !overlay.selection_polygons.isEmpty else { return }
        ctx.saveGState()
        let path = CGMutablePath()
        for poly in overlay.selection_polygons where poly.count >= 2 {
            let first = canvasToView(CGPoint(x: poly[0][0], y: poly[0][1]), viewSize: viewSize)
            path.move(to: first)
            for idx in 1..<poly.count {
                let pt = canvasToView(CGPoint(x: poly[idx][0], y: poly[idx][1]), viewSize: viewSize)
                path.addLine(to: pt)
            }
            path.closeSubpath()
        }
        if let fillAlpha = overlay.selection_fill_alpha, fillAlpha > 0.0 {
            ctx.setFillColor(
                red: 138.0 / 255.0,
                green: 43.0 / 255.0,
                blue: 226.0 / 255.0,
                alpha: CGFloat(fillAlpha)
            )
            ctx.addPath(path)
            ctx.fillPath(using: .evenOdd)
        }

        ctx.setLineWidth(1.25)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.95)
        ctx.addPath(path)
        ctx.strokePath()

        ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.95)
        ctx.setLineDash(phase: marchingPhase, lengths: [6.0, 6.0])
        ctx.addPath(path)
        ctx.strokePath()
        ctx.restoreGState()
    }

    private func drawSelectionPreviewOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let sp = overlay.selection_preview else { return }
        ctx.saveGState()
        let rawPts: [CGPoint] = sp.points.compactMap { pair in
            guard pair.count >= 2 else { return nil }
            return CGPoint(x: pair[0], y: pair[1])
        }
        let hoverCanvasPt: CGPoint? = sp.hover.flatMap { h in
            h.count >= 2 ? CGPoint(x: h[0], y: h[1]) : nil
        }

        let shouldFill = sp.fill ?? true
        let isSubtract = sp.subtract ?? false
        if sp.shape == "lasso" {
            guard rawPts.count >= 2 else {
                ctx.restoreGState()
                return
            }
            let viewPts = rawPts.map { canvasToView($0, viewSize: viewSize) }
            let path = CGMutablePath()
            path.move(to: viewPts[0])
            for pt in viewPts.dropFirst() {
                path.addLine(to: pt)
            }
            if sp.closed {
                path.closeSubpath()
            }
            if shouldFill && viewPts.count >= 3 {
                let fillPath = CGMutablePath()
                fillPath.move(to: viewPts[0])
                for pt in viewPts.dropFirst() {
                    fillPath.addLine(to: pt)
                }
                fillPath.closeSubpath()
                if isSubtract {
                    ctx.setFillColor(red: 235.0 / 255.0, green: 68.0 / 255.0, blue: 90.0 / 255.0, alpha: 72.0 / 255.0)
                } else {
                    ctx.setFillColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 85.0 / 255.0)
                }
                ctx.addPath(fillPath)
                ctx.fillPath(using: .evenOdd)
            }
            ctx.setLineWidth(isSubtract ? 1.35 : 1.25)
            ctx.setLineDash(phase: 0, lengths: [])
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.95)
            ctx.addPath(path)
            ctx.strokePath()

            if isSubtract {
                ctx.setStrokeColor(red: 235.0 / 255.0, green: 68.0 / 255.0, blue: 90.0 / 255.0, alpha: 0.98)
            } else {
                ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.95)
            }
            ctx.setLineDash(phase: marchingPhase, lengths: [6.0, 6.0])
            ctx.addPath(path)
            ctx.strokePath()
        } else if sp.shape == "polygon" {
            var committedCount = rawPts.count
            if let hp = hoverCanvasPt, committedCount >= 2 {
                let last = rawPts[committedCount - 1]
                if abs(last.x - hp.x) < 1e-3 && abs(last.y - hp.y) < 1e-3 {
                    committedCount -= 1
                }
            }
            let viewPts = rawPts.map { canvasToView($0, viewSize: viewSize) }
            if shouldFill && viewPts.count >= 3 {
                let fillPath = CGMutablePath()
                fillPath.move(to: viewPts[0])
                for pt in viewPts.dropFirst() {
                    fillPath.addLine(to: pt)
                }
                fillPath.closeSubpath()
                ctx.setFillColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 85.0 / 255.0)
                ctx.addPath(fillPath)
                ctx.fillPath()
            }
            if committedCount >= 2 {
                let linePath = CGMutablePath()
                linePath.move(to: viewPts[0])
                for i in 1..<committedCount {
                    linePath.addLine(to: viewPts[i])
                }
                if sp.closed {
                    linePath.closeSubpath()
                }
                ctx.setLineWidth(1.5)
                ctx.setLineDash(phase: 0, lengths: [])
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.90)
                ctx.addPath(linePath)
                ctx.strokePath()

                ctx.setLineDash(phase: 0, lengths: [5.0, 4.0])
                ctx.setStrokeColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 0.98)
                ctx.addPath(linePath)
                ctx.strokePath()
            }
            if let hp = hoverCanvasPt, committedCount >= 1 {
                let pFrom = viewPts[committedCount - 1]
                let pHover = canvasToView(hp, viewSize: viewSize)
                ctx.setLineWidth(1.25)
                ctx.setLineDash(phase: 0, lengths: [])
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.85)
                ctx.beginPath()
                ctx.move(to: pFrom)
                ctx.addLine(to: pHover)
                ctx.strokePath()

                ctx.setLineDash(phase: 0, lengths: [5.0, 4.0])
                ctx.setStrokeColor(red: 172.0 / 255.0, green: 108.0 / 255.0, blue: 242.0 / 255.0, alpha: 0.96)
                ctx.beginPath()
                ctx.move(to: pFrom)
                ctx.addLine(to: pHover)
                ctx.strokePath()
            }
            ctx.setLineDash(phase: 0, lengths: [])
            for i in 0..<committedCount {
                let p = viewPts[i]
                let r: CGFloat = (i == 0) ? 4.0 : 3.0
                let dot = CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fillEllipse(in: dot)
                ctx.setStrokeColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 1.0)
                ctx.setLineWidth(1.5)
                ctx.strokeEllipse(in: dot)
            }
        } else {
            let polyCanvasPts: [CGPoint]
            if rawPts.count >= 3 {
                polyCanvasPts = rawPts
            } else if sp.bounds.count >= 4 {
                let x0 = sp.bounds[0], y0 = sp.bounds[1], x1 = sp.bounds[2], y1 = sp.bounds[3]
                polyCanvasPts = [
                    CGPoint(x: x0, y: y0),
                    CGPoint(x: x1, y: y0),
                    CGPoint(x: x1, y: y1),
                    CGPoint(x: x0, y: y1),
                ]
            } else {
                ctx.restoreGState()
                return
            }
            let viewPts = polyCanvasPts.map { canvasToView($0, viewSize: viewSize) }
            let path = CGMutablePath()
            path.move(to: viewPts[0])
            for pt in viewPts.dropFirst() {
                path.addLine(to: pt)
            }
            path.closeSubpath()

            if shouldFill {
                ctx.setFillColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 85.0 / 255.0)
                ctx.addPath(path)
                ctx.fillPath()
            }

            ctx.setLineWidth(1.5)
            ctx.setLineDash(phase: 0, lengths: [])
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.90)
            ctx.addPath(path)
            ctx.strokePath()

            ctx.setLineDash(phase: 0, lengths: [5.0, 4.0])
            ctx.setStrokeColor(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0, alpha: 0.98)
            ctx.addPath(path)
            ctx.strokePath()
        }
        ctx.restoreGState()
    }

    private func drawShapePreviewOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let sp = overlay.shape_preview else { return }
        ctx.saveGState()
        let argb = sp.color_argb
        let a = CGFloat((argb >> 24) & 0xFF) / 255.0
        let rCol = CGFloat((argb >> 16) & 0xFF) / 255.0
        let gCol = CGFloat((argb >> 8) & 0xFF) / 255.0
        let bCol = CGFloat(argb & 0xFF) / 255.0
        let strokeW = max(1.0, CGFloat(sp.stroke_width * zoom))
        let isLine = (sp.variant == "line")

        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        let viewPts: [CGPoint] = sp.points.compactMap { pair in
            guard pair.count >= 2 else { return nil }
            return canvasToView(CGPoint(x: pair[0], y: pair[1]), viewSize: viewSize)
        }

        if viewPts.count >= 2 {
            let path = CGMutablePath()
            path.move(to: viewPts[0])
            for pt in viewPts.dropFirst() {
                path.addLine(to: pt)
            }
            if !isLine {
                path.closeSubpath()
            }
            if !isLine && sp.filled {
                ctx.setFillColor(red: rCol, green: gCol, blue: bCol, alpha: max(0.25, a * 0.78))
                ctx.addPath(path)
                ctx.fillPath()
                ctx.setStrokeColor(red: rCol, green: gCol, blue: bCol, alpha: max(0.6, a))
                ctx.setLineWidth(1.25)
                ctx.addPath(path)
                ctx.strokePath()
            } else {
                ctx.setStrokeColor(red: rCol, green: gCol, blue: bCol, alpha: max(0.55, a * 0.90))
                ctx.setLineWidth(strokeW)
                ctx.addPath(path)
                ctx.strokePath()
            }
        } else if isLine && sp.start.count >= 2 && sp.end.count >= 2 {
            let p0 = canvasToView(CGPoint(x: sp.start[0], y: sp.start[1]), viewSize: viewSize)
            let p1 = canvasToView(CGPoint(x: sp.end[0], y: sp.end[1]), viewSize: viewSize)
            ctx.setStrokeColor(red: rCol, green: gCol, blue: bCol, alpha: max(0.55, a * 0.90))
            ctx.setLineWidth(strokeW)
            ctx.beginPath()
            ctx.move(to: p0)
            ctx.addLine(to: p1)
            ctx.strokePath()
        }
        ctx.restoreGState()
    }

    private func drawPerspectivePenPreviewOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let pp = overlay.perspective_pen_preview,
              pp.anchor.count >= 2,
              pp.snapped.count >= 2 else { return }
        ctx.saveGState()
        let pAnchor = canvasToView(CGPoint(x: pp.anchor[0], y: pp.anchor[1]), viewSize: viewSize)
        let pEnd = canvasToView(CGPoint(x: pp.snapped[0], y: pp.snapped[1]), viewSize: viewSize)
        let lr: CGFloat = pp.valid ? (52.0 / 255.0) : (248.0 / 255.0)
        let lg: CGFloat = pp.valid ? (211.0 / 255.0) : (113.0 / 255.0)
        let lb: CGFloat = pp.valid ? (153.0 / 255.0) : (113.0 / 255.0)

        ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.55)
        ctx.setLineWidth(3.2)
        ctx.beginPath()
        ctx.move(to: pAnchor)
        ctx.addLine(to: pEnd)
        ctx.strokePath()

        ctx.setStrokeColor(red: lr, green: lg, blue: lb, alpha: 0.96)
        ctx.setLineWidth(1.75)
        ctx.beginPath()
        ctx.move(to: pAnchor)
        ctx.addLine(to: pEnd)
        ctx.strokePath()

        let ar: CGFloat = 5.5
        let anchorRect = CGRect(x: pAnchor.x - ar, y: pAnchor.y - ar, width: ar * 2, height: ar * 2)
        ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
        ctx.fillEllipse(in: anchorRect)
        ctx.setStrokeColor(red: lr, green: lg, blue: lb, alpha: 0.96)
        ctx.setLineWidth(2.0)
        ctx.strokeEllipse(in: anchorRect)

        let er: CGFloat = 3.5
        let endRect = CGRect(x: pEnd.x - er, y: pEnd.y - er, width: er * 2, height: er * 2)
        ctx.setFillColor(red: lr, green: lg, blue: lb, alpha: 0.96)
        ctx.fillEllipse(in: endRect)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.95)
        ctx.setLineWidth(1.2)
        ctx.strokeEllipse(in: endRect)
        ctx.restoreGState()
    }

    private func drawFreeTransformOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let ft = overlay.free_transform, ft.active, ft.corners.count == 4 else { return }
        ctx.saveGState()
        let pts = ft.corners.map { canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize) }
        let quad = CGMutablePath()
        quad.move(to: pts[0])
        quad.addLine(to: pts[1])
        quad.addLine(to: pts[2])
        quad.addLine(to: pts[3])
        quad.closeSubpath()

        // High-contrast monochrome frame: 1px black outer contour + crisp white solid line
        ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.90)
        ctx.setLineWidth(3.0)
        ctx.addPath(quad)
        ctx.strokePath()

        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
        ctx.setLineWidth(1.25)
        ctx.addPath(quad)
        ctx.strokePath()

        for handle in ft.handles {
            let hp = canvasToView(CGPoint(x: handle.x, y: handle.y), viewSize: viewSize)
            let isRotation = handle.kind == "Rotation"
            let r: CGFloat = isRotation ? 6.0 : 4.5
            let box = CGRect(x: hp.x - r, y: hp.y - r, width: r * 2, height: r * 2)
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
            ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.07, alpha: 0.96)
            ctx.setLineWidth(1.5)
            if isRotation {
                ctx.fillEllipse(in: box)
                ctx.strokeEllipse(in: box)
                let dotR: CGFloat = 1.8
                let dot = CGRect(x: hp.x - dotR, y: hp.y - dotR, width: dotR * 2, height: dotR * 2)
                ctx.setFillColor(red: 0.05, green: 0.05, blue: 0.07, alpha: 1.0)
                ctx.fillEllipse(in: dot)
            } else {
                ctx.fill(box)
                ctx.stroke(box)
            }
        }
        ctx.restoreGState()
    }

    private func drawScene3dGizmoOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let gz = overlay.scene3d_gizmo,
              gz.active,
              gz.center.count >= 2,
              gz.axes.x.count >= 2,
              gz.axes.y.count >= 2,
              gz.axes.z.count >= 2 else { return }

        ctx.saveGState()
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        let cPt = canvasToView(CGPoint(x: gz.center[0], y: gz.center[1]), viewSize: viewSize)
        let xPt = canvasToView(CGPoint(x: gz.axes.x[0], y: gz.axes.x[1]), viewSize: viewSize)
        let yPt = canvasToView(CGPoint(x: gz.axes.y[0], y: gz.axes.y[1]), viewSize: viewSize)
        let zPt = canvasToView(CGPoint(x: gz.axes.z[0], y: gz.axes.z[1]), viewSize: viewSize)

        let mode = gz.mode ?? "rotate"
        let isScale = mode == "scale"
        let isTranslate = mode == "translate"
        let isRotate = !isScale && !isTranslate

        if isRotate {
            let rx = hypot(xPt.x - cPt.x, xPt.y - cPt.y)
            let ry = hypot(yPt.x - cPt.x, yPt.y - cPt.y)
            let rz = hypot(zPt.x - cPt.x, zPt.y - cPt.y)
            let ringR = max(24.0, max(rx, max(ry, rz)))
            let ringRect = CGRect(x: cPt.x - ringR, y: cPt.y - ringR, width: ringR * 2, height: ringR * 2)
            ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.45)
            ctx.setLineWidth(2.8)
            ctx.strokeEllipse(in: ringRect)
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.35)
            ctx.setLineWidth(1.25)
            ctx.strokeEllipse(in: ringRect)
        }

        let axes: [(key: String, end: CGPoint, r: CGFloat, g: CGFloat, b: CGFloat)] = [
            ("x", xPt, 1.0, 77.0 / 255.0, 90.0 / 255.0),
            ("y", yPt, 56.0 / 255.0, 217.0 / 255.0, 122.0 / 255.0),
            ("z", zPt, 77.0 / 255.0, 163.0 / 255.0, 1.0),
        ]

        for axis in axes {
            let isActive = gz.active_axis == axis.key
            let ep = axis.end
            let lineW: CGFloat = isActive ? 3.8 : 2.2
            let alpha: CGFloat = isActive ? 1.0 : 0.90

            ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.72)
            ctx.setLineWidth(lineW + 2.0)
            ctx.move(to: cPt)
            ctx.addLine(to: ep)
            ctx.strokePath()

            ctx.setStrokeColor(red: axis.r, green: axis.g, blue: axis.b, alpha: alpha)
            ctx.setLineWidth(lineW)
            ctx.move(to: cPt)
            ctx.addLine(to: ep)
            ctx.strokePath()

            let dx = ep.x - cPt.x
            let dy = ep.y - cPt.y
            let len = hypot(dx, dy)
            let ux: CGFloat = len > 1e-3 ? dx / len : 1.0
            let uy: CGFloat = len > 1e-3 ? dy / len : 0.0
            let nx: CGFloat = -uy
            let ny: CGFloat = ux

            if isScale {
                let hs: CGFloat = isActive ? 6.0 : 4.5
                let box = CGRect(x: ep.x - hs, y: ep.y - hs, width: hs * 2, height: hs * 2)
                ctx.setFillColor(red: axis.r, green: axis.g, blue: axis.b, alpha: alpha)
                ctx.fill(box)
                if isActive {
                    ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                } else {
                    ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.95)
                }
                ctx.setLineWidth(1.4)
                ctx.stroke(box)
            } else if isTranslate {
                let ahLen: CGFloat = isActive ? 13.0 : 10.5
                let ahHalfW: CGFloat = isActive ? 5.8 : 4.6
                let tip = CGPoint(x: ep.x + ux * (ahLen * 0.45), y: ep.y + uy * (ahLen * 0.45))
                let baseL = CGPoint(x: ep.x - ux * (ahLen * 0.55) + nx * ahHalfW, y: ep.y - uy * (ahLen * 0.55) + ny * ahHalfW)
                let baseR = CGPoint(x: ep.x - ux * (ahLen * 0.55) - nx * ahHalfW, y: ep.y - uy * (ahLen * 0.55) - ny * ahHalfW)
                let tri = CGMutablePath()
                tri.move(to: tip)
                tri.addLine(to: baseL)
                tri.addLine(to: baseR)
                tri.closeSubpath()
                ctx.setFillColor(red: axis.r, green: axis.g, blue: axis.b, alpha: alpha)
                ctx.addPath(tri)
                ctx.fillPath()
                if isActive {
                    ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                } else {
                    ctx.setStrokeColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.90)
                }
                ctx.setLineWidth(1.25)
                ctx.addPath(tri)
                ctx.strokePath()
            } else {
                let hr: CGFloat = isActive ? 6.8 : 5.2
                let handleRect = CGRect(x: ep.x - hr, y: ep.y - hr, width: hr * 2, height: hr * 2)
                ctx.setFillColor(red: 0.06, green: 0.06, blue: 0.09, alpha: 0.85)
                ctx.fillEllipse(in: handleRect)
                ctx.setStrokeColor(red: axis.r, green: axis.g, blue: axis.b, alpha: alpha)
                ctx.setLineWidth(isActive ? 2.8 : 2.1)
                ctx.strokeEllipse(in: handleRect)
                let dr: CGFloat = isActive ? 2.4 : 1.8
                let dotRect = CGRect(x: ep.x - dr, y: ep.y - dr, width: dr * 2, height: dr * 2)
                if isActive {
                    ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                } else {
                    ctx.setFillColor(red: axis.r, green: axis.g, blue: axis.b, alpha: alpha)
                }
                ctx.fillEllipse(in: dotRect)
            }
        }

        // White origin ring
        let or: CGFloat = 5.5
        let originRect = CGRect(x: cPt.x - or, y: cPt.y - or, width: or * 2, height: or * 2)
        ctx.setFillColor(red: 0.05, green: 0.05, blue: 0.08, alpha: 0.82)
        ctx.fillEllipse(in: originRect)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.98)
        ctx.setLineWidth(2.0)
        ctx.strokeEllipse(in: originRect)
        let cd: CGFloat = 1.8
        ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.98)
        ctx.fillEllipse(in: CGRect(x: cPt.x - cd, y: cPt.y - cd, width: cd * 2, height: cd * 2))

        ctx.restoreGState()
    }

    private func drawBucketPlaidDragPreviewOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let bp = overlay.bucket_plaid_drag_preview,
              bp.origin_x.isFinite,
              bp.origin_y.isFinite else { return }

        ctx.saveGState()
        let curX = (bp.current_x?.isFinite == true) ? bp.current_x! : bp.origin_x
        let curY = (bp.current_y?.isFinite == true) ? bp.current_y! : bp.origin_y
        let oPt = canvasToView(CGPoint(x: bp.origin_x, y: bp.origin_y), viewSize: viewSize)
        let cPt = canvasToView(CGPoint(x: curX, y: curY), viewSize: viewSize)

        if bp.dragged == true {
            let rad = (bp.angle_deg ?? 0.0) * Double.pi / 180.0
            let ux = cos(rad)
            let uy = sin(rad)
            let vx = -uy
            let vy = ux
            let tile = max(4.0, bp.tile_size ?? 64.0)
            let uEnd = canvasToView(
                CGPoint(x: bp.origin_x + ux * tile, y: bp.origin_y + uy * tile),
                viewSize: viewSize
            )
            let vEnd = canvasToView(
                CGPoint(x: bp.origin_x + vx * tile, y: bp.origin_y + vy * tile),
                viewSize: viewSize
            )
            let uvEnd = canvasToView(
                CGPoint(x: bp.origin_x + (ux + vx) * tile, y: bp.origin_y + (uy + vy) * tile),
                viewSize: viewSize
            )

            // Subtle dashed opposite edges to frame one exact repeat cell.
            ctx.setLineCap(.butt)
            ctx.setLineDash(phase: 0, lengths: [4.0, 4.0])
            ctx.beginPath()
            ctx.move(to: uEnd)
            ctx.addLine(to: uvEnd)
            ctx.addLine(to: vEnd)
            ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.42)
            ctx.setLineWidth(2.0)
            ctx.strokePath()

            ctx.beginPath()
            ctx.move(to: uEnd)
            ctx.addLine(to: uvEnd)
            ctx.addLine(to: vEnd)
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.62)
            ctx.setLineWidth(1.0)
            ctx.strokePath()

            // Primary warp/weft unit period bars from origin.
            ctx.setLineDash(phase: 0, lengths: [])
            ctx.setLineCap(.round)
            for endPt in [uEnd, vEnd] {
                ctx.beginPath()
                ctx.move(to: oPt)
                ctx.addLine(to: endPt)
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.62)
                ctx.setLineWidth(2.6)
                ctx.strokePath()

                ctx.beginPath()
                ctx.move(to: oPt)
                ctx.addLine(to: endPt)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.88)
                ctx.setLineWidth(1.3)
                ctx.strokePath()
            }

            // Direction guide line from origin to current cursor.
            ctx.beginPath()
            ctx.move(to: oPt)
            ctx.addLine(to: cPt)
            ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.68)
            ctx.setLineWidth(3.0)
            ctx.strokePath()

            ctx.beginPath()
            ctx.move(to: oPt)
            ctx.addLine(to: cPt)
            ctx.setStrokeColor(red: 0.24, green: 0.68, blue: 1.0, alpha: 0.96)
            ctx.setLineWidth(1.6)
            ctx.strokePath()

            // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
            if bp.scale_unlocked == true {
                let hr: CGFloat = 6.2
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.78)
                ctx.setLineWidth(2.0)
                ctx.strokeEllipse(in: CGRect(x: cPt.x - hr, y: cPt.y - hr, width: hr * 2, height: hr * 2))

                let dr: CGFloat = 5.0
                let dotRect = CGRect(x: cPt.x - dr, y: cPt.y - dr, width: dr * 2, height: dr * 2)
                ctx.setFillColor(red: 0.24, green: 0.68, blue: 1.0, alpha: 0.96)
                ctx.fillEllipse(in: dotRect)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
                ctx.setLineWidth(1.4)
                ctx.strokeEllipse(in: dotRect)
            } else {
                let rr: CGFloat = 5.2
                let ringRect = CGRect(x: cPt.x - rr, y: cPt.y - rr, width: rr * 2, height: rr * 2)
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.78)
                ctx.setLineWidth(2.6)
                ctx.strokeEllipse(in: ringRect)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
                ctx.setLineWidth(1.5)
                ctx.strokeEllipse(in: ringRect)
            }
        }

        // Origin dual-contrast anchor ring (visible on both dark and light artwork).
        let orR: CGFloat = 6.0
        let originRect = CGRect(x: oPt.x - orR, y: oPt.y - orR, width: orR * 2, height: orR * 2)
        ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.78)
        ctx.setLineWidth(2.8)
        ctx.strokeEllipse(in: originRect)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
        ctx.setLineWidth(1.5)
        ctx.strokeEllipse(in: originRect)
        let dotR: CGFloat = 2.0
        ctx.setFillColor(red: 0.24, green: 0.68, blue: 1.0, alpha: 0.96)
        ctx.fillEllipse(in: CGRect(x: oPt.x - dotR, y: oPt.y - dotR, width: dotR * 2, height: dotR * 2))

        ctx.restoreGState()
    }

    private func drawCurvePenOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        let hasLegacy = !overlay.curve_points.isEmpty
        let activeCurve = overlay.curve_pen?.active == true
        guard hasLegacy || activeCurve else { return }
        ctx.saveGState()

        if hasLegacy {
            let pts = overlay.curve_points.map {
                canvasToView(CGPoint(x: $0.x, y: $0.y), viewSize: viewSize)
            }
            if pts.count >= 2 {
                let path = CGMutablePath()
                path.move(to: pts[0])
                for pt in pts.dropFirst() {
                    path.addLine(to: pt)
                }
                ctx.setStrokeColor(red: 0.04, green: 0.04, blue: 0.06, alpha: 0.88)
                ctx.setLineWidth(2.8)
                ctx.addPath(path)
                ctx.strokePath()

                ctx.setStrokeColor(red: 250.0 / 255.0, green: 122.0 / 255.0, blue: 46.0 / 255.0, alpha: 0.96)
                ctx.setLineWidth(1.5)
                ctx.addPath(path)
                ctx.strokePath()
            }
            for pt in pts {
                let r: CGFloat = 4.0
                let rect = CGRect(x: pt.x - r, y: pt.y - r, width: r * 2, height: r * 2)
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.setStrokeColor(red: 250.0 / 255.0, green: 122.0 / 255.0, blue: 46.0 / 255.0, alpha: 0.96)
                ctx.setLineWidth(1.5)
                ctx.fillEllipse(in: rect)
                ctx.strokeEllipse(in: rect)
            }
        }

        if let cp = overlay.curve_pen, cp.active {
            let previewPts: [CGPoint] = cp.preview_points.compactMap { pair in
                guard pair.count >= 2 else { return nil }
                return canvasToView(CGPoint(x: pair[0], y: pair[1]), viewSize: viewSize)
            }
            if previewPts.count >= 2 {
                let path = CGMutablePath()
                path.move(to: previewPts[0])
                for pt in previewPts.dropFirst() {
                    path.addLine(to: pt)
                }
                ctx.setLineCap(.round)
                ctx.setLineJoin(.round)
                ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.60)
                ctx.setLineWidth(3.2)
                ctx.addPath(path)
                ctx.strokePath()

                ctx.setStrokeColor(red: 250.0 / 255.0, green: 122.0 / 255.0, blue: 46.0 / 255.0, alpha: 0.98)
                ctx.setLineWidth(1.75)
                ctx.addPath(path)
                ctx.strokePath()
            }

            let anchorPt: CGPoint? = cp.anchor.flatMap { $0.count >= 2 ? canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize) : nil }
            let endPt: CGPoint? = cp.end.flatMap { $0.count >= 2 ? canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize) : nil }
            let controlPt: CGPoint? = cp.control.flatMap { $0.count >= 2 ? canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize) : nil }

            if let ctrl = controlPt {
                ctx.setLineDash(phase: 0, lengths: [4.0, 3.0])
                ctx.setStrokeColor(red: 56.0 / 255.0, green: 189.0 / 255.0, blue: 248.0 / 255.0, alpha: 0.88)
                ctx.setLineWidth(1.1)
                if let anc = anchorPt {
                    ctx.beginPath()
                    ctx.move(to: anc)
                    ctx.addLine(to: ctrl)
                    ctx.strokePath()
                }
                if let end = endPt {
                    ctx.beginPath()
                    ctx.move(to: end)
                    ctx.addLine(to: ctrl)
                    ctx.strokePath()
                }
                ctx.setLineDash(phase: 0, lengths: [])
                let box = CGRect(x: ctrl.x - 3.5, y: ctrl.y - 3.5, width: 7.0, height: 7.0)
                ctx.setFillColor(red: 56.0 / 255.0, green: 189.0 / 255.0, blue: 248.0 / 255.0, alpha: 1.0)
                ctx.fill(box)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.setLineWidth(1.2)
                ctx.stroke(box)
            }

            let drawNode: (CGPoint) -> Void = { p in
                let r: CGFloat = 4.5
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fillEllipse(in: rect)
                ctx.setStrokeColor(red: 250.0 / 255.0, green: 122.0 / 255.0, blue: 46.0 / 255.0, alpha: 1.0)
                ctx.setLineWidth(1.6)
                ctx.strokeEllipse(in: rect)
            }
            if let anc = anchorPt { drawNode(anc) }
            if let end = endPt { drawNode(end) }
        }
        ctx.restoreGState()
    }

    private func drawVectorPenOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let vp = overlay.vector_pen, vp.active else { return }
        ctx.saveGState()
        ctx.setShouldAntialias(true)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        let psBlueR: CGFloat = 30.0 / 255.0
        let psBlueG: CGFloat = 136.0 / 255.0
        let psBlueB: CGFloat = 229.0 / 255.0

        // 1. Main path curve (contrast halo + PS blue solid stroke)
        let curvePts: [CGPoint] = vp.curve_points.compactMap { pair in
            guard pair.count >= 2 else { return nil }
            return canvasToView(CGPoint(x: pair[0], y: pair[1]), viewSize: viewSize)
        }
        if curvePts.count >= 2 {
            let path = CGMutablePath()
            path.move(to: curvePts[0])
            for pt in curvePts.dropFirst() {
                path.addLine(to: pt)
            }
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.55)
            ctx.setLineWidth(2.6)
            ctx.addPath(path)
            ctx.strokePath()

            ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
            ctx.setLineWidth(1.5)
            ctx.addPath(path)
            ctx.strokePath()
        }

        // 2. Rubber-band live preview curve (dashed PS blue)
        let rubberPts: [CGPoint] = vp.rubber_points.compactMap { pair in
            guard pair.count >= 2 else { return nil }
            return canvasToView(CGPoint(x: pair[0], y: pair[1]), viewSize: viewSize)
        }
        if rubberPts.count >= 2 {
            let path = CGMutablePath()
            path.move(to: rubberPts[0])
            for pt in rubberPts.dropFirst() {
                path.addLine(to: pt)
            }
            ctx.setLineDash(phase: 0, lengths: [5.0, 4.0])
            ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 0.78)
            ctx.setLineWidth(1.3)
            ctx.addPath(path)
            ctx.strokePath()
            ctx.setLineDash(phase: 0, lengths: [])
        }

        // 3. Bezier control handles (lines + circular knobs)
        let drawHandle: (CGPoint, CGPoint) -> Void = { anchorPt, handlePt in
            ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 0.85)
            ctx.setLineWidth(1.0)
            ctx.beginPath()
            ctx.move(to: anchorPt)
            ctx.addLine(to: handlePt)
            ctx.strokePath()

            let r: CGFloat = 3.2
            let rect = CGRect(x: handlePt.x - r, y: handlePt.y - r, width: r * 2.0, height: r * 2.0)
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
            ctx.fillEllipse(in: rect)
            ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
            ctx.setLineWidth(1.3)
            ctx.strokeEllipse(in: rect)
        }

        for anchor in vp.anchors {
            guard anchor.pos.count >= 2 else { continue }
            let posPt = canvasToView(CGPoint(x: anchor.pos[0], y: anchor.pos[1]), viewSize: viewSize)
            if let hIn = anchor.handleIn, hIn.count >= 2 {
                let inPt = canvasToView(CGPoint(x: hIn[0], y: hIn[1]), viewSize: viewSize)
                drawHandle(posPt, inPt)
            }
            if let hOut = anchor.handleOut, hOut.count >= 2 {
                let outPt = canvasToView(CGPoint(x: hOut[0], y: hOut[1]), viewSize: viewSize)
                drawHandle(posPt, outPt)
            }
        }

        // 4. Anchor squares (drawn above control handles)
        ctx.setLineCap(.butt)
        ctx.setLineJoin(.miter)
        for anchor in vp.anchors {
            guard anchor.pos.count >= 2 else { continue }
            let posPt = canvasToView(CGPoint(x: anchor.pos[0], y: anchor.pos[1]), viewSize: viewSize)
            let half: CGFloat = 3.0
            let box = CGRect(x: posPt.x - half, y: posPt.y - half, width: half * 2.0, height: half * 2.0)
            if anchor.selected {
                ctx.setFillColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
                ctx.fill(box)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.setLineWidth(1.2)
                ctx.stroke(box)
            } else {
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fill(box)
                ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
                ctx.setLineWidth(1.4)
                ctx.stroke(box)
            }
        }

        // 5. Hover interaction feedback
        if let hoverKind = vp.hover_kind,
           hoverKind != "none",
           let hp = vp.hover_point,
           hp.count >= 2 {
            let p = canvasToView(CGPoint(x: hp[0], y: hp[1]), viewSize: viewSize)
            switch hoverKind {
            case "close":
                let r: CGFloat = 7.5
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2.0, height: r * 2.0)
                ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
                ctx.setLineWidth(1.8)
                ctx.strokeEllipse(in: rect)
            case "add":
                let r: CGFloat = 4.5
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2.0, height: r * 2.0)
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fillEllipse(in: rect)
                ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 1.0)
                ctx.setLineWidth(1.3)
                ctx.strokeEllipse(in: rect)
                let arm: CGFloat = 2.2
                ctx.setLineCap(.round)
                ctx.setLineWidth(1.2)
                ctx.beginPath()
                ctx.move(to: CGPoint(x: p.x - arm, y: p.y))
                ctx.addLine(to: CGPoint(x: p.x + arm, y: p.y))
                ctx.move(to: CGPoint(x: p.x, y: p.y - arm))
                ctx.addLine(to: CGPoint(x: p.x, y: p.y + arm))
                ctx.strokePath()
            case "delete":
                let r: CGFloat = 7.0
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2.0, height: r * 2.0)
                ctx.setStrokeColor(red: 229.0 / 255.0, green: 57.0 / 255.0, blue: 53.0 / 255.0, alpha: 1.0)
                ctx.setLineWidth(1.8)
                ctx.strokeEllipse(in: rect)
            case "convert":
                let r: CGFloat = 7.0
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2.0, height: r * 2.0)
                ctx.setStrokeColor(red: 251.0 / 255.0, green: 140.0 / 255.0, blue: 0.0 / 255.0, alpha: 1.0)
                ctx.setLineWidth(1.8)
                ctx.strokeEllipse(in: rect)
            case "select":
                let r: CGFloat = 6.5
                let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2.0, height: r * 2.0)
                ctx.setFillColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 0.28)
                ctx.fillEllipse(in: rect)
                ctx.setStrokeColor(red: psBlueR, green: psBlueG, blue: psBlueB, alpha: 0.85)
                ctx.setLineWidth(1.2)
                ctx.strokeEllipse(in: rect)
            default:
                break
            }
        }

        ctx.restoreGState()
    }

    private func drawTextHoverOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let th = overlay.text_hover else { return }
        let viewCorners: [CGPoint]
        if let rawCorners = th.corners,
           rawCorners.count == 4,
           rawCorners.allSatisfy({ $0.count >= 2 }) {
            viewCorners = rawCorners.map {
                canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize)
            }
        } else if th.bounds.count >= 4 {
            let x0 = th.bounds[0], y0 = th.bounds[1], x1 = th.bounds[2], y1 = th.bounds[3]
            viewCorners = [
                canvasToView(CGPoint(x: x0, y: y0), viewSize: viewSize),
                canvasToView(CGPoint(x: x1, y: y0), viewSize: viewSize),
                canvasToView(CGPoint(x: x1, y: y1), viewSize: viewSize),
                canvasToView(CGPoint(x: x0, y: y1), viewSize: viewSize),
            ]
        } else {
            return
        }

        ctx.saveGState()
        let box = CGMutablePath()
        box.move(to: viewCorners[0])
        box.addLine(to: viewCorners[1])
        box.addLine(to: viewCorners[2])
        box.addLine(to: viewCorners[3])
        box.closeSubpath()

        ctx.setLineDash(phase: 0, lengths: [])
        ctx.setLineJoin(.miter)
        ctx.setLineWidth(2.2)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.72)
        ctx.addPath(box)
        ctx.strokePath()

        ctx.setLineWidth(1.0)
        ctx.setStrokeColor(red: 56.0 / 255.0, green: 189.0 / 255.0, blue: 248.0 / 255.0, alpha: 0.96)
        ctx.addPath(box)
        ctx.strokePath()
        ctx.restoreGState()
    }

    private func drawTextPreviewOverlay(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard let tp = overlay.text_preview, tp.active else { return }

        ctx.saveGState()

        // 1. Live rubber-band creation box when dragging to create an area text box
        if let cb = tp.creating_box, cb.count >= 4 {
            let cx0 = cb[0], cy0 = cb[1], cx1 = cb[2], cy1 = cb[3]
            let cPts = [
                canvasToView(CGPoint(x: cx0, y: cy0), viewSize: viewSize),
                canvasToView(CGPoint(x: cx1, y: cy0), viewSize: viewSize),
                canvasToView(CGPoint(x: cx1, y: cy1), viewSize: viewSize),
                canvasToView(CGPoint(x: cx0, y: cy1), viewSize: viewSize),
            ]
            let createPath = CGMutablePath()
            createPath.move(to: cPts[0])
            createPath.addLine(to: cPts[1])
            createPath.addLine(to: cPts[2])
            createPath.addLine(to: cPts[3])
            createPath.closeSubpath()

            ctx.setFillColor(red: 59.0 / 255.0, green: 130.0 / 255.0, blue: 246.0 / 255.0, alpha: 0.10)
            ctx.addPath(createPath)
            ctx.fillPath()

            ctx.setLineDash(phase: 0, lengths: [])
            ctx.setLineWidth(2.0)
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.88)
            ctx.addPath(createPath)
            ctx.strokePath()

            ctx.setLineDash(phase: 0, lengths: [5.0, 4.0])
            ctx.setLineWidth(1.25)
            ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 0.98)
            ctx.addPath(createPath)
            ctx.strokePath()
        }

        // Resolve 4 view-space corners (prefer rotated `corners`, fallback to `bounds`)
        let viewCorners: [CGPoint]
        if let rawCorners = tp.corners,
           rawCorners.count == 4,
           rawCorners.allSatisfy({ $0.count >= 2 }) {
            viewCorners = rawCorners.map {
                canvasToView(CGPoint(x: $0[0], y: $0[1]), viewSize: viewSize)
            }
        } else if tp.bounds.count >= 4 {
            let x0 = tp.bounds[0], y0 = tp.bounds[1], x1 = tp.bounds[2], y1 = tp.bounds[3]
            viewCorners = [
                canvasToView(CGPoint(x: x0, y: y0), viewSize: viewSize),
                canvasToView(CGPoint(x: x1, y: y0), viewSize: viewSize),
                canvasToView(CGPoint(x: x1, y: y1), viewSize: viewSize),
                canvasToView(CGPoint(x: x0, y: y1), viewSize: viewSize),
            ]
        } else {
            ctx.restoreGState()
            return
        }

        // 2. Multi-line / multi-column selection quads (rotated-aware translucent Photoshop blue)
        if let quads = tp.selection_quads, !quads.isEmpty {
            ctx.setFillColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 0.28)
            for quad in quads where quad.count == 4 && quad.allSatisfy({ $0.count >= 2 }) {
                let qp0 = canvasToView(CGPoint(x: quad[0][0], y: quad[0][1]), viewSize: viewSize)
                let qp1 = canvasToView(CGPoint(x: quad[1][0], y: quad[1][1]), viewSize: viewSize)
                let qp2 = canvasToView(CGPoint(x: quad[2][0], y: quad[2][1]), viewSize: viewSize)
                let qp3 = canvasToView(CGPoint(x: quad[3][0], y: quad[3][1]), viewSize: viewSize)
                let selPath = CGMutablePath()
                selPath.move(to: qp0)
                selPath.addLine(to: qp1)
                selPath.addLine(to: qp2)
                selPath.addLine(to: qp3)
                selPath.closeSubpath()
                ctx.addPath(selPath)
                ctx.fillPath()
            }
        }

        // 3. Text box boundary frame (subtle fill + soft white under-stroke + crisp dashed accent)
        let box = CGMutablePath()
        box.move(to: viewCorners[0])
        box.addLine(to: viewCorners[1])
        box.addLine(to: viewCorners[2])
        box.addLine(to: viewCorners[3])
        box.closeSubpath()

        let isBoxMode = tp.is_box_mode ?? false
        if isBoxMode {
            ctx.setFillColor(red: 59.0 / 255.0, green: 130.0 / 255.0, blue: 246.0 / 255.0, alpha: 0.03)
            ctx.addPath(box)
            ctx.fillPath()
        }

        ctx.setLineJoin(.miter)
        ctx.setLineDash(phase: 0, lengths: [])
        ctx.setLineWidth(isBoxMode ? 2.0 : 1.6)
        ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: isBoxMode ? 0.88 : 0.80)
        ctx.addPath(box)
        ctx.strokePath()

        if isBoxMode {
            ctx.setLineDash(phase: 0, lengths: [6.0, 3.0])
            ctx.setLineWidth(1.2)
            ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 0.96)
        } else {
            ctx.setLineDash(phase: 0, lengths: [4.0, 4.0])
            ctx.setLineWidth(1.0)
            ctx.setStrokeColor(red: 59.0 / 255.0, green: 130.0 / 255.0, blue: 246.0 / 255.0, alpha: 0.88)
        }
        ctx.addPath(box)
        ctx.strokePath()

        // 4. IME preedit underlines (thin white halo + 2.0pt crisp accent line)
        if let underlines = tp.preedit_underlines, !underlines.isEmpty {
            ctx.setLineDash(phase: 0, lengths: [])
            ctx.setLineCap(.round)
            for seg in underlines where seg.count >= 2 && seg[0].count >= 2 && seg[1].count >= 2 {
                let u0 = canvasToView(CGPoint(x: seg[0][0], y: seg[0][1]), viewSize: viewSize)
                let u1 = canvasToView(CGPoint(x: seg[1][0], y: seg[1][1]), viewSize: viewSize)
                ctx.setLineWidth(3.2)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.86)
                ctx.beginPath()
                ctx.move(to: u0)
                ctx.addLine(to: u1)
                ctx.strokePath()

                ctx.setLineWidth(2.0)
                ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 0.98)
                ctx.beginPath()
                ctx.move(to: u0)
                ctx.addLine(to: u1)
                ctx.strokePath()
            }
        }

        // 5. 8+1 vector transform handles (square scale handles + stalked circular rotation handle)
        ctx.setLineDash(phase: 0, lengths: [])
        ctx.setLineCap(.butt)
        if let handles = tp.handles, !handles.isEmpty {
            let topMid = CGPoint(
                x: (viewCorners[0].x + viewCorners[1].x) * 0.5,
                y: (viewCorners[0].y + viewCorners[1].y) * 0.5
            )
            // Draw rotation stem first so handles render cleanly on top
            if let rotHandle = handles.first(where: { $0.kind == "rotate" }), rotHandle.pos.count >= 2 {
                let rp = canvasToView(CGPoint(x: rotHandle.pos[0], y: rotHandle.pos[1]), viewSize: viewSize)
                ctx.setLineWidth(2.4)
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.84)
                ctx.beginPath()
                ctx.move(to: topMid)
                ctx.addLine(to: rp)
                ctx.strokePath()

                ctx.setLineWidth(1.1)
                ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 0.94)
                ctx.beginPath()
                ctx.move(to: topMid)
                ctx.addLine(to: rp)
                ctx.strokePath()
            }

            for handle in handles where handle.pos.count >= 2 {
                let hp = canvasToView(CGPoint(x: handle.pos[0], y: handle.pos[1]), viewSize: viewSize)
                if handle.kind == "rotate" {
                    let r: CGFloat = 4.5
                    let circle = CGRect(x: hp.x - r, y: hp.y - r, width: r * 2.0, height: r * 2.0)
                    ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                    ctx.fillEllipse(in: circle)
                    ctx.setLineWidth(1.4)
                    ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 1.0)
                    ctx.strokeEllipse(in: circle)

                    let dotR: CGFloat = 1.4
                    let dot = CGRect(x: hp.x - dotR, y: hp.y - dotR, width: dotR * 2.0, height: dotR * 2.0)
                    ctx.setFillColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 1.0)
                    ctx.fillEllipse(in: dot)
                } else {
                    let size: CGFloat = 7.0
                    let half = size * 0.5
                    let rect = CGRect(x: hp.x - half, y: hp.y - half, width: size, height: size)
                    ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                    ctx.fill(rect)
                    ctx.setLineWidth(1.3)
                    ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 1.0)
                    ctx.stroke(rect)
                }
            }
        } else {
            // Legacy fallback: 4 corner handles
            ctx.setLineWidth(1.3)
            for corner in viewCorners {
                let rect = CGRect(x: corner.x - 3.5, y: corner.y - 3.5, width: 7.0, height: 7.0)
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fill(rect)
                ctx.setStrokeColor(red: 37.0 / 255.0, green: 99.0 / 255.0, blue: 235.0 / 255.0, alpha: 1.0)
                ctx.stroke(rect)
            }
        }

        // 6. Blinking vector caret (visible when no selection, or during IME preedit)
        let hasSelection = tp.has_selection ?? false
        let hasPreedit = tp.has_preedit ?? false
        if (!hasSelection || hasPreedit),
           caretVisible,
           let caretSeg = tp.caret,
           caretSeg.count >= 2,
           caretSeg[0].count >= 2,
           caretSeg[1].count >= 2 {
            let p0 = canvasToView(CGPoint(x: caretSeg[0][0], y: caretSeg[0][1]), viewSize: viewSize)
            let p1 = canvasToView(CGPoint(x: caretSeg[1][0], y: caretSeg[1][1]), viewSize: viewSize)
            ctx.setLineCap(.round)
            ctx.setLineWidth(3.2)
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.90)
            ctx.beginPath()
            ctx.move(to: p0)
            ctx.addLine(to: p1)
            ctx.strokePath()

            ctx.setLineWidth(1.8)
            ctx.setStrokeColor(red: 24.0 / 255.0, green: 92.0 / 255.0, blue: 232.0 / 255.0, alpha: 1.0)
            ctx.beginPath()
            ctx.move(to: p0)
            ctx.addLine(to: p1)
            ctx.strokePath()
        }

        ctx.restoreGState()
    }

    private func drawBrushCursor(
        in ctx: CGContext,
        overlay: CanvasOverlayPayload,
        viewSize: CGSize
    ) {
        guard !suppressCursorOverlay else { return }
        let kind = overlay.cursor_kind ?? overlay.cursor.kind ?? "brush"
        if kind == "hand" || kind == "rotate" || kind == "text" {
            return
        }
        let center: CGPoint
        if overlay.cursor.resizing == true {
            center = canvasToView(
                CGPoint(x: overlay.cursor.x, y: overlay.cursor.y),
                viewSize: viewSize
            )
        } else if let hoverPt = hoverViewPoint {
            center = hoverPt
        } else {
            return
        }

        ctx.saveGState()
        if kind == "brush" {
            let effDiam = effectiveBrushCursorDiameter(base: overlay.cursor.diameter)
            let screenDiam = (effDiam.isFinite && effDiam > 0.0)
                ? (effDiam * zoom)
                : 1.0
            let radius = max(0.5, CGFloat(screenDiam * 0.5))
            let outerRadius = radius + 1.0
            let innerRadius = max(radius - 1.0, 0.0)
            ctx.setLineWidth(1.0)
            ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
            ctx.strokeEllipse(in: CGRect(
                x: center.x - outerRadius,
                y: center.y - outerRadius,
                width: outerRadius * 2.0,
                height: outerRadius * 2.0
            ))
            ctx.setStrokeColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0)
            ctx.strokeEllipse(in: CGRect(
                x: center.x - radius,
                y: center.y - radius,
                width: radius * 2.0,
                height: radius * 2.0
            ))
            if innerRadius > 0.0 {
                ctx.setStrokeColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.strokeEllipse(in: CGRect(
                    x: center.x - innerRadius,
                    y: center.y - innerRadius,
                    width: innerRadius * 2.0,
                    height: innerRadius * 2.0
                ))
            } else {
                ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
                ctx.fill(CGRect(x: center.x - 0.5, y: center.y - 0.5, width: 1.0, height: 1.0))
            }
        } else if kind == "crosshair" || kind == "eyedropper" || kind == "bucket" || kind == "wand" {
            let gap: CGFloat = 3.0
            let arm: CGFloat = 10.0
            let strokeCross: (CGFloat, CGFloat, CGFloat, CGFloat, CGFloat) -> Void = { r, g, b, a, w in
                ctx.setStrokeColor(red: r, green: g, blue: b, alpha: a)
                ctx.setLineWidth(w)
                ctx.beginPath()
                ctx.move(to: CGPoint(x: center.x - arm, y: center.y))
                ctx.addLine(to: CGPoint(x: center.x - gap, y: center.y))
                ctx.move(to: CGPoint(x: center.x + gap, y: center.y))
                ctx.addLine(to: CGPoint(x: center.x + arm, y: center.y))
                ctx.move(to: CGPoint(x: center.x, y: center.y - arm))
                ctx.addLine(to: CGPoint(x: center.x, y: center.y - gap))
                ctx.move(to: CGPoint(x: center.x, y: center.y + gap))
                ctx.addLine(to: CGPoint(x: center.x, y: center.y + arm))
                ctx.strokePath()
            }
            strokeCross(0.0, 0.0, 0.0, 0.78, 2.5)
            strokeCross(1.0, 1.0, 1.0, 0.96, 1.1)
            let dot = CGRect(x: center.x - 1.25, y: center.y - 1.25, width: 2.5, height: 2.5)
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.96)
            ctx.fillEllipse(in: dot)
        }
        ctx.restoreGState()
    }
}

// MARK: - macOS AppKit Native VSync CADisplayLink Canvas (`NSViewRepresentable` + `NSView`)

#if os(macOS)
// Most SwiftUI toolbar controls keep keyboard focus after a click. Offer
// the canvas as the window's document-level target before NSWindow falls
// back to an empty undo manager. Field editors keep AppKit's own history.
@MainActor
private final class CanvasHistoryResponder: NSResponder {
    private weak var host: NSViewController?
    private weak var canvas: MacCanvasSurfaceView?

    func attach(_ canvas: MacCanvasSurfaceView) {
        guard let window = canvas.window, let host = window.contentViewController else { return }
        if self.host === host && host.nextResponder === self { return }
        detach()
        if let old = host.nextResponder as? CanvasHistoryResponder {
            old.detach()
        }
        guard host.nextResponder === window else { return }
        self.canvas = canvas
        self.host = host
        nextResponder = window
        host.nextResponder = self
    }

    func detach() {
        if let host, host.nextResponder === self {
            host.nextResponder = nextResponder
        }
        nextResponder = nil
        host = nil
        canvas = nil
    }

    override func supplementalTarget(forAction action: Selector, sender: Any?) -> Any? {
        if action == #selector(MacCanvasSurfaceView.undo(_:)) ||
           action == #selector(MacCanvasSurfaceView.redo(_:)),
           let canvas, let window = canvas.window,
           !(window.firstResponder is NSText), !(window.firstResponder is NSTextField) {
            return canvas
        }
        return super.supplementalTarget(forAction: action, sender: sender)
    }
}

@MainActor
private final class MacCanvasSurfaceView: NSView, NSUserInterfaceValidations {

    let renderer = CanvasSurfaceRenderer()
    var onUndo: (@MainActor () -> Void)?
    var onRedo: (@MainActor () -> Void)?
    var onResetView: (@MainActor () -> Void)?

    private nonisolated(unsafe) var displayLink: CADisplayLink?
    private nonisolated(unsafe) var caretBlinkTimer: Timer?
    private nonisolated(unsafe) var screenChangeObserver: NSObjectProtocol?
    private nonisolated(unsafe) var occlusionObserver: NSObjectProtocol?
    private nonisolated(unsafe) var windowResignKeyObserver: NSObjectProtocol?
    private nonisolated(unsafe) var appResignActiveObserver: NSObjectProtocol?
    private nonisolated(unsafe) var localKeyMonitor: Any?
    private var isModalOccluded: Bool = false
    var filterRadiusActive = false
    private nonisolated(unsafe) var isHidingOSCursor: Bool = false
    private var frameClockPaused: Bool = false
    private var metalLayer: CanvasMetalLayer?
    private var overlayLayer: CanvasOverlayLayer?
    private let cursorController = CanvasCursorLayerController()
    private var lastLayoutBounds: CGRect = .zero
    private var lastLayoutScale: CGFloat = 0.0
    private var overlayLayerHasContent: Bool = false
    private var hasRenderedOnce: Bool = false
    private var pendingBridgeSync: Bool = true
    private var metalNeedsRender: Bool = true
    private var rulerNeedsRender: Bool = true
    private var overlayNeedsRender: Bool = true
    private var cursorNeedsSync: Bool = true
    private var lastTickMediaTime: CFTimeInterval = 0.0

    // VSync frame-batched viewport inputs (committed once per DisplayLink tick; zero JSON).
    private var pendingPanDx: Double = 0.0
    private var pendingPanDy: Double = 0.0
    private var pendingDirectZoomFactor: Double = 1.0
    private var pendingDirectZoomFocalDx: Double = 0.0
    private var pendingDirectZoomFocalDy: Double = 0.0
    private var pendingRotateRad: Double = 0.0
    private var pendingRotateFocalDx: Double = 0.0
    private var pendingRotateFocalDy: Double = 0.0
    private var pendingGestureEndFlush: Bool = false

    // Exponential damped smooth zoom for discrete mouse wheel (`!event.hasPreciseScrollingDeltas`).
    private var dampedZoomRemainingFactor: Double = 1.0
    private var dampedZoomFocalDx: Double = 0.0
    private var dampedZoomFocalDy: Double = 0.0
    private var dampedZoomNeedsEndFlush: Bool = false

    private var trackingArea: NSTrackingArea?
    private var spacePressed = false
    private var middlePanning = false
    private var toolPanning = false
    private var toolRotating = false
    private var pointerDown = false
    private var rightPointerDown = false
    private var lastContactCanvasPoint: CGPoint?
    private var lastContactDeviceType: UInt32 = BridgeDeviceType.mouse
    private var lastPanPoint: CGPoint = .zero
    private var rotateStartDeg: Double = 0.0
    private var rotateDragAccumRad: Double = 0.0
    private var lastCursorKind: String = "brush"
    private var lastHoverInTextBounds: Bool = false
    private var lastTextHoverCursor: String = "ibeam"
    private var lastHoverInPaintArea: Bool = false
    private var lastCursorResizing: Bool = false
    private var lastTextSessionActive: Bool = false
    private var lastTextSessionSeq: UInt64 = 0
    private var lastTextCaretRev: UInt64 = 0
    private var lastDispatchTsMs: Double = 0.0
    private var lastDispatchUptimeMs: Double = 0.0
    private var isTabletProximityActive = false
    private var isTabletEraser = false
    private var activeStrokeIsStylus = false
    private var lastStylusPressure: Double = 0.0

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    // AppKit's standard Edit commands travel down the responder chain.
    // A native field editor retains its own undo manager when it has focus.
    private let historyResponder = CanvasHistoryResponder()
    private var canUndo = false
    private var canRedo = false

    func updateHistory(_ props: CanvasSurfaceNativeProps, _ actions: CanvasSurfaceNativeActions) {
        historyResponder.attach(self)
        canUndo = props.canUndo
        canRedo = props.canRedo
        onUndo = actions.undo
        onRedo = actions.redo
        if !props.modalOpen, let win = window, win.firstResponder === win {
            win.makeFirstResponder(self)
        }
    }

    // The same menu items retain the name of the field editor's last
    // action. Restore the system's localized titles on return to the canvas.
    private static let undoTitle = UndoManager().undoMenuItemTitle
    private static let redoTitle = UndoManager().redoMenuItemTitle

    func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        switch item.action {
        case #selector(undo(_:)):
            (item as? NSMenuItem)?.title = Self.undoTitle
            return !isModalOccluded && canUndo
        case #selector(redo(_:)):
            (item as? NSMenuItem)?.title = Self.redoTitle
            return !isModalOccluded && canRedo
        default:
            return true
        }
    }

    @objc func undo(_ sender: Any?) {
        guard !isModalOccluded else { return }
        if isCanvasTextEditingActive() {
            _ = dispatchTextKeyAction(BridgeTextAction.undo)
        } else if canUndo {
            onUndo?()
        }
    }

    @objc func redo(_ sender: Any?) {
        guard !isModalOccluded else { return }
        if isCanvasTextEditingActive() {
            _ = dispatchTextKeyAction(BridgeTextAction.redo)
        } else if canRedo {
            onRedo?()
        }
    }

    private var currentBackingScale: CGFloat {
        window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
    }

    private var hasPendingViewportAnimation: Bool {
        abs(pendingPanDx) > 1e-6
            || abs(pendingPanDy) > 1e-6
            || abs(pendingDirectZoomFactor - 1.0) > 1e-6
            || abs(pendingRotateRad) > 1e-6
            || abs(dampedZoomRemainingFactor - 1.0) > 0.0005
            || dampedZoomNeedsEndFlush
            || pendingGestureEndFlush
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.drawsAsynchronously = false
        setupLayers()
    }

    private func setupLayers() {
        guard let metal = renderer.metalBackend, let rootLayer = layer else {
            reportRenderBackendToBridge(platform: "macOS", backend: "CGContext (Software)")
            return
        }
        let scale = currentBackingScale

        // `MacCanvasSurfaceView.isFlipped == true` means AppKit's backing `rootLayer` already has
        // `contentsAreFlipped() == true` (top-left origin). Every sublayer MUST keep
        // `isGeometryFlipped = false` so CoreAnimation NEVER double-flips back to bottom-left.
        // Note: Rulers & 1px canvas border are rendered directly inside the single Metal pass,
        // so `topRulerLayer` / `leftRulerLayer` / `CanvasBorderLayerController` are not attached.
        let ml = CanvasMetalLayer()
        ml.renderer = renderer
        ml.device = metal.device
        ml.pixelFormat = .bgra8Unorm
        ml.framebufferOnly = true
        ml.presentsWithTransaction = false
        ml.isOpaque = true
        ml.isGeometryFlipped = false
        ml.zPosition = 0
        ml.frame = bounds
        ml.contentsScale = scale
        rootLayer.addSublayer(ml)
        metalLayer = ml
        let gpuName = metal.device.name.trimmingCharacters(in: .whitespacesAndNewlines)
        reportRenderBackendToBridge(
            platform: "macOS",
            backend: gpuName.isEmpty ? "Metal (CAMetalLayer)" : "Metal (\(gpuName))"
        )

        let ol = CanvasOverlayLayer()
        ol.renderer = renderer
        ol.isOpaque = false
        ol.backgroundColor = nil
        ol.isGeometryFlipped = false
        ol.zPosition = 2
        ol.frame = bounds
        ol.contentsScale = scale
        ol.isHidden = true
        rootLayer.addSublayer(ol)
        overlayLayer = ol
        overlayLayerHasContent = false

        cursorController.attach(to: rootLayer, bounds: bounds, scale: scale)
        lastLayoutBounds = bounds
        lastLayoutScale = scale
    }

    @discardableResult
    private func syncLayerFrames() -> Bool {
        guard let ml = metalLayer,
              let ol = overlayLayer else { return false }
        let scale = currentBackingScale
        if bounds == lastLayoutBounds && scale == lastLayoutScale {
            return false
        }
        lastLayoutBounds = bounds
        lastLayoutScale = scale
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ml.frame = bounds
        ml.contentsScale = scale
        ol.frame = bounds
        ol.contentsScale = scale
        cursorController.updateLayout(bounds: bounds, scale: scale)
        CATransaction.commit()
        return true
    }

    func markPendingSync() {
        pendingBridgeSync = true
        resumeDisplayLink()
    }

    func markPropsAppearanceDirty() {
        pendingBridgeSync = true
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
    }

    func requestRedraw(
        metal: Bool = true,
        overlay: Bool = false,
        ruler: Bool = false,
        cursor: Bool = false
    ) {
        if renderer.hasMetalBackend {
            if metal || ruler { metalNeedsRender = true }
            if overlay { overlayNeedsRender = true }
            if ruler { rulerNeedsRender = true }
            if cursor { cursorNeedsSync = true }
            if metal || overlay || ruler || cursor {
                resumeDisplayLink()
            }
        } else if metal || overlay || ruler || cursor {
            needsDisplay = true
            resumeDisplayLink()
        }
    }

    func flushFrameNow() {
        guard bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        if renderer.hasMetalBackend {
            let layoutChanged = syncLayerFrames()
            if layoutChanged {
                metalNeedsRender = true
                rulerNeedsRender = true
                overlayNeedsRender = true
                cursorNeedsSync = true
            }
            if rulerNeedsRender {
                rulerNeedsRender = false
                metalNeedsRender = true
            }
            if metalNeedsRender, let ml = metalLayer {
                metalNeedsRender = false
                if renderer.renderMetal(
                    to: ml,
                    viewSize: bounds.size,
                    scale: currentBackingScale
                ) {
                    hasRenderedOnce = true
                }
            }
            if overlayNeedsRender {
                overlayNeedsRender = false
                if renderer.hasActiveVectorOverlay {
                    if !overlayLayerHasContent {
                        CATransaction.begin()
                        CATransaction.setDisableActions(true)
                        overlayLayer?.isHidden = false
                        CATransaction.commit()
                        overlayLayerHasContent = true
                    }
                    overlayLayer?.setNeedsDisplay()
                } else if overlayLayerHasContent {
                    CATransaction.begin()
                    CATransaction.setDisableActions(true)
                    overlayLayer?.isHidden = true
                    overlayLayer?.contents = nil
                    CATransaction.commit()
                    overlayLayerHasContent = false
                }
            }
            if cursorNeedsSync {
                cursorNeedsSync = false
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
        } else if metalNeedsRender || overlayNeedsRender || rulerNeedsRender || cursorNeedsSync {
            metalNeedsRender = false
            overlayNeedsRender = false
            rulerNeedsRender = false
            cursorNeedsSync = false
            needsDisplay = true
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        displayLink?.invalidate()
        displayLink = nil
        caretBlinkTimer?.invalidate()
        caretBlinkTimer = nil
        if let observer = screenChangeObserver {
            NotificationCenter.default.removeObserver(observer)
            screenChangeObserver = nil
        }
        if let observer = occlusionObserver {
            NotificationCenter.default.removeObserver(observer)
            occlusionObserver = nil
        }
        if let observer = windowResignKeyObserver {
            NotificationCenter.default.removeObserver(observer)
            windowResignKeyObserver = nil
        }
        if let observer = appResignActiveObserver {
            NotificationCenter.default.removeObserver(observer)
            appResignActiveObserver = nil
        }
        if let monitor = localKeyMonitor {
            NSEvent.removeMonitor(monitor)
            localKeyMonitor = nil
        }
        if isHidingOSCursor {
            isHidingOSCursor = false
            DispatchQueue.main.async {
                NSCursor.arrow.set()
            }
        }
    }

    private func removeCanvasTrackingArea() {
        if let existing = trackingArea {
            removeTrackingArea(existing)
            trackingArea = nil
        }
    }

    func teardownForDetach() {
        historyResponder.detach()
        teardownDisplayLink()
        stopCaretBlinkTimer()
        detachScreenObserver()
        detachKeyMonitor()
        removeCanvasTrackingArea()
        if pointerDown {
            let nowMs = ProcessInfo.processInfo.systemUptime * 1000.0
            if misarin_bridge_is_freehand_stroke_active() != 0,
               let lastPt = lastContactCanvasPoint {
                _ = misarin_bridge_pointer_event(
                    BridgePointerKind.up,
                    Double(lastPt.x),
                    Double(lastPt.y),
                    0.0,
                    0.0,
                    0.0,
                    lastContactDeviceType,
                    0,
                    nowMs
                )
            } else {
                _ = misarin_bridge_pointer_event(
                    BridgePointerKind.cancel,
                    0,
                    0,
                    0,
                    0,
                    0,
                    activeStrokeIsStylus ? BridgeDeviceType.stylus : BridgeDeviceType.mouse,
                    0,
                    nowMs
                )
            }
        }
        spacePressed = false
        middlePanning = false
        toolPanning = false
        toolRotating = false
        pointerDown = false
        rightPointerDown = false
        lastContactCanvasPoint = nil
        lastContactDeviceType = BridgeDeviceType.mouse
        pendingPanDx = 0.0
        pendingPanDy = 0.0
        pendingDirectZoomFactor = 1.0
        pendingRotateRad = 0.0
        pendingGestureEndFlush = false
        dampedZoomRemainingFactor = 1.0
        dampedZoomNeedsEndFlush = false
        renderer.suppressCursorOverlay = false
        renderer.hoverViewPoint = nil
        lastHoverInTextBounds = false
        lastHoverInPaintArea = false
        lastCursorResizing = false
        restoreArrowCursorIfHidden()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil {
            teardownForDetach()
        } else if newWindow !== window {
            historyResponder.detach()
        }
        super.viewWillMove(toWindow: newWindow)
    }

    private func paintAreaRect() -> CGRect {
        let r = CanvasSurfaceRenderer.rulerThickness
        let w = bounds.width - r
        let h = bounds.height - r
        guard w > 0.0, h > 0.0 else { return .zero }
        return CGRect(x: r, y: r, width: w, height: h)
    }

    private func hoverPointInPaintArea(_ local: CGPoint) -> CGPoint? {
        if local.x >= CanvasSurfaceRenderer.rulerThickness
            && local.y >= CanvasSurfaceRenderer.rulerThickness
            && local.x < bounds.width
            && local.y < bounds.height
        {
            return local
        }
        return nil
    }

    private func restoreArrowCursorIfHidden() {
        if isHidingOSCursor {
            isHidingOSCursor = false
            NSCursor.arrow.set()
        }
    }

    private func setVisibleCursor(_ cursor: NSCursor) {
        isHidingOSCursor = false
        cursor.set()
    }

    private var isWindowActiveForCursor: Bool {
        guard !isModalOccluded,
              let win = window,
              win.isVisible,
              win.isKeyWindow,
              win.attachedSheet == nil,
              NSApp.isActive,
              NSApp.modalWindow == nil
        else {
            return false
        }
        return true
    }

    private func isPointerUnoccludedInCanvas() -> Bool {
        guard isWindowActiveForCursor, let win = window else {
            return false
        }
        let winPt = win.mouseLocationOutsideOfEventStream
        let local = convert(winPt, from: nil)
        guard bounds.contains(local) else {
            return false
        }
        let paintRect = paintAreaRect()
        if !paintRect.isEmpty && !paintRect.contains(local) {
            return false
        }
        guard let hit = win.contentView?.hitTest(winPt) else {
            return false
        }
        return hit === self || hit.isDescendant(of: self)
    }

    private func isPointerInSelfRulerArea() -> Bool {
        guard isWindowActiveForCursor, let win = window else {
            return false
        }
        let winPt = win.mouseLocationOutsideOfEventStream
        let local = convert(winPt, from: nil)
        guard bounds.contains(local) else {
            return false
        }
        let paintRect = paintAreaRect()
        guard !paintRect.isEmpty && !paintRect.contains(local) else {
            return false
        }
        guard let hit = win.contentView?.hitTest(winPt) else {
            return false
        }
        return hit === self || hit.isDescendant(of: self)
    }

    private func clearHoverAndRestoreCursor(resetSpacePan: Bool = false) {
        let hadHover = renderer.hoverViewPoint != nil
        if resetSpacePan {
            spacePressed = false
            middlePanning = false
        }
        renderer.suppressCursorOverlay = false
        renderer.hoverViewPoint = nil
        lastHoverInTextBounds = false
        lastHoverInPaintArea = false
        lastCursorResizing = false
        restoreArrowCursorIfHidden()
        if hadHover {
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        }
    }

    func setModalOccluded(_ occluded: Bool) {
        guard occluded != isModalOccluded else { return }
        isModalOccluded = occluded
        if occluded {
            clearHoverAndRestoreCursor(resetSpacePan: true)
            window?.invalidateCursorRects(for: self)
        } else {
            window?.invalidateCursorRects(for: self)
            updateCursor()
        }
    }

    override func resetCursorRects() {
        super.resetCursorRects()
        discardCursorRects()
        if isModalOccluded || !isPointerUnoccludedInCanvas() {
            restoreArrowCursorIfHidden()
        }
    }

    override func cursorUpdate(with event: NSEvent) {
        if isModalOccluded || !isPointerUnoccludedInCanvas() {
            clearHoverAndRestoreCursor()
            if isPointerInSelfRulerArea() {
                setVisibleCursor(.arrow)
            }
            return
        }
        updateCursor()
    }

    private func updateCursor() {
        if isModalOccluded || !isWindowActiveForCursor || !isPointerUnoccludedInCanvas() {
            renderer.suppressCursorOverlay = false
            lastHoverInPaintArea = false
            lastHoverInTextBounds = false
            lastCursorResizing = false
            restoreArrowCursorIfHidden()
            if isPointerInSelfRulerArea() {
                setVisibleCursor(.arrow)
            }
            return
        }

        renderer.suppressCursorOverlay = spacePressed || middlePanning || toolPanning || toolRotating
        let kind = renderer.cursorKind
        let inTextBounds = renderer.isHoveringActiveTextBounds(viewSize: bounds.size)
        lastHoverInTextBounds = inTextBounds
        let textPreview = renderer.overlay?.text_preview
        let textHoverCursor = textPreview?.hover_cursor ?? "ibeam"
        lastTextHoverCursor = textHoverCursor
        let inPaintArea = renderer.hoverViewPoint != nil
        lastHoverInPaintArea = inPaintArea
        let isResizing = renderer.overlay?.cursor.resizing == true
        lastCursorResizing = isResizing

        if middlePanning || toolPanning || toolRotating {
            setVisibleCursor(.closedHand)
        } else if !spacePressed && renderer.activeTool == "crop" && kind.hasPrefix("resize_") {
            switch kind {
            case "resize_ew": setVisibleCursor(.resizeLeftRight)
            case "resize_ns": setVisibleCursor(.resizeUpDown)
            default:
                if #available(macOS 15.0, *) {
                    let pos: NSCursor.FrameResizePosition = kind == "resize_nwse" ? .topLeft : .topRight
                    setVisibleCursor(.frameResize(position: pos, directions: .all))
                } else {
                    setVisibleCursor(.crosshair)
                }
            }
        } else if spacePressed || kind == "hand" || kind == "rotate" {
            setVisibleCursor(.openHand)
        } else if let tp = textPreview, tp.active {
            switch textHoverCursor {
            case "move":
                setVisibleCursor(pointerDown ? .closedHand : .openHand)
            case "resize_ew":
                setVisibleCursor(.resizeLeftRight)
            case "resize_ns":
                setVisibleCursor(.resizeUpDown)
            case "resize_nwse", "resize_nesw":
                setVisibleCursor(.crosshair)
            case "rotate":
                setVisibleCursor(pointerDown ? .closedHand : .openHand)
            default:
                if tp.vertical {
                    setVisibleCursor(.iBeamCursorForVerticalLayout)
                } else {
                    setVisibleCursor(.iBeam)
                }
            }
        } else if kind == "text" {
            if inTextBounds {
                if pointerDown {
                    setVisibleCursor(.closedHand)
                } else {
                    setVisibleCursor(.openHand)
                }
            } else {
                setVisibleCursor(.iBeam)
            }
        } else if kind == "brush" || kind == "crosshair" || kind == "eyedropper" || kind == "bucket" || kind == "wand" {
            // These tools draw their own cursor overlay on the canvas. Hide the OS
            // pointer with Bern's local transparent cursor while over the paint area
            // (or while actively drawing/resizing), and restore the arrow on rulers.
            if inPaintArea || pointerDown || isResizing {
                isHidingOSCursor = true
                BernCursor.hidden.set()
            } else {
                setVisibleCursor(.arrow)
            }
        } else {
            setVisibleCursor(.arrow)
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if let win = window {
            historyResponder.attach(self)
            if !isModalOccluded, win.firstResponder === win {
                win.makeFirstResponder(self)
            }
            attachKeyMonitor()
            attachScreenObserver()
            installDisplayLink()
            _ = syncLayerFrames()
            pendingBridgeSync = true
            window?.invalidateCursorRects(for: self)
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        } else {
            teardownForDetach()
        }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        _ = syncLayerFrames()
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
    }

    fileprivate func isCanvasTextEditingActive() -> Bool {
        misarin_bridge_text_is_editing() != 0
    }

    private func isTextInputFocused() -> Bool {
        if isCanvasTextEditingActive() {
            return true
        }
        guard let fr = window?.firstResponder else { return false }
        return fr is NSText || fr is NSTextView || fr is NSTextField
    }

    private func redrawOverlayForCaretBlink() {
        if renderer.hasMetalBackend {
            if renderer.hasActiveVectorOverlay {
                if !overlayLayerHasContent {
                    CATransaction.begin()
                    CATransaction.setDisableActions(true)
                    overlayLayer?.isHidden = false
                    CATransaction.commit()
                    overlayLayerHasContent = true
                }
                overlayLayer?.setNeedsDisplay()
            }
        } else {
            needsDisplay = true
        }
    }

    private func startCaretBlinkTimer() {
        stopCaretBlinkTimer()
        guard window != nil, isCanvasTextEditingActive() else { return }
        let timer = Timer(timeInterval: 0.53, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                guard self.window != nil, self.isCanvasTextEditingActive() else {
                    self.stopCaretBlinkTimer()
                    if !self.renderer.caretVisible {
                        self.renderer.caretVisible = true
                        self.redrawOverlayForCaretBlink()
                    }
                    return
                }
                let tp = self.renderer.overlay?.text_preview
                let hasSel = tp?.has_selection ?? false
                let hasPreedit = tp?.has_preedit ?? false
                if hasSel && !hasPreedit {
                    if !self.renderer.caretVisible {
                        self.renderer.caretVisible = true
                        self.redrawOverlayForCaretBlink()
                    }
                    return
                }
                self.renderer.caretVisible.toggle()
                self.redrawOverlayForCaretBlink()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        caretBlinkTimer = timer
    }

    private func stopCaretBlinkTimer() {
        caretBlinkTimer?.invalidate()
        caretBlinkTimer = nil
    }

    fileprivate func resetCaretBlink() {
        let wasHidden = !renderer.caretVisible
        renderer.caretVisible = true
        if wasHidden {
            redrawOverlayForCaretBlink()
        }
        if isCanvasTextEditingActive() {
            let tp = renderer.overlay?.text_preview
            let hasSel = tp?.has_selection ?? false
            let hasPreedit = tp?.has_preedit ?? false
            if !hasSel || hasPreedit {
                startCaretBlinkTimer()
            } else {
                stopCaretBlinkTimer()
            }
        } else {
            stopCaretBlinkTimer()
        }
    }

    fileprivate func syncTextEditingStateFromOverlay() {
        let tp = renderer.overlay?.text_preview
        let active = (tp?.active == true) && isCanvasTextEditingActive()
        if active {
            let seq = tp?.session_seq ?? 0
            let rev = tp?.caret_rev ?? 0
            let newlyActivated = !lastTextSessionActive || (seq != 0 && seq != lastTextSessionSeq)
            if newlyActivated {
                spacePressed = false
                if let win = window, win.firstResponder !== self {
                    win.makeFirstResponder(self)
                }
                lastTextCaretRev = rev
                resetCaretBlink()
            } else if rev != lastTextCaretRev {
                lastTextCaretRev = rev
                resetCaretBlink()
            } else {
                let hasSel = tp?.has_selection ?? false
                let hasPreedit = tp?.has_preedit ?? false
                if hasSel && !hasPreedit {
                    stopCaretBlinkTimer()
                    if !renderer.caretVisible {
                        renderer.caretVisible = true
                        redrawOverlayForCaretBlink()
                    }
                } else if caretBlinkTimer == nil {
                    startCaretBlinkTimer()
                }
            }
            lastTextSessionActive = true
            lastTextSessionSeq = seq
        } else if lastTextSessionActive {
            lastTextSessionActive = false
            stopCaretBlinkTimer()
            renderer.caretVisible = true
            inputContext?.discardMarkedText()
        }
    }

    fileprivate func didMutateCanvasText() {
        let res = renderer.pollAndSyncDetailed(force: false)
        syncTextEditingStateFromOverlay()
        resetCaretBlink()
        pendingBridgeSync = true
        requestRedraw(
            metal: res.needsMetal,
            overlay: true,
            ruler: res.needsRulerCheck,
            cursor: false
        )
        if renderer.hoverViewPoint != nil {
            updateCursor()
        }
    }

    private func attachScreenObserver() {
        detachScreenObserver()
        guard let win = window else { return }
        screenChangeObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didChangeScreenNotification,
            object: win,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.window != nil else { return }
                self.installDisplayLink()
                _ = self.syncLayerFrames()
                self.requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
            }
        }
        occlusionObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didChangeOcclusionStateNotification,
            object: win,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                let visible = self.window?.occlusionState.contains(.visible) ?? false
                self.frameClockPaused = !visible
                if !visible {
                    self.clearHoverAndRestoreCursor(resetSpacePan: true)
                }
                misarin_bridge_reset_frame_clock()
            }
        }
        windowResignKeyObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didResignKeyNotification,
            object: win,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.clearHoverAndRestoreCursor(resetSpacePan: true)
                self.window?.invalidateCursorRects(for: self)
            }
        }
        appResignActiveObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didResignActiveNotification,
            object: NSApp,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.clearHoverAndRestoreCursor(resetSpacePan: true)
                self.window?.invalidateCursorRects(for: self)
            }
        }
    }

    private func detachScreenObserver() {
        if let observer = screenChangeObserver {
            NotificationCenter.default.removeObserver(observer)
            screenChangeObserver = nil
        }
        if let observer = occlusionObserver {
            NotificationCenter.default.removeObserver(observer)
            occlusionObserver = nil
        }
        if let observer = windowResignKeyObserver {
            NotificationCenter.default.removeObserver(observer)
            windowResignKeyObserver = nil
        }
        if let observer = appResignActiveObserver {
            NotificationCenter.default.removeObserver(observer)
            appResignActiveObserver = nil
        }
    }

    private func updateDisplayLinkFrameRate(_ link: CADisplayLink) {
        let rawMax = window?.screen?.maximumFramesPerSecond
            ?? NSScreen.main?.maximumFramesPerSecond
            ?? 120
        let maxFps = Float(max(60, rawMax))
        link.preferredFrameRateRange = CAFrameRateRange(
            minimum: min(60.0, maxFps),
            maximum: maxFps,
            preferred: maxFps
        )
    }

    private func installDisplayLink() {
        teardownDisplayLink()
        guard window != nil else { return }
        misarin_bridge_reset_frame_clock()
        frameClockPaused = !(window?.occlusionState.contains(.visible) ?? true)
        let link = self.displayLink(target: self, selector: #selector(onMacDisplayLink(_:)))
        updateDisplayLinkFrameRate(link)
        link.add(to: .main, forMode: .common)
        displayLink = link
        lastTickMediaTime = CACurrentMediaTime()
    }

    private func teardownDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
        misarin_bridge_reset_frame_clock()
    }

    func resumeDisplayLink() {
        if displayLink == nil && window != nil {
            installDisplayLink()
        }
    }

    // A stepper uses the last value acknowledged by the engine. When its
    // field is still being edited, step the draft and commit it just once.
    private func stepEditingRadius(_ editor: NSTextView, click: NSEvent) -> Bool {
        guard let root = window?.contentView,
              let radius = Double(editor.string.trimmingCharacters(in: .whitespacesAndNewlines)),
              radius.isFinite else { return false }
        let point = click.locationInWindow
        var view = root.hitTest(root.superview?.convert(point, from: nil) ?? point)
        while let current = view {
            if let stepper = current as? NSStepper, stepper.isEnabled {
                let y = stepper.convert(point, from: nil).y
                let up = (y < stepper.bounds.midY) == stepper.isFlipped
                let hundredths = (min(20, max(0, radius)) * 100).rounded() + (up ? 1 : -1)
                editor.selectAll(nil)
                editor.insertText(String(format: "%.2f", hundredths / 100), replacementRange: editor.selectedRange())
                return true
            }
            view = current.superview
        }
        return false
    }

    private func attachKeyMonitor() {
        detachKeyMonitor()
        localKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp, .leftMouseDown]) { [weak self] event in
            guard let self, let win = self.window, event.window === win else {
                return event
            }
            // A macOS slider doesn't take keyboard focus. End editing in the
            // filter HUD before its slider can replace the typed radius.
            if self.filterRadiusActive, !self.isModalOccluded,
               let editor = win.firstResponder as? NSTextView, editor.isFieldEditor,
               self.bounds.intersects(self.convert(editor.visibleRect, from: editor)) {
                if event.type == .leftMouseDown,
                   !editor.visibleRect.contains(editor.convert(event.locationInWindow, from: nil)) {
                    let stepped = self.stepEditingRadius(editor, click: event)
                    win.makeFirstResponder(nil)
                    // Flush SwiftUI's focus-loss commit before the slider
                    // enters its tracking loop and sends a new radius.
                    win.contentView?.layoutSubtreeIfNeeded()
                    if stepped { return nil }
                } else if event.type == .keyDown, !editor.hasMarkedText(),
                          event.keyCode == 36 || event.keyCode == 76 {
                    win.makeFirstResponder(nil)
                    return nil
                } else if event.type == .keyDown,
                          event.modifierFlags.intersection([.command, .control, .option, .shift]) == .command,
                          event.charactersIgnoringModifiers == "a" {
                    editor.selectAll(nil)
                    return nil
                }
            }
            guard event.type != .leftMouseDown else { return event }
            guard event.keyCode == 49 else { return event } // Spacebar
            if self.isModalOccluded || !self.isWindowActiveForCursor {
                if self.spacePressed || self.middlePanning || self.isHidingOSCursor || self.renderer.hoverViewPoint != nil {
                    self.clearHoverAndRestoreCursor(resetSpacePan: true)
                }
                return event
            }
            if win.attachedSheet != nil || self.isTextInputFocused() {
                return event
            }
            let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            if flags.contains(.command) || flags.contains(.control) || flags.contains(.option) {
                return event
            }
            if event.type == .keyDown {
                if !self.spacePressed {
                    self.spacePressed = true
                    self.updateCursor()
                    if self.renderer.hasMetalBackend {
                        self.cursorController.sync(renderer: self.renderer, viewSize: self.bounds.size)
                    } else {
                        self.requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
                    }
                }
                return nil
            } else if event.type == .keyUp {
                if self.spacePressed || self.middlePanning {
                    let wasPanning = self.middlePanning
                    self.spacePressed = false
                    self.middlePanning = false
                    self.updateCursor()
                    if wasPanning {
                        self.pendingGestureEndFlush = true
                        self.cursorNeedsSync = true
                        self.resumeDisplayLink()
                    } else if self.renderer.hasMetalBackend {
                        self.cursorController.sync(renderer: self.renderer, viewSize: self.bounds.size)
                    } else {
                        self.requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
                    }
                    return nil
                }
            }
            return event
        }
    }

    private func detachKeyMonitor() {
        if let monitor = localKeyMonitor {
            NSEvent.removeMonitor(monitor)
            localKeyMonitor = nil
        }
    }

    @discardableResult
    private func commitBatchedGestures(dt: Double) -> Bool {
        var committed = false

        // 1. VSync-batched pan (Hand / Space drag / middle drag / trackpad two-finger scroll)
        if abs(pendingPanDx) > 1e-6 || abs(pendingPanDy) > 1e-6 {
            let dx = pendingPanDx
            let dy = pendingPanDy
            pendingPanDx = 0.0
            pendingPanDy = 0.0
            if misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, 0.0, dx, dy, 0.0, 0.0) != 0 {
                committed = true
            }
        }

        // 2. VSync-batched 1:1 direct trackpad pinch / precision scroll-zoom
        if abs(pendingDirectZoomFactor - 1.0) > 1e-6 {
            let factor = pendingDirectZoomFactor
            let fdx = pendingDirectZoomFocalDx
            let fdy = pendingDirectZoomFocalDy
            pendingDirectZoomFactor = 1.0
            if misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, factor, 0.0, 0.0, 0.0, fdx, fdy) != 0 {
                committed = true
            }
        }

        // 3. VSync-batched rotation (trackpad rotate / rotate tool)
        if abs(pendingRotateRad) > 1e-6 {
            let rad = pendingRotateRad
            let fdx = pendingRotateFocalDx
            let fdy = pendingRotateFocalDy
            pendingRotateRad = 0.0
            if misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, rad, 0.0, 0.0, fdx, fdy) != 0 {
                committed = true
            }
        }

        // 4. Exponential damped smooth zoom for discrete mouse wheel (`1 - exp(-dt / 0.045)`)
        if abs(dampedZoomRemainingFactor - 1.0) > 0.0005 {
            let alpha = 1.0 - exp(-dt / 0.045)
            let logRem = log(dampedZoomRemainingFactor)
            let stepLog = logRem * alpha
            let stepFactor = exp(stepLog)
            let nextRem = exp(logRem - stepLog)
            if abs(nextRem - 1.0) <= 0.0005 {
                let finalFactor = dampedZoomRemainingFactor
                dampedZoomRemainingFactor = 1.0
                if misarin_bridge_gesture_at(
                    BridgeGestureKind.pinchPanRotate,
                    finalFactor,
                    0.0,
                    0.0,
                    0.0,
                    dampedZoomFocalDx,
                    dampedZoomFocalDy
                ) != 0 {
                    committed = true
                }
                if dampedZoomNeedsEndFlush {
                    dampedZoomNeedsEndFlush = false
                    _ = misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
                }
            } else {
                dampedZoomRemainingFactor = nextRem
                if misarin_bridge_gesture_at(
                    BridgeGestureKind.pinchPanRotate,
                    stepFactor,
                    0.0,
                    0.0,
                    0.0,
                    dampedZoomFocalDx,
                    dampedZoomFocalDy
                ) != 0 {
                    committed = true
                }
            }
        } else if dampedZoomNeedsEndFlush {
            dampedZoomRemainingFactor = 1.0
            dampedZoomNeedsEndFlush = false
            _ = misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        }

        // 5. Gesture end-flush (triggers status bar refresh cleanly on gesture release)
        if pendingGestureEndFlush {
            pendingGestureEndFlush = false
            _ = misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        }

        return committed
    }

    @objc private func onMacDisplayLink(_ link: CADisplayLink) {
        guard let win = window, bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        if isHidingOSCursor && (isModalOccluded || !isWindowActiveForCursor) {
            clearHoverAndRestoreCursor(resetSpacePan: isModalOccluded)
        }
        if !win.occlusionState.contains(.visible) {
            if !frameClockPaused {
                frameClockPaused = true
                misarin_bridge_reset_frame_clock()
            }
            return
        }
        if frameClockPaused {
            frameClockPaused = false
            misarin_bridge_reset_frame_clock()
        }

        misarin_bridge_frame_tick(link.timestamp * 1000.0)
        let frameStart = CACurrentMediaTime()
        let rawDt = (lastTickMediaTime > 0.0)
            ? (frameStart - lastTickMediaTime)
            : max(1.0 / 240.0, link.targetTimestamp - link.timestamp)
        lastTickMediaTime = frameStart
        let dt = min(max(rawDt, 1.0 / 300.0), 0.1)

        let hasPendingGesture = hasPendingViewportAnimation
        let isSpraying = (pointerDown && (renderer.activeTool == "spray" || renderer.activeTool == "scatter")) || renderer.isSprayingFromBridge
        let hasMarchingAnts = renderer.hasMarchingAnts
        let needsAutoFit = !renderer.hasAutoFitted && bounds.width > 82.0 && bounds.height > 82.0
        let bridgeDirty = renderer.hasBridgeChanges()

        // Sample the display clock above, but skip all canvas work on clean frames.
        if !hasPendingGesture
            && !isSpraying
            && !hasMarchingAnts
            && !needsAutoFit
            && !pendingBridgeSync
            && !metalNeedsRender
            && !rulerNeedsRender
            && !overlayNeedsRender
            && !cursorNeedsSync
            && !bridgeDirty
        {
            return
        }

        pendingBridgeSync = false

        let gestureCommitted = hasPendingGesture ? commitBatchedGestures(dt: dt) : false

        var sprayChanged = false
        if isSpraying {
            let nowUptimeMs = ProcessInfo.processInfo.systemUptime * 1000.0
            let sprayTsMs = lastDispatchTsMs + max(0.0, nowUptimeMs - lastDispatchUptimeMs)
            if misarin_bridge_spray_tick(sprayTsMs) != 0 {
                sprayChanged = true
            }
        }

        var fitted = needsAutoFit ? renderer.maybeAutoFitViewport(viewSize: bounds.size) : false
        let syncResult = renderer.pollAndSyncDetailed(force: false)

        if syncResult.overlayChanged || syncResult.viewportChanged || fitted {
            syncTextEditingStateFromOverlay()
            let curKind = renderer.cursorKind
            let curInText = renderer.isHoveringActiveTextBounds(viewSize: bounds.size)
            let curTextCursor = renderer.textHoverCursor
            let curResizing = renderer.overlay?.cursor.resizing == true
            let wasResizing = lastCursorResizing
            if curKind != lastCursorKind
                || curInText != lastHoverInTextBounds
                || curTextCursor != lastTextHoverCursor
                || curResizing != wasResizing
            {
                lastCursorKind = curKind
                lastHoverInTextBounds = curInText
                lastTextHoverCursor = curTextCursor
                lastCursorResizing = curResizing
                if isModalOccluded || !isWindowActiveForCursor {
                    clearHoverAndRestoreCursor()
                } else if renderer.hoverViewPoint != nil || pointerDown || curResizing || wasResizing {
                    updateCursor()
                }
            }
            if !fitted && renderer.maybeAutoFitViewport(viewSize: bounds.size) {
                fitted = true
            }
        } else if lastTextSessionActive != isCanvasTextEditingActive() {
            syncTextEditingStateFromOverlay()
        }

        if fitted {
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        } else {
            let needMetal = syncResult.needsMetal || sprayChanged || gestureCommitted
            let needOverlay = syncResult.needsOverlay
            let needRuler = syncResult.needsRulerCheck
            let needCursor = syncResult.overlayChanged
                || syncResult.viewportChanged
                || syncResult.rulerPaletteChanged
                || gestureCommitted
            if needMetal || needOverlay || needRuler || needCursor {
                requestRedraw(
                    metal: needMetal,
                    overlay: needOverlay,
                    ruler: needRuler,
                    cursor: needCursor
                )
            }
        }

        flushFrameNow()
    }

    override func layout() {
        super.layout()
        guard bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        renderer.reportViewportSizeIfNeeded(viewSize: bounds.size)
        let layoutChanged = syncLayerFrames()
        guard layoutChanged || !hasRenderedOnce else { return }
        let fitted = renderer.maybeAutoFitViewport(viewSize: bounds.size)
        if !renderer.hasSurface || fitted {
            _ = renderer.pollAndSyncDetailed(force: !renderer.hasSurface)
        }
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        flushFrameNow()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        guard newSize.width >= 1.0, newSize.height >= 1.0 else { return }
        renderer.reportViewportSizeIfNeeded(viewSize: newSize)
        let layoutChanged = syncLayerFrames()
        guard layoutChanged || !hasRenderedOnce else { return }
        let fitted = renderer.maybeAutoFitViewport(viewSize: newSize)
        if !renderer.hasSurface || fitted {
            _ = renderer.pollAndSyncDetailed(force: !renderer.hasSurface)
        }
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        flushFrameNow()
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = trackingArea {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseMoved, .mouseEnteredAndExited, .cursorUpdate, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingArea = area
    }

    override func draw(_ dirtyRect: NSRect) {
        if renderer.hasMetalBackend {
            guard !hasRenderedOnce else { return }
            _ = renderer.maybeAutoFitViewport(viewSize: bounds.size)
            _ = renderer.pollAndSyncDetailed(force: !renderer.hasSurface)
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
            flushFrameNow()
            return
        }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        _ = renderer.maybeAutoFitViewport(viewSize: bounds.size)
        _ = renderer.pollAndSyncDetailed(force: false)
        renderer.draw(in: ctx, viewSize: bounds.size, scale: currentBackingScale)
    }

    private func modifierMask(for event: NSEvent) -> UInt32 {
        let flags = event.modifierFlags
        var mask: UInt32 = 0
        if flags.contains(.shift) { mask |= BridgeModifiers.shift }
        if flags.contains(.option) { mask |= BridgeModifiers.alt }
        if flags.contains(.control) { mask |= BridgeModifiers.ctrl }
        if flags.contains(.command) { mask |= BridgeModifiers.meta }
        if spacePressed { mask |= BridgeModifiers.space }
        return mask
    }

    private func deviceType(for event: NSEvent) -> UInt32 {
        let hasTabletSubtype = event.subtype == .tabletPoint || event.subtype == .tabletProximity
        let pointingDev = hasTabletSubtype ? event.pointingDeviceType : .unknown
        if hasTabletSubtype || isTabletProximityActive || activeStrokeIsStylus {
            if pointingDev == .eraser || isTabletEraser {
                return BridgeDeviceType.stylusEraser
            }
            if pointingDev == .pen || pointingDev == .cursor || isTabletProximityActive || activeStrokeIsStylus {
                return BridgeDeviceType.stylus
            }
        }
        return BridgeDeviceType.mouse
    }

    private func normalizedPressure(for event: NSEvent, device: UInt32, kind: UInt32) -> Double {
        if device == BridgeDeviceType.stylus || device == BridgeDeviceType.stylusEraser {
            if !renderer.stylusPressureEnabled {
                return 1.0
            }
            let raw = min(max(Double(event.pressure), 0.0), 1.0)
            // Guard against synthetic AppKit .mouseEvent drags interleaved during an active
            // tablet stroke (which report pressure == 0.0 and would otherwise collapse the stroke
            // into a hairline mid-drag).
            if kind == BridgePointerKind.move
                && event.subtype != .tabletPoint
                && raw <= 0.0001
                && lastStylusPressure > 0.0001
            {
                return lastStylusPressure
            }
            if kind == BridgePointerKind.down || kind == BridgePointerKind.move {
                if raw > 0.0001 || event.subtype == .tabletPoint {
                    lastStylusPressure = raw
                }
            }
            return raw
        }
        return 1.0
    }

    private func sendPointer(_ kind: UInt32, event: NSEvent) {
        if kind == BridgePointerKind.hover && (isModalOccluded || !isPointerUnoccludedInCanvas()) {
            clearHoverAndRestoreCursor()
            return
        }
        let local = convert(event.locationInWindow, from: nil)
        renderer.hoverViewPoint = hoverPointInPaintArea(local)
        if renderer.hasMetalBackend {
            // O(1) GPU cursor & ruler hairline update (zero CoreGraphics / CoreText redraws).
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        let canvasPt = renderer.viewToCanvas(local, viewSize: bounds.size)
        let dev = deviceType(for: event)
        if kind == BridgePointerKind.down {
            activeStrokeIsStylus = (dev == BridgeDeviceType.stylus || dev == BridgeDeviceType.stylusEraser)
            lastStylusPressure = 0.0
        } else if kind == BridgePointerKind.move
            && (dev == BridgeDeviceType.stylus || dev == BridgeDeviceType.stylusEraser)
        {
            activeStrokeIsStylus = true
        }
        let pressure = normalizedPressure(for: event, device: dev, kind: kind)
        if kind == BridgePointerKind.up || kind == BridgePointerKind.cancel {
            activeStrokeIsStylus = false
            lastStylusPressure = 0.0
        }
        let isStylus = (dev == BridgeDeviceType.stylus || dev == BridgeDeviceType.stylusEraser)
        let tiltX = isStylus ? Double(event.tilt.x) : 0.0
        let tiltY = isStylus ? Double(event.tilt.y) : 0.0
        let barrelRotationDeg: Double = {
            guard isStylus else { return 0.0 }
            let raw = Double(event.rotation)
            return raw.isFinite ? raw : 0.0
        }()
        let mods = modifierMask(for: event)
        let tsMs = event.timestamp * 1000.0
        if kind == BridgePointerKind.down || kind == BridgePointerKind.move {
            lastContactCanvasPoint = canvasPt
            lastContactDeviceType = dev
            lastDispatchTsMs = tsMs
            lastDispatchUptimeMs = ProcessInfo.processInfo.systemUptime * 1000.0
        } else if kind == BridgePointerKind.up || kind == BridgePointerKind.cancel {
            lastContactCanvasPoint = nil
        }
        let prevLiveDiam = misarin_bridge_live_brush_cursor_diameter()
        let changed = misarin_bridge_pointer_event_ext(
            kind,
            Double(canvasPt.x),
            Double(canvasPt.y),
            pressure,
            tiltX,
            tiltY,
            barrelRotationDeg,
            dev,
            mods,
            tsMs
        )
        let nextLiveDiam = misarin_bridge_live_brush_cursor_diameter()
        let liveCursorDiamChanged = nextLiveDiam != prevLiveDiam
        if kind == BridgePointerKind.hover {
            let ov = renderer.refreshOverlayDetailed(force: false)
            if ov.overlayChanged {
                syncTextEditingStateFromOverlay()
            }
            let curKind = renderer.cursorKind
            let curInText = renderer.isHoveringActiveTextBounds(viewSize: bounds.size)
            let curTextCursor = renderer.textHoverCursor
            let curInPaint = renderer.hoverViewPoint != nil
            let curResizing = renderer.overlay?.cursor.resizing == true
            if ov.overlayChanged
                || curKind != lastCursorKind
                || curInText != lastHoverInTextBounds
                || curTextCursor != lastTextHoverCursor
                || curInPaint != lastHoverInPaintArea
                || curResizing != lastCursorResizing
            {
                lastCursorKind = curKind
                lastHoverInTextBounds = curInText
                lastTextHoverCursor = curTextCursor
                lastHoverInPaintArea = curInPaint
                lastCursorResizing = curResizing
                updateCursor()
            }
            if ov.overlayChanged {
                requestRedraw(
                    metal: ov.viewportChanged,
                    overlay: true,
                    ruler: ov.viewportChanged,
                    cursor: true
                )
            } else if !renderer.hasMetalBackend {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        } else {
            if liveCursorDiamChanged && renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            if changed != 0 {
                // Never synchronously copy pixels or redraw overlays inside mouseDragged:
                // let the VSync CADisplayLink pull dirty pixels and ONLY redraw overlay if overlay_rev advanced.
                pendingBridgeSync = true
                requestRedraw(
                    metal: true,
                    overlay: false,
                    ruler: false,
                    cursor: liveCursorDiamChanged && !renderer.hasMetalBackend
                )
            } else if liveCursorDiamChanged && !renderer.hasMetalBackend {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        }
    }

    override func tabletProximity(with event: NSEvent) {
        isTabletProximityActive = event.isEnteringProximity
        isTabletEraser = event.isEnteringProximity && event.pointingDeviceType == .eraser
        super.tabletProximity(with: event)
    }

    override func tabletPoint(with event: NSEvent) {
        if event.pressure > 0 {
            sendPointer(BridgePointerKind.move, event: event)
        } else {
            if isModalOccluded || !isPointerUnoccludedInCanvas() {
                clearHoverAndRestoreCursor()
                return
            }
            sendPointer(BridgePointerKind.hover, event: event)
        }
    }

    override func mouseDown(with event: NSEvent) {
        if let win = window, win.firstResponder !== self {
            win.makeFirstResponder(self)
        }
        let local = convert(event.locationInWindow, from: nil)
        if local.x < CanvasSurfaceRenderer.rulerThickness || local.y < CanvasSurfaceRenderer.rulerThickness {
            return
        }
        // Ensure activeTool / cursorKind are current before routing click (zero work if overlay_rev unchanged).
        _ = renderer.refreshOverlayDetailed(force: false)
        if spacePressed {
            middlePanning = true
            lastPanPoint = local
            updateCursor()
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
            return
        }
        if renderer.activeTool == "hand" {
            toolPanning = true
            lastPanPoint = local
            updateCursor()
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
            return
        }
        if renderer.activeTool == "rotate" {
            toolRotating = true
            lastPanPoint = local
            rotateStartDeg = renderer.rotationDeg
            rotateDragAccumRad = 0.0
            updateCursor()
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
            return
        }
        if isCanvasTextEditingActive() && event.clickCount >= 2 {
            let canvasPt = renderer.viewToCanvas(local, viewSize: bounds.size)
            let mods = modifierMask(for: event)
            if misarin_bridge_text_pointer_click(
                Double(canvasPt.x),
                Double(canvasPt.y),
                UInt32(event.clickCount),
                mods
            ) != 0 {
                didMutateCanvasText()
                inputContext?.invalidateCharacterCoordinates()
            }
            return
        }
        pointerDown = true
        sendPointer(BridgePointerKind.down, event: event)
        if renderer.cursorKind == "text" || isCanvasTextEditingActive() {
            _ = renderer.refreshOverlayDetailed(force: false)
            syncTextEditingStateFromOverlay()
            if isCanvasTextEditingActive() {
                resetCaretBlink()
                requestRedraw(metal: false, overlay: true, ruler: false, cursor: false)
            }
        }
        updateCursor()
    }

    override func mouseDragged(with event: NSEvent) {
        if middlePanning || toolPanning {
            let cur = convert(event.locationInWindow, from: nil)
            let dx = Double(cur.x - lastPanPoint.x)
            let dy = Double(cur.y - lastPanPoint.y)
            lastPanPoint = cur
            renderer.hoverViewPoint = hoverPointInPaintArea(cur)
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            pendingPanDx += dx
            pendingPanDy += dy
            resumeDisplayLink()
            return
        }
        if toolRotating {
            let cur = convert(event.locationInWindow, from: nil)
            let dx = Double(cur.x - lastPanPoint.x)
            lastPanPoint = cur
            renderer.hoverViewPoint = hoverPointInPaintArea(cur)
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            let dRad = dx * 0.005
            rotateDragAccumRad += dRad
            if event.modifierFlags.contains(.shift) {
                let rawDeg = rotateStartDeg + rotateDragAccumRad * (180.0 / .pi)
                let snappedDeg = (rawDeg / 15.0).rounded() * 15.0
                let effectiveDeg = renderer.rotationDeg + pendingRotateRad * (180.0 / .pi)
                var deltaDeg = (snappedDeg - effectiveDeg).truncatingRemainder(dividingBy: 360.0)
                if deltaDeg > 180.0 { deltaDeg -= 360.0 }
                if deltaDeg < -180.0 { deltaDeg += 360.0 }
                if abs(deltaDeg) > 1e-4 {
                    pendingRotateRad += deltaDeg * (.pi / 180.0)
                    pendingRotateFocalDx = 0.0
                    pendingRotateFocalDy = 0.0
                    resumeDisplayLink()
                }
            } else if abs(dRad) > 1e-6 {
                pendingRotateRad += dRad
                pendingRotateFocalDx = 0.0
                pendingRotateFocalDy = 0.0
                resumeDisplayLink()
            }
            return
        }
        sendPointer(BridgePointerKind.move, event: event)
    }

    override func mouseUp(with event: NSEvent) {
        if middlePanning || toolPanning {
            middlePanning = false
            toolPanning = false
            renderer.hoverViewPoint = hoverPointInPaintArea(convert(event.locationInWindow, from: nil))
            pendingGestureEndFlush = true
            updateCursor()
            cursorNeedsSync = true
            resumeDisplayLink()
            return
        }
        if toolRotating {
            toolRotating = false
            renderer.hoverViewPoint = hoverPointInPaintArea(convert(event.locationInWindow, from: nil))
            pendingGestureEndFlush = true
            updateCursor()
            cursorNeedsSync = true
            resumeDisplayLink()
            return
        }
        pointerDown = false
        sendPointer(BridgePointerKind.up, event: event)
        if renderer.cursorKind == "text" || isCanvasTextEditingActive() {
            _ = renderer.refreshOverlayDetailed(force: false)
            syncTextEditingStateFromOverlay()
        }
        updateCursor()
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        rightPointerDown = true
        let local = convert(event.locationInWindow, from: nil)
        renderer.hoverViewPoint = hoverPointInPaintArea(local)
        updateCursor()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        let canvasPt = renderer.viewToCanvas(local, viewSize: bounds.size)
        // Right-click triggers temporary eyedropper via Alt modifier bit.
        let mods = modifierMask(for: event) | BridgeModifiers.alt | BridgeModifiers.secondary
        _ = misarin_bridge_pointer_event(
            BridgePointerKind.down,
            Double(canvasPt.x),
            Double(canvasPt.y),
            1.0,
            0.0,
            0.0,
            BridgeDeviceType.mouse,
            mods,
            event.timestamp * 1000.0
        )
        pendingBridgeSync = true
        resumeDisplayLink()
    }

    override func rightMouseDragged(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        renderer.hoverViewPoint = hoverPointInPaintArea(local)
        if (renderer.hoverViewPoint != nil) != lastHoverInPaintArea {
            updateCursor()
        }
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        let canvasPt = renderer.viewToCanvas(local, viewSize: bounds.size)
        let mods = modifierMask(for: event) | BridgeModifiers.alt | BridgeModifiers.secondary
        _ = misarin_bridge_pointer_event(
            BridgePointerKind.move,
            Double(canvasPt.x),
            Double(canvasPt.y),
            1.0,
            0.0,
            0.0,
            BridgeDeviceType.mouse,
            mods,
            event.timestamp * 1000.0
        )
        pendingBridgeSync = true
        resumeDisplayLink()
    }

    override func rightMouseUp(with event: NSEvent) {
        rightPointerDown = false
        let local = convert(event.locationInWindow, from: nil)
        renderer.hoverViewPoint = hoverPointInPaintArea(local)
        updateCursor()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        let canvasPt = renderer.viewToCanvas(local, viewSize: bounds.size)
        let mods = modifierMask(for: event) | BridgeModifiers.alt | BridgeModifiers.secondary
        _ = misarin_bridge_pointer_event(
            BridgePointerKind.up,
            Double(canvasPt.x),
            Double(canvasPt.y),
            0.0,
            0.0,
            0.0,
            BridgeDeviceType.mouse,
            mods,
            event.timestamp * 1000.0
        )
        pendingBridgeSync = true
        resumeDisplayLink()
    }

    override func otherMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        middlePanning = true
        lastPanPoint = convert(event.locationInWindow, from: nil)
        updateCursor()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        } else {
            requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
        }
    }

    override func otherMouseDragged(with event: NSEvent) {
        guard middlePanning else { return }
        let cur = convert(event.locationInWindow, from: nil)
        let dx = Double(cur.x - lastPanPoint.x)
        let dy = Double(cur.y - lastPanPoint.y)
        lastPanPoint = cur
        renderer.hoverViewPoint = hoverPointInPaintArea(cur)
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        pendingPanDx += dx
        pendingPanDy += dy
        resumeDisplayLink()
    }

    override func otherMouseUp(with event: NSEvent) {
        if middlePanning {
            middlePanning = false
            renderer.hoverViewPoint = hoverPointInPaintArea(convert(event.locationInWindow, from: nil))
            pendingGestureEndFlush = true
            updateCursor()
            cursorNeedsSync = true
            resumeDisplayLink()
        }
    }

    override func mouseEntered(with event: NSEvent) {
        if isModalOccluded || !isPointerUnoccludedInCanvas() {
            clearHoverAndRestoreCursor()
            if isPointerInSelfRulerArea() {
                setVisibleCursor(.arrow)
            }
            return
        }
        let local = convert(event.locationInWindow, from: nil)
        renderer.hoverViewPoint = hoverPointInPaintArea(local)
        updateCursor()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
    }

    override func mouseMoved(with event: NSEvent) {
        if isModalOccluded || !isPointerUnoccludedInCanvas() {
            let hadHover = renderer.hoverViewPoint != nil
            clearHoverAndRestoreCursor()
            if isPointerInSelfRulerArea() {
                setVisibleCursor(.arrow)
            }
            if hadHover {
                _ = misarin_bridge_pointer_event(
                    BridgePointerKind.cancel,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    BridgeDeviceType.mouse,
                    0,
                    event.timestamp * 1000.0
                )
                pendingBridgeSync = true
                if !renderer.hasMetalBackend {
                    requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
                } else {
                    resumeDisplayLink()
                }
            }
            return
        }
        sendPointer(BridgePointerKind.hover, event: event)
    }

    override func mouseExited(with event: NSEvent) {
        let activeDrag = (pointerDown || rightPointerDown) && !isModalOccluded && isWindowActiveForCursor
        guard !activeDrag else { return }
        renderer.hoverViewPoint = nil
        lastHoverInTextBounds = false
        lastHoverInPaintArea = false
        restoreArrowCursorIfHidden()
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        if !pointerDown && !rightPointerDown {
            _ = misarin_bridge_pointer_event(
                BridgePointerKind.cancel,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                BridgeDeviceType.mouse,
                0,
                event.timestamp * 1000.0
            )
            pendingBridgeSync = true
        }
        if !renderer.hasMetalBackend {
            requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
        } else {
            resumeDisplayLink()
        }
    }

    override func scrollWheel(with event: NSEvent) {
        let flags = event.modifierFlags
        let isDiscreteWheel = !event.hasPreciseScrollingDeltas
        let local = convert(event.locationInWindow, from: nil)
        let (focalDx, focalDy) = renderer.focalOffset(for: local, viewSize: bounds.size)
        if isDiscreteWheel {
            let delta = Double(event.scrollingDeltaY)
            guard abs(delta) > 1e-4 else { return }
            let step = delta > 0 ? 1.12 : (1.0 / 1.12)
            dampedZoomRemainingFactor = max(0.05, min(20.0, dampedZoomRemainingFactor * step))
            dampedZoomFocalDx = focalDx
            dampedZoomFocalDy = focalDy
            dampedZoomNeedsEndFlush = true
            resumeDisplayLink()
        } else if flags.contains(.command) || flags.contains(.control) || flags.contains(.option) {
            let delta = Double(event.scrollingDeltaY)
            guard abs(delta) > 1e-4 else { return }
            let step = pow(1.008, delta)
            pendingDirectZoomFactor = max(0.1, min(10.0, pendingDirectZoomFactor * step))
            pendingDirectZoomFocalDx = focalDx
            pendingDirectZoomFocalDy = focalDy
            if event.phase == .ended || event.momentumPhase == .ended {
                pendingGestureEndFlush = true
            }
            resumeDisplayLink()
        } else {
            let dx = Double(event.scrollingDeltaX)
            let dy = Double(event.scrollingDeltaY)
            pendingPanDx += dx
            pendingPanDy += dy
            if event.phase == .ended || event.momentumPhase == .ended {
                pendingGestureEndFlush = true
            }
            resumeDisplayLink()
        }
    }

    override func magnify(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let (focalDx, focalDy) = renderer.focalOffset(for: local, viewSize: bounds.size)
        let scale = max(0.25, min(4.0, 1.0 + Double(event.magnification)))
        pendingDirectZoomFactor = max(0.1, min(10.0, pendingDirectZoomFactor * scale))
        pendingDirectZoomFocalDx = focalDx
        pendingDirectZoomFocalDy = focalDy
        if event.phase == .ended || event.phase == .cancelled {
            pendingGestureEndFlush = true
        }
        resumeDisplayLink()
    }

    override func rotate(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let (focalDx, focalDy) = renderer.focalOffset(for: local, viewSize: bounds.size)
        let rad = -Double(event.rotation) * .pi / 180.0
        pendingRotateRad += rad
        pendingRotateFocalDx = focalDx
        pendingRotateFocalDy = focalDy
        if event.phase == .ended || event.phase == .cancelled {
            pendingGestureEndFlush = true
        }
        resumeDisplayLink()
    }

    @discardableResult
    private func dispatchTextKeyAction(_ action: UInt32, modifiers: UInt32 = 0) -> Bool {
        let changed = misarin_bridge_text_key_action(action, modifiers) != 0
        if changed {
            didMutateCanvasText()
            inputContext?.invalidateCharacterCoordinates()
        } else {
            resetCaretBlink()
        }
        return changed
    }

    private func handleCanvasTextShortcut(_ event: NSEvent) -> Bool {
        guard isCanvasTextEditingActive() else { return false }
        // Never bypass active IME composition (e.g. Esc / Return must reach the input method).
        if hasMarkedText() {
            return false
        }
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)

        // Keypad Enter commits the active text session (Photoshop convention)
        if event.keyCode == 76 && !flags.contains(.shift) && !flags.contains(.option) {
            _ = dispatchTextKeyAction(BridgeTextAction.commit)
            return true
        }

        // Option+Cmd+Arrow or Ctrl+Option+Arrow -> letter spacing / line height adjustments
        // (keeps Option+Left/Right free for macOS native word navigation via interpretKeyEvents)
        if flags.contains(.option) && (flags.contains(.command) || flags.contains(.control)) {
            switch event.keyCode {
            case 123: // Left
                _ = dispatchTextKeyAction(BridgeTextAction.decreaseLetterSpacing)
                return true
            case 124: // Right
                _ = dispatchTextKeyAction(BridgeTextAction.increaseLetterSpacing)
                return true
            case 126: // Up
                _ = dispatchTextKeyAction(BridgeTextAction.decreaseLineHeight)
                return true
            case 125: // Down
                _ = dispatchTextKeyAction(BridgeTextAction.increaseLineHeight)
                return true
            default:
                break
            }
        }

        guard flags.contains(.command), !flags.contains(.option), !flags.contains(.control) else {
            return false
        }

        // Cmd+Return commits the active text session
        if event.keyCode == 36 || event.keyCode == 76 {
            _ = dispatchTextKeyAction(BridgeTextAction.commit)
            return true
        }

        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        if flags.contains(.shift) {
            if chars == "z" {
                _ = dispatchTextKeyAction(BridgeTextAction.redo)
                return true
            }
            if chars == "," || chars == "<" || event.keyCode == 43 {
                _ = dispatchTextKeyAction(BridgeTextAction.decreaseFontSize)
                return true
            }
            if chars == "." || chars == ">" || event.keyCode == 47 {
                _ = dispatchTextKeyAction(BridgeTextAction.increaseFontSize)
                return true
            }
            return false
        }

        switch chars {
        case "a":
            _ = dispatchTextKeyAction(BridgeTextAction.selectAll)
            return true
        case "c":
            if let text = bridgeTextCopySelection(cut: false) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
            resetCaretBlink()
            return true
        case "x":
            if let text = bridgeTextCopySelection(cut: true) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
                didMutateCanvasText()
                inputContext?.invalidateCharacterCoordinates()
            } else {
                resetCaretBlink()
            }
            return true
        case "v":
            if let pasted = NSPasteboard.general.string(forType: .string), !pasted.isEmpty {
                let normalized = pasted
                    .replacingOccurrences(of: "\r\n", with: "\n")
                    .replacingOccurrences(of: "\r", with: "\n")
                if bridgeTextInsert(normalized) {
                    didMutateCanvasText()
                    inputContext?.invalidateCharacterCoordinates()
                }
            }
            return true
        case "z":
            _ = dispatchTextKeyAction(BridgeTextAction.undo)
            return true
        case "b":
            _ = dispatchTextKeyAction(BridgeTextAction.toggleBold)
            return true
        case "i":
            _ = dispatchTextKeyAction(BridgeTextAction.toggleItalic)
            return true
        case "u":
            _ = dispatchTextKeyAction(BridgeTextAction.toggleUnderline)
            return true
        default:
            return false
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if isCanvasTextEditingActive(), window?.firstResponder === self {
            if handleCanvasTextShortcut(event) {
                return true
            }
        }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if isCanvasTextEditingActive() {
            if handleCanvasTextShortcut(event) {
                return
            }
            interpretKeyEvents([event])
            return
        }
        if event.keyCode == 49 { // Space -> temporary Hand pan
            if isModalOccluded || !isWindowActiveForCursor {
                clearHoverAndRestoreCursor(resetSpacePan: true)
                super.keyDown(with: event)
                return
            }
            if !spacePressed {
                spacePressed = true
                updateCursor()
                if renderer.hasMetalBackend {
                    cursorController.sync(renderer: renderer, viewSize: bounds.size)
                } else {
                    requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
                }
            }
            return
        }
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if flags.contains(.command) {
            let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
            if chars == "z" {
                if flags.contains(.shift) {
                    redo(nil)
                } else {
                    undo(nil)
                }
                return
            }
            if chars == "0" {
                onResetView?()
                return
            }
        }
        super.keyDown(with: event)
    }

    override func keyUp(with event: NSEvent) {
        if event.keyCode == 49 {
            if isCanvasTextEditingActive() && !spacePressed && !middlePanning {
                super.keyUp(with: event)
                return
            }
            let wasPanning = middlePanning
            spacePressed = false
            middlePanning = false
            updateCursor()
            if wasPanning {
                pendingGestureEndFlush = true
                cursorNeedsSync = true
                resumeDisplayLink()
            } else if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
            return
        }
        super.keyUp(with: event)
    }

    override func doCommand(by selector: Selector) {
        guard isCanvasTextEditingActive() else {
            return
        }
        switch selector {
        case #selector(NSResponder.moveLeft(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.left, modifiers: 0)
        case #selector(NSResponder.moveRight(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.right, modifiers: 0)
        case #selector(NSResponder.moveUp(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.up, modifiers: 0)
        case #selector(NSResponder.moveDown(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.down, modifiers: 0)
        case #selector(NSResponder.moveLeftAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.left, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveRightAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.right, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveUpAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.up, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveDownAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.down, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveWordLeft(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.left, modifiers: BridgeModifiers.alt)
        case #selector(NSResponder.moveWordRight(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.right, modifiers: BridgeModifiers.alt)
        case #selector(NSResponder.moveWordLeftAndModifySelection(_:)):
            _ = dispatchTextKeyAction(
                BridgeTextAction.left,
                modifiers: BridgeModifiers.alt | BridgeModifiers.shift
            )
        case #selector(NSResponder.moveWordRightAndModifySelection(_:)):
            _ = dispatchTextKeyAction(
                BridgeTextAction.right,
                modifiers: BridgeModifiers.alt | BridgeModifiers.shift
            )
        case #selector(NSResponder.moveToBeginningOfLine(_:)),
             #selector(NSResponder.moveToLeftEndOfLine(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.home, modifiers: 0)
        case #selector(NSResponder.moveToEndOfLine(_:)),
             #selector(NSResponder.moveToRightEndOfLine(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.end, modifiers: 0)
        case #selector(NSResponder.moveToBeginningOfLineAndModifySelection(_:)),
             #selector(NSResponder.moveToLeftEndOfLineAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.home, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveToEndOfLineAndModifySelection(_:)),
             #selector(NSResponder.moveToRightEndOfLineAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.end, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveToBeginningOfDocument(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.docStart, modifiers: 0)
        case #selector(NSResponder.moveToEndOfDocument(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.docEnd, modifiers: 0)
        case #selector(NSResponder.moveToBeginningOfDocumentAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.docStart, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.moveToEndOfDocumentAndModifySelection(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.docEnd, modifiers: BridgeModifiers.shift)
        case #selector(NSResponder.deleteBackward(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.backspace, modifiers: 0)
        case #selector(NSResponder.deleteForward(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.delete, modifiers: 0)
        case #selector(NSResponder.deleteWordBackward(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.backspace, modifiers: BridgeModifiers.alt)
        case #selector(NSResponder.deleteWordForward(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.delete, modifiers: BridgeModifiers.alt)
        case #selector(NSResponder.deleteToBeginningOfLine(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.backspace, modifiers: BridgeModifiers.meta)
        case #selector(NSResponder.insertNewline(_:)),
             #selector(NSResponder.insertLineBreak(_:)),
             #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.newline, modifiers: 0)
        case #selector(NSResponder.insertTab(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.tab, modifiers: 0)
        case #selector(NSResponder.selectAll(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.selectAll, modifiers: 0)
        case #selector(NSResponder.cancelOperation(_:)):
            _ = dispatchTextKeyAction(BridgeTextAction.cancel, modifiers: 0)
        default:
            break
        }
    }
}

extension MacCanvasSurfaceView: @preconcurrency NSTextInputClient {
    private func extractInputString(_ string: Any) -> String {
        if let s = string as? String {
            return s
        }
        if let attr = string as? NSAttributedString {
            return attr.string
        }
        return ""
    }

    func insertText(_ string: Any, replacementRange: NSRange) {
        guard isCanvasTextEditingActive() else { return }
        if replacementRange.location != NSNotFound {
            let loc = UInt32(max(0, replacementRange.location))
            let len = UInt32(max(0, replacementRange.length))
            _ = misarin_bridge_text_set_selection_utf16(loc, len)
        }
        let text = extractInputString(string)
        _ = bridgeTextInsert(text)
        didMutateCanvasText()
        inputContext?.invalidateCharacterCoordinates()
    }

    func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        guard isCanvasTextEditingActive() else { return }
        if replacementRange.location != NSNotFound {
            let loc = UInt32(max(0, replacementRange.location))
            let len = UInt32(max(0, replacementRange.length))
            _ = misarin_bridge_text_set_selection_utf16(loc, len)
        }
        let text = extractInputString(string)
        let selLoc: UInt32
        let selLen: UInt32
        if selectedRange.location == NSNotFound {
            selLoc = UInt32(text.utf16.count)
            selLen = 0
        } else {
            selLoc = UInt32(max(0, selectedRange.location))
            selLen = UInt32(max(0, selectedRange.length))
        }
        _ = bridgeTextSetPreedit(text, selStartUtf16: selLoc, selLenUtf16: selLen)
        didMutateCanvasText()
        inputContext?.invalidateCharacterCoordinates()
    }

    func unmarkText() {
        guard isCanvasTextEditingActive() else { return }
        _ = misarin_bridge_text_clear_preedit()
        didMutateCanvasText()
        inputContext?.invalidateCharacterCoordinates()
    }

    func selectedRange() -> NSRange {
        guard let state = bridgeTextGetImeState() else {
            return NSRange(location: NSNotFound, length: 0)
        }
        return NSRange(location: Int(state.selLoc), length: Int(state.selLen))
    }

    func markedRange() -> NSRange {
        guard let state = bridgeTextGetImeState(), state.markedLen > 0 else {
            return NSRange(location: NSNotFound, length: 0)
        }
        return NSRange(location: Int(state.markedLoc), length: Int(state.markedLen))
    }

    func hasMarkedText() -> Bool {
        markedRange().location != NSNotFound
    }

    func attributedSubstring(
        forProposedRange range: NSRange,
        actualRange: NSRangePointer?
    ) -> NSAttributedString? {
        guard isCanvasTextEditingActive(), range.location != NSNotFound else {
            return nil
        }
        let full = bridgeTextGetContentUtf8()
        let nsStr = full as NSString
        let totalLen = nsStr.length
        let start = min(max(0, range.location), totalLen)
        let end = min(max(start, range.location + max(0, range.length)), totalLen)
        let clamped = NSRange(location: start, length: end - start)
        actualRange?.pointee = clamped
        return NSAttributedString(string: nsStr.substring(with: clamped))
    }

    func validAttributesForMarkedText() -> [NSAttributedString.Key] {
        []
    }

    func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let win = window, let state = bridgeTextGetImeState() else {
            return .zero
        }
        actualRange?.pointee = range
        let p0 = renderer.canvasToView(
            CGPoint(x: CGFloat(state.x0), y: CGFloat(state.y0)),
            viewSize: bounds.size
        )
        let p1 = renderer.canvasToView(
            CGPoint(x: CGFloat(state.x1), y: CGFloat(state.y1)),
            viewSize: bounds.size
        )
        let minX = min(p0.x, p1.x)
        let minY = min(p0.y, p1.y)
        let width = max(2.0, abs(p1.x - p0.x))
        let height = max(14.0, abs(p1.y - p0.y))
        let viewRect = NSRect(x: minX, y: minY, width: width, height: height)
        let winRect = convert(viewRect, to: nil)
        return win.convertToScreen(winRect)
    }

    func characterIndex(for point: NSPoint) -> Int {
        0
    }
}

private struct MacCanvasSurfaceRepresentable: NSViewRepresentable {
    let props: CanvasSurfaceNativeProps
    let actions: CanvasSurfaceNativeActions
    let dark: Bool
    let chrome: CanvasChrome

    func makeNSView(context: Context) -> MacCanvasSurfaceView {
        let view = MacCanvasSurfaceView(frame: .zero)
        let enabled = props.showTooltips
        if BernTooltipSettings.shared.enabled != enabled {
            DispatchQueue.main.async {
                BernTooltipSettings.shared.setEnabled(enabled)
            }
        }
        view.updateHistory(props, actions)
        view.onResetView = actions.resetView
        view.filterRadiusActive = props.filterRadiusActive
        view.setModalOccluded(props.modalOpen)
        _ = view.renderer.applyProps(props, dark: dark, chrome: chrome)
        _ = view.renderer.pollAndSyncDetailed(force: true)
        view.requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        return view
    }

    func updateNSView(_ view: MacCanvasSurfaceView, context: Context) {
        let enabled = props.showTooltips
        if BernTooltipSettings.shared.enabled != enabled {
            DispatchQueue.main.async {
                BernTooltipSettings.shared.setEnabled(enabled)
            }
        }
        view.updateHistory(props, actions)
        view.onResetView = actions.resetView
        view.filterRadiusActive = props.filterRadiusActive
        view.setModalOccluded(props.modalOpen)
        let change = view.renderer.applyProps(props, dark: dark, chrome: chrome)
        // NEVER perform synchronous pixel pulls or Metal/CG rendering inside SwiftUI's updateNSView
        // transaction — coalesce onto the next CADisplayLink VSync tick so sliders & RunLoop stay responsive.
        if change.viewportOrAppearanceChanged {
            view.markPropsAppearanceDirty()
        } else if change.revisionChanged || view.renderer.hasBridgeChanges() {
            view.markPendingSync()
        }
    }

    static func dismantleNSView(_ nsView: MacCanvasSurfaceView, coordinator: ()) {
        nsView.teardownForDetach()
    }
}
#endif

// MARK: - iPadOS / iOS UIKit High-Refresh Canvas (`UIViewRepresentable` + `UIView`)

#if os(iOS)
@MainActor
private final class CanvasOuterTouchBlockerGestureRecognizer: UIGestureRecognizer, UIGestureRecognizerDelegate {
    private weak var canvasView: IOSCanvasSurfaceView?
    private var blockedTouches: Set<UITouch> = []

    init(canvasView: IOSCanvasSurfaceView) {
        self.canvasView = canvasView
        super.init(target: nil, action: nil)
        allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        cancelsTouchesInView = true
        delaysTouchesBegan = true
        delaysTouchesEnded = false
        delegate = self
    }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard touch.type == .direct, let canvasView else { return false }
        let isCanvasTouch = (touch.view === canvasView)
            || (touch.view?.isDescendant(of: canvasView) ?? false)
        if isCanvasTouch || canvasView.shouldAllowCanvasOverlayTouchDuringHover(touch) {
            return false
        }
        let isAlreadyBlocking = (state == .began || state == .changed || !blockedTouches.isEmpty)
        return isAlreadyBlocking || canvasView.isOuterUiTouchGuardActiveNow()
    }

    override func canPrevent(_ preventedGestureRecognizer: UIGestureRecognizer) -> Bool {
        if preventedGestureRecognizer === self {
            return false
        }
        guard let canvasView else { return false }
        guard let preventedView = preventedGestureRecognizer.view else { return true }
        if preventedView === canvasView || preventedView.isDescendant(of: canvasView) {
            return false
        }
        return true
    }

    override func canBePrevented(by preventingGestureRecognizer: UIGestureRecognizer) -> Bool {
        false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesBegan(touches, with: event)
        guard let canvasView else {
            for touch in touches {
                ignore(touch, for: event)
            }
            return
        }

        let isAlreadyBlocking = (state == .began || state == .changed || !blockedTouches.isEmpty)
        let shouldBlock = isAlreadyBlocking || canvasView.isOuterUiTouchGuardActiveNow()
        var newlyBlocked = false

        for touch in touches {
            let isCanvasTouch = (touch.view === canvasView)
                || (touch.view?.isDescendant(of: canvasView) ?? false)
            if shouldBlock && touch.type == .direct && !isCanvasTouch
                && !canvasView.shouldAllowCanvasOverlayTouchDuringHover(touch)
            {
                blockedTouches.insert(touch)
                newlyBlocked = true
            } else {
                ignore(touch, for: event)
            }
        }

        if newlyBlocked {
            if state == .possible {
                state = .began
            } else if state == .began || state == .changed {
                state = .changed
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesMoved(touches, with: event)
        if !blockedTouches.isDisjoint(with: touches) && (state == .began || state == .changed) {
            state = .changed
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesEnded(touches, with: event)
        blockedTouches.subtract(touches)
        if blockedTouches.isEmpty && (state == .began || state == .changed) {
            state = .ended
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesCancelled(touches, with: event)
        blockedTouches.subtract(touches)
        if blockedTouches.isEmpty && (state == .began || state == .changed) {
            state = .cancelled
        }
    }

    override func reset() {
        super.reset()
        blockedTouches.removeAll()
    }
}

@MainActor
private final class IOSCanvasSurfaceView: UIView, UIPencilInteractionDelegate, UIKeyInput {

    let renderer = CanvasSurfaceRenderer()
    var onUndo: (@MainActor () -> Void)?
    var onRedo: (@MainActor () -> Void)?
    var onResetView: (@MainActor () -> Void)?

    private nonisolated(unsafe) var displayLink: CADisplayLink?
    private nonisolated(unsafe) var caretBlinkTimer: Timer?
    private nonisolated(unsafe) var lifecycleObservers: [NSObjectProtocol] = []
    private var frameClockPaused: Bool = false
    private var metalLayer: CanvasMetalLayer?
    private var overlayLayer: CanvasOverlayLayer?
    private let cursorController = CanvasCursorLayerController()
    private var lastLayoutBounds: CGRect = .zero
    private var lastLayoutScale: CGFloat = 0.0
    private var overlayLayerHasContent: Bool = false
    private var hasRenderedOnce: Bool = false
    private var pendingBridgeSync: Bool = true
    private var metalNeedsRender: Bool = true
    private var rulerNeedsRender: Bool = true
    private var overlayNeedsRender: Bool = true
    private var cursorNeedsSync: Bool = true
    private var lastTextSessionActive: Bool = false
    private var lastTextSessionSeq: UInt64 = 0
    private var lastTextCaretRev: UInt64 = 0

    // VSync frame-batched touch gesture accumulators (zero JSON during pan/pinch/rotate).
    private var pendingPanDx: Double = 0.0
    private var pendingPanDy: Double = 0.0
    private var pendingZoomFactor: Double = 1.0
    private var pendingRotateRad: Double = 0.0
    private var pendingFocalDx: Double = 0.0
    private var pendingFocalDy: Double = 0.0
    private var pendingGestureEndFlush: Bool = false

    private struct BufferedTouchSample {
        let viewLocation: CGPoint
        let canvasPoint: CGPoint
        let pressure: Double
        let tiltX: Double
        let tiltY: Double
        let barrelRotationDeg: Double
        let altitudeDeg: Double
        let azimuthDeg: Double
        let deviceType: UInt32
        let modifiers: UInt32
        let timestampMs: Double
    }

    private struct PendingDirectTouch {
        let touch: UITouch
        let startLocation: CGPoint
        let downMediaTime: TimeInterval
        let tapCount: Int
        let downSample: BufferedTouchSample
        var moveSamples: [BufferedTouchSample]
        var maxMoveDist: CGFloat
    }

    // Gesture-competition hold window for direct finger touches (zero latency for Pencil/mouse).
    private static let directTouchBufferDelay: TimeInterval = 0.055
    private static let directTouchBufferMoveThresholdPt: CGFloat = 10.0
    private var pendingDirectTouch: PendingDirectTouch?
    private nonisolated(unsafe) var pendingDirectTouchTimer: Timer?
    private var pendingDirectTouchGeneration: UInt64 = 0

    private var activeTouchOrder: [UITouch] = []
    private var activeStrokeTouch: UITouch?
    private var lastStrokeCanvasPoint: CGPoint?
    private var lastStrokeEstimationUpdateIndex: NSNumber?
    private var lastStrokeDeviceType: UInt32 = BridgeDeviceType.touch
    private var activeToolTouch: UITouch?
    private var isPencilHoverActive: Bool = false
    private var uiTouchGuardCooldownUntil: TimeInterval = 0.0
    private static let uiTouchGuardCooldownDuration: TimeInterval = 0.22
    private nonisolated(unsafe) var outerUiTouchBlocker: CanvasOuterTouchBlockerGestureRecognizer?
    private nonisolated(unsafe) weak var outerUiTouchBlockerWindow: UIWindow?
    private var toolPanning = false
    private var toolRotating = false
    private var lastToolTouchPoint: CGPoint = .zero
    private var lastDispatchTsMs: Double = 0.0
    private var lastDispatchMediaMs: Double = 0.0
    private var multiTouchStartTime: TimeInterval = 0
    private var multiTouchFirstDownTime: TimeInterval = 0
    private var multiTouchMaxCount: Int = 0
    private var multiTouchMaxFingerTravel: CGFloat = 0
    private var multiTouchTapEligible: Bool = false
    private var multiTouchTransformLocked: Bool = false
    private var multiTouchEverReleasedFinger: Bool = false
    private var multiTouchCanceled: Bool = false
    private var multiInitialCentroid: CGPoint = .zero
    private var multiInitialSpan: CGFloat = 0
    private var multiInitialAngle: CGFloat = 0
    private var prevMultiCentroid: CGPoint = .zero
    private var prevMultiSpan: CGFloat = 0
    private var prevMultiAngle: CGFloat = 0
    private var isMultiTouchGestureActive = false
    private var lastMultiTouchTransformEndTime: TimeInterval = 0
    private var activeTouchStartLocations: [ObjectIdentifier: CGPoint] = [:]
    private var activeTouchDownTimes: [ObjectIdentifier: TimeInterval] = [:]
    private let pencilTapFeedback = UISelectionFeedbackGenerator()
    private let pencilSqueezeFeedback = UIImpactFeedbackGenerator(style: .light)

    // Multi-touch tap vs. pinch/pan/rotate mutual exclusion thresholds (points / seconds).
    private static let multiTapMaxDuration: TimeInterval = 0.26
    private static let multiTapMaxStagger: TimeInterval = 0.14
    private static let multiTapMaxFingerTravelPt: CGFloat = 14.0
    private static let multiTapMaxCentroidTravelPt: CGFloat = 12.0
    private static let multiTapMaxSpanDeltaPt: CGFloat = 10.0
    private static let multiTapMaxScaleDelta: CGFloat = 0.06
    private static let multiTapMinScaleSpanPt: CGFloat = 20.0
    private static let multiTapMaxRotationRad: CGFloat = 0.087266 // ~5 deg
    private static let postMultiTouchTransformCooldown: TimeInterval = 0.18

    // Single-finger double-tap undo state (pure direct touch only; zero-residue rollback when touchDrawingEnabled).
    private static let singleTapMaxDuration: TimeInterval = 0.26
    private static let singleTapMaxMovePt: CGFloat = 20.0
    private static let doubleTapMaxGap: TimeInterval = 0.32
    private static let doubleTapMaxDistPt: CGFloat = 44.0

    private var hasLastSingleTap: Bool = false
    private var lastSingleTapUpTime: TimeInterval = 0.0
    private var lastSingleTapDownLoc: CGPoint = .zero
    private var tap1CommittedUndo: Bool = false

    private var trackingSingleTapTouch: UITouch?
    private var trackingSingleTapDownTime: TimeInterval = 0.0
    private var trackingSingleTapDownLoc: CGPoint = .zero
    private var trackingSingleTapMaxDist: CGFloat = 0.0
    private var trackingSingleTapMaxTouchCount: Int = 0
    private var trackingSingleTapStartPixelRev: UInt64 = 0
    private var trackingSingleTapStartOverlayRev: UInt64 = 0
    private var trackingSingleTapTool: String = "pen"
    private var trackingSingleTapTouchDrawing: Bool = true
    private var pendingSingleFingerDoubleTap: Bool = false
    private var tap2DownPixelRev: UInt64 = 0
    private var tap2DownOverlayRev: UInt64 = 0

    private var currentDisplayScale: CGFloat {
        let s = traitCollection.displayScale
        return s > 0 ? s : UIScreen.main.scale
    }

    private var hasPendingViewportGesture: Bool {
        abs(pendingPanDx) > 1e-6
            || abs(pendingPanDy) > 1e-6
            || abs(pendingZoomFactor - 1.0) > 1e-6
            || abs(pendingRotateRad) > 1e-6
            || pendingGestureEndFlush
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        contentMode = .redraw
        backgroundColor = .clear
        setupLayers()
        installInteractions()
    }

    private func setupLayers() {
        let applePlatform = UIDevice.current.userInterfaceIdiom == .pad ? "iPadOS" : "iOS"
        guard let metal = renderer.metalBackend else {
            reportRenderBackendToBridge(platform: applePlatform, backend: "CGContext (Software)")
            return
        }
        let scale = currentDisplayScale

        // Rulers & 1px canvas border are rendered directly inside the single Metal pass.
        let ml = CanvasMetalLayer()
        ml.renderer = renderer
        ml.device = metal.device
        ml.pixelFormat = .bgra8Unorm
        ml.framebufferOnly = true
        ml.presentsWithTransaction = false
        ml.isOpaque = true
        ml.isGeometryFlipped = false
        ml.zPosition = 0
        ml.frame = bounds
        ml.contentsScale = scale
        layer.addSublayer(ml)
        metalLayer = ml
        let gpuName = metal.device.name.trimmingCharacters(in: .whitespacesAndNewlines)
        reportRenderBackendToBridge(
            platform: applePlatform,
            backend: gpuName.isEmpty ? "Metal (CAMetalLayer)" : "Metal (\(gpuName))"
        )

        let ol = CanvasOverlayLayer()
        ol.renderer = renderer
        ol.isOpaque = false
        ol.backgroundColor = nil
        ol.isGeometryFlipped = false
        ol.zPosition = 2
        ol.frame = bounds
        ol.contentsScale = scale
        ol.isHidden = true
        layer.addSublayer(ol)
        overlayLayer = ol
        overlayLayerHasContent = false

        cursorController.attach(to: layer, bounds: bounds, scale: scale)
        lastLayoutBounds = bounds
        lastLayoutScale = scale
    }

    @discardableResult
    private func syncLayerFrames() -> Bool {
        guard let ml = metalLayer,
              let ol = overlayLayer else { return false }
        let scale = currentDisplayScale
        if bounds == lastLayoutBounds && scale == lastLayoutScale {
            return false
        }
        lastLayoutBounds = bounds
        lastLayoutScale = scale
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ml.frame = bounds
        ml.contentsScale = scale
        ol.frame = bounds
        ol.contentsScale = scale
        cursorController.updateLayout(bounds: bounds, scale: scale)
        CATransaction.commit()
        return true
    }

    func markPendingSync() {
        pendingBridgeSync = true
        resumeDisplayLink()
    }

    func markPropsAppearanceDirty() {
        pendingBridgeSync = true
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
    }

    func requestRedraw(
        metal: Bool = true,
        overlay: Bool = false,
        ruler: Bool = false,
        cursor: Bool = false
    ) {
        if renderer.hasMetalBackend {
            if metal || ruler { metalNeedsRender = true }
            if overlay { overlayNeedsRender = true }
            if ruler { rulerNeedsRender = true }
            if cursor { cursorNeedsSync = true }
            if metal || overlay || ruler || cursor {
                resumeDisplayLink()
            }
        } else if metal || overlay || ruler || cursor {
            setNeedsDisplay()
            resumeDisplayLink()
        }
    }

    func flushFrameNow() {
        guard bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        if renderer.hasMetalBackend {
            let layoutChanged = syncLayerFrames()
            if layoutChanged {
                metalNeedsRender = true
                rulerNeedsRender = true
                overlayNeedsRender = true
                cursorNeedsSync = true
            }
            if rulerNeedsRender {
                rulerNeedsRender = false
                metalNeedsRender = true
            }
            if metalNeedsRender, let ml = metalLayer {
                metalNeedsRender = false
                if renderer.renderMetal(
                    to: ml,
                    viewSize: bounds.size,
                    scale: currentDisplayScale
                ) {
                    hasRenderedOnce = true
                }
            }
            if overlayNeedsRender {
                overlayNeedsRender = false
                if renderer.hasActiveVectorOverlay {
                    if !overlayLayerHasContent {
                        CATransaction.begin()
                        CATransaction.setDisableActions(true)
                        overlayLayer?.isHidden = false
                        CATransaction.commit()
                        overlayLayerHasContent = true
                    }
                    overlayLayer?.setNeedsDisplay()
                } else if overlayLayerHasContent {
                    CATransaction.begin()
                    CATransaction.setDisableActions(true)
                    overlayLayer?.isHidden = true
                    overlayLayer?.contents = nil
                    CATransaction.commit()
                    overlayLayerHasContent = false
                }
            }
            if cursorNeedsSync {
                cursorNeedsSync = false
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
        } else if metalNeedsRender || overlayNeedsRender || rulerNeedsRender || cursorNeedsSync {
            metalNeedsRender = false
            overlayNeedsRender = false
            rulerNeedsRender = false
            cursorNeedsSync = false
            setNeedsDisplay()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        displayLink?.invalidate()
        displayLink = nil
        caretBlinkTimer?.invalidate()
        caretBlinkTimer = nil
        pendingDirectTouchTimer?.invalidate()
        pendingDirectTouchTimer = nil
        for observer in lifecycleObservers {
            NotificationCenter.default.removeObserver(observer)
        }
        lifecycleObservers.removeAll()
        if let blocker = outerUiTouchBlocker {
            let win = outerUiTouchBlockerWindow
            outerUiTouchBlocker = nil
            outerUiTouchBlockerWindow = nil
            if Thread.isMainThread {
                MainActor.assumeIsolated {
                    (win ?? blocker.view)?.removeGestureRecognizer(blocker)
                }
            } else {
                DispatchQueue.main.async {
                    (win ?? blocker.view)?.removeGestureRecognizer(blocker)
                }
            }
        }
    }

    func isOuterUiTouchGuardActiveNow() -> Bool {
        renderer.blockUiTouchWhileDrawing && (
            activeStrokeTouch != nil
                || pendingDirectTouch != nil
                || activeToolTouch != nil
                || isPencilHoverActive
                || CACurrentMediaTime() < uiTouchGuardCooldownUntil
        )
    }

    /// While Apple Pencil is hovering (not actively mid-stroke), allow intentional fingertip taps
    /// on the top-left contextual touch action bar overlaid inside the canvas frame (e.g. eyedropper),
    /// while still blocking palm touches on side/bottom panels and during active drawing strokes.
    func shouldAllowCanvasOverlayTouchDuringHover(_ touch: UITouch) -> Bool {
        guard touch.type == .direct,
              activeStrokeTouch == nil,
              pendingDirectTouch == nil,
              activeToolTouch == nil
        else { return false }
        let loc = touch.location(in: self)
        let maxHudWidth = min(bounds.width, 520.0)
        guard loc.x >= 0.0 && loc.x <= maxHudWidth && loc.y >= 0.0 && loc.y <= 156.0 else {
            return false
        }
        return touch.majorRadius <= 38.0
    }

    private func attachOuterUiTouchBlocker(to targetWindow: UIWindow) {
        if let existing = outerUiTouchBlocker, outerUiTouchBlockerWindow === targetWindow {
            if existing.view !== targetWindow {
                targetWindow.addGestureRecognizer(existing)
            }
            return
        }
        detachOuterUiTouchBlocker()
        let blocker = CanvasOuterTouchBlockerGestureRecognizer(canvasView: self)
        targetWindow.addGestureRecognizer(blocker)
        outerUiTouchBlocker = blocker
        outerUiTouchBlockerWindow = targetWindow
    }

    private func detachOuterUiTouchBlocker() {
        if let blocker = outerUiTouchBlocker {
            (outerUiTouchBlockerWindow ?? blocker.view)?.removeGestureRecognizer(blocker)
        }
        outerUiTouchBlocker = nil
        outerUiTouchBlockerWindow = nil
    }

    private func attachLifecycleObservers() {
        detachLifecycleObservers()
        let center = NotificationCenter.default
        let pauseNames: [Notification.Name] = [
            UIApplication.willResignActiveNotification,
            UIApplication.didEnterBackgroundNotification,
        ]
        for name in pauseNames {
            lifecycleObservers.append(
                center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated {
                        guard let self else { return }
                        self.cancelPendingDirectTouch()
                        self.frameClockPaused = true
                        self.clearHoverState(
                            notifyCore: self.activeStrokeTouch == nil
                                && self.activeToolTouch == nil
                                && !self.toolPanning
                                && !self.toolRotating,
                            resumeClock: false
                        )
                        misarin_bridge_reset_frame_clock()
                    }
                }
            )
        }
        lifecycleObservers.append(
            center.addObserver(
                forName: UIApplication.didBecomeActiveNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.frameClockPaused = false
                    misarin_bridge_reset_frame_clock()
                }
            }
        )
    }

    private func detachLifecycleObservers() {
        for observer in lifecycleObservers {
            NotificationCenter.default.removeObserver(observer)
        }
        lifecycleObservers.removeAll()
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil || newWindow !== outerUiTouchBlockerWindow {
            detachOuterUiTouchBlocker()
        }
        if newWindow == nil {
            clearHoverState(notifyCore: true, resumeClock: false)
            uiTouchGuardCooldownUntil = 0.0
            cancelPendingDirectTouch()
            resetSingleFingerTapTracking(clearHistory: true)
            resetMultiTouchGestureState(clearTouchOrigins: true)
        }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if let currentWindow = window {
            attachOuterUiTouchBlocker(to: currentWindow)
            attachLifecycleObservers()
            startDisplayLink()
            _ = syncLayerFrames()
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        } else {
            detachOuterUiTouchBlocker()
            clearHoverState(notifyCore: true, resumeClock: false)
            uiTouchGuardCooldownUntil = 0.0
            cancelPendingDirectTouch()
            resetSingleFingerTapTracking(clearHistory: true)
            resetMultiTouchGestureState(clearTouchOrigins: true)
            detachLifecycleObservers()
            displayLink?.invalidate()
            displayLink = nil
            misarin_bridge_reset_frame_clock()
            stopCaretBlinkTimer()
        }
    }

    // MARK: UIKeyInput (Direct On-Canvas Text Input)

    override var canBecomeFirstResponder: Bool { true }

    var hasText: Bool {
        misarin_bridge_text_is_editing() != 0
    }

    func insertText(_ text: String) {
        guard isCanvasTextEditingActive() else { return }
        if text == "\n" || text == "\r" {
            _ = misarin_bridge_text_key_action(BridgeTextAction.newline, 0)
        } else {
            let normalized = text
                .replacingOccurrences(of: "\r\n", with: "\n")
                .replacingOccurrences(of: "\r", with: "\n")
            _ = bridgeTextInsert(normalized)
        }
        didMutateCanvasText()
    }

    func deleteBackward() {
        guard isCanvasTextEditingActive() else { return }
        _ = misarin_bridge_text_key_action(BridgeTextAction.backspace, 0)
        didMutateCanvasText()
    }

    private func isCanvasTextEditingActive() -> Bool {
        misarin_bridge_text_is_editing() != 0
    }

    private func redrawOverlayForCaretBlink() {
        if renderer.hasMetalBackend {
            if renderer.hasActiveVectorOverlay {
                if !overlayLayerHasContent {
                    CATransaction.begin()
                    CATransaction.setDisableActions(true)
                    overlayLayer?.isHidden = false
                    CATransaction.commit()
                    overlayLayerHasContent = true
                }
                overlayLayer?.setNeedsDisplay()
            }
        } else {
            setNeedsDisplay()
        }
    }

    private func startCaretBlinkTimer() {
        stopCaretBlinkTimer()
        guard window != nil, isCanvasTextEditingActive() else { return }
        let timer = Timer(timeInterval: 0.53, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                guard self.window != nil, self.isCanvasTextEditingActive() else {
                    self.stopCaretBlinkTimer()
                    if !self.renderer.caretVisible {
                        self.renderer.caretVisible = true
                        self.redrawOverlayForCaretBlink()
                    }
                    return
                }
                let tp = self.renderer.overlay?.text_preview
                let hasSel = tp?.has_selection ?? false
                let hasPreedit = tp?.has_preedit ?? false
                if hasSel && !hasPreedit {
                    if !self.renderer.caretVisible {
                        self.renderer.caretVisible = true
                        self.redrawOverlayForCaretBlink()
                    }
                    return
                }
                self.renderer.caretVisible.toggle()
                self.redrawOverlayForCaretBlink()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        caretBlinkTimer = timer
    }

    private func stopCaretBlinkTimer() {
        caretBlinkTimer?.invalidate()
        caretBlinkTimer = nil
    }

    private func resetCaretBlink() {
        let wasHidden = !renderer.caretVisible
        renderer.caretVisible = true
        if wasHidden {
            redrawOverlayForCaretBlink()
        }
        if isCanvasTextEditingActive() {
            let tp = renderer.overlay?.text_preview
            let hasSel = tp?.has_selection ?? false
            let hasPreedit = tp?.has_preedit ?? false
            if !hasSel || hasPreedit {
                startCaretBlinkTimer()
            } else {
                stopCaretBlinkTimer()
            }
        } else {
            stopCaretBlinkTimer()
        }
    }

    private func syncTextEditingStateFromOverlay() {
        let tp = renderer.overlay?.text_preview
        let active = (tp?.active == true) && isCanvasTextEditingActive()
        if active {
            let seq = tp?.session_seq ?? 0
            let rev = tp?.caret_rev ?? 0
            let newlyActivated = !lastTextSessionActive || (seq != 0 && seq != lastTextSessionSeq)
            if newlyActivated {
                if !isFirstResponder {
                    _ = becomeFirstResponder()
                }
                lastTextCaretRev = rev
                resetCaretBlink()
            } else if rev != lastTextCaretRev {
                lastTextCaretRev = rev
                resetCaretBlink()
            } else {
                let hasSel = tp?.has_selection ?? false
                let hasPreedit = tp?.has_preedit ?? false
                if hasSel && !hasPreedit {
                    stopCaretBlinkTimer()
                    if !renderer.caretVisible {
                        renderer.caretVisible = true
                        redrawOverlayForCaretBlink()
                    }
                } else if caretBlinkTimer == nil {
                    startCaretBlinkTimer()
                }
            }
            lastTextSessionActive = true
            lastTextSessionSeq = seq
        } else if lastTextSessionActive {
            lastTextSessionActive = false
            stopCaretBlinkTimer()
            renderer.caretVisible = true
            if isFirstResponder {
                _ = resignFirstResponder()
            }
        }
    }

    private func didMutateCanvasText() {
        let res = renderer.pollAndSyncDetailed(force: false)
        syncTextEditingStateFromOverlay()
        resetCaretBlink()
        pendingBridgeSync = true
        requestRedraw(
            metal: res.needsMetal,
            overlay: true,
            ruler: res.needsRulerCheck,
            cursor: false
        )
    }

    private func installInteractions() {
        let pencilInteraction = UIPencilInteraction()
        pencilInteraction.delegate = self
        addInteraction(pencilInteraction)

        let hover = UIHoverGestureRecognizer(target: self, action: #selector(handleHover(_:)))
        addGestureRecognizer(hover)
    }

    private func startDisplayLink() {
        displayLink?.invalidate()
        misarin_bridge_reset_frame_clock()
        frameClockPaused = false
        let link = CADisplayLink(target: self, selector: #selector(onDisplayLinkTick(_:)))
        let rawMax = window?.windowScene?.screen.maximumFramesPerSecond
            ?? UIScreen.main.maximumFramesPerSecond
        let maxFps = Float(max(60, rawMax))
        link.preferredFrameRateRange = CAFrameRateRange(
            minimum: min(60.0, maxFps),
            maximum: maxFps,
            preferred: maxFps
        )
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    func resumeDisplayLink() {
        if displayLink == nil && window != nil {
            startDisplayLink()
        }
    }

    @discardableResult
    private func commitBatchedTouchGestures() -> Bool {
        var committed = false
        if abs(pendingPanDx) > 1e-6
            || abs(pendingPanDy) > 1e-6
            || abs(pendingZoomFactor - 1.0) > 1e-6
            || abs(pendingRotateRad) > 1e-6
        {
            let dx = pendingPanDx
            let dy = pendingPanDy
            let scale = pendingZoomFactor
            let rot = pendingRotateRad
            let fdx = pendingFocalDx
            let fdy = pendingFocalDy
            pendingPanDx = 0.0
            pendingPanDy = 0.0
            pendingZoomFactor = 1.0
            pendingRotateRad = 0.0
            if misarin_bridge_gesture_at(
                BridgeGestureKind.pinchPanRotate,
                scale,
                rot,
                dx,
                dy,
                fdx,
                fdy
            ) != 0 {
                committed = true
            }
        }
        if pendingGestureEndFlush {
            pendingGestureEndFlush = false
            _ = misarin_bridge_gesture_at(BridgeGestureKind.pinchPanRotate, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        }
        return committed
    }

    @objc private func onDisplayLinkTick(_ link: CADisplayLink) {
        guard window != nil, bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        if frameClockPaused {
            return
        }
        misarin_bridge_frame_tick(link.timestamp * 1000.0)

        let hasGesture = hasPendingViewportGesture
        let isSpraying = (activeStrokeTouch != nil && (renderer.activeTool == "spray" || renderer.activeTool == "scatter")) || renderer.isSprayingFromBridge
        let hasMarchingAnts = renderer.hasMarchingAnts
        let needsAutoFit = !renderer.hasAutoFitted && bounds.width > 82.0 && bounds.height > 82.0
        let bridgeDirty = renderer.hasBridgeChanges()

        // Sample the display clock above, but skip all canvas work on clean frames.
        if !hasGesture
            && !isSpraying
            && !hasMarchingAnts
            && !needsAutoFit
            && !pendingBridgeSync
            && !metalNeedsRender
            && !rulerNeedsRender
            && !overlayNeedsRender
            && !cursorNeedsSync
            && !bridgeDirty
        {
            return
        }

        pendingBridgeSync = false

        let gestureCommitted = hasGesture ? commitBatchedTouchGestures() : false

        var sprayChanged = false
        if isSpraying {
            let nowMediaMs = CACurrentMediaTime() * 1000.0
            let sprayTsMs = lastDispatchTsMs + max(0.0, nowMediaMs - lastDispatchMediaMs)
            if misarin_bridge_spray_tick(sprayTsMs) != 0 {
                sprayChanged = true
            }
        }

        var fitted = needsAutoFit ? renderer.maybeAutoFitViewport(viewSize: bounds.size) : false
        let syncResult = renderer.pollAndSyncDetailed(force: false)
        if syncResult.overlayChanged || syncResult.viewportChanged || fitted {
            syncTextEditingStateFromOverlay()
            if !fitted {
                fitted = renderer.maybeAutoFitViewport(viewSize: bounds.size)
            }
        } else if lastTextSessionActive != isCanvasTextEditingActive() {
            syncTextEditingStateFromOverlay()
        }

        if fitted {
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        } else {
            let needMetal = syncResult.needsMetal || sprayChanged || gestureCommitted
            let needOverlay = syncResult.needsOverlay
            let needRuler = syncResult.needsRulerCheck
            let needCursor = syncResult.overlayChanged
                || syncResult.viewportChanged
                || syncResult.rulerPaletteChanged
                || gestureCommitted
            if needMetal || needOverlay || needRuler || needCursor {
                requestRedraw(
                    metal: needMetal,
                    overlay: needOverlay,
                    ruler: needRuler,
                    cursor: needCursor
                )
            }
        }
        flushFrameNow()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width >= 1.0, bounds.height >= 1.0 else { return }
        renderer.reportViewportSizeIfNeeded(viewSize: bounds.size)
        let layoutChanged = syncLayerFrames()
        guard layoutChanged || !hasRenderedOnce else { return }
        let fitted = renderer.maybeAutoFitViewport(viewSize: bounds.size)
        if !renderer.hasSurface || fitted {
            _ = renderer.pollAndSyncDetailed(force: !renderer.hasSurface)
        }
        requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        flushFrameNow()
    }

    override func draw(_ rect: CGRect) {
        if renderer.hasMetalBackend {
            guard !hasRenderedOnce else { return }
            _ = renderer.maybeAutoFitViewport(viewSize: bounds.size)
            _ = renderer.pollAndSyncDetailed(force: !renderer.hasSurface)
            requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
            flushFrameNow()
            return
        }
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        _ = renderer.maybeAutoFitViewport(viewSize: bounds.size)
        _ = renderer.pollAndSyncDetailed(force: false)
        renderer.draw(in: ctx, viewSize: bounds.size, scale: currentDisplayScale)
    }

    // MARK: UIPencilInteractionDelegate (Apple Pencil Double-Tap & Apple Pencil Pro Squeeze)

    private func mapPencilPreferredAction(_ action: UIPencilPreferredAction) -> UInt32 {
        switch action {
        case .switchEraser:
            return BridgePencilAction.switchEraser
        case .switchPrevious:
            return BridgePencilAction.switchPrevious
        case .showColorPalette, .showInkAttributes:
            return BridgePencilAction.toggleColorPanel
        case .ignore:
            return BridgePencilAction.ignore
        default:
            if #available(iOS 17.5, *) {
                if action == .showContextualPalette {
                    return BridgePencilAction.toggleColorPanel
                }
            }
            return BridgePencilAction.defaultAction
        }
    }

    @available(iOS 17.5, *)
    private func mapPencilPhase(_ phase: UIPencilInteraction.Phase) -> UInt32 {
        switch phase {
        case .began:
            return BridgePencilPhase.began
        case .changed:
            return BridgePencilPhase.changed
        case .ended:
            return BridgePencilPhase.ended
        case .cancelled:
            return BridgePencilPhase.cancelled
        @unknown default:
            return BridgePencilPhase.ended
        }
    }

    @available(iOS 17.5, *)
    private func extractHoverPose(_ pose: UIPencilHoverPose?) -> (
        hasPose: UInt32,
        x: Double,
        y: Double,
        hoverZ: Double,
        altitudeDeg: Double,
        azimuthDeg: Double,
        barrelRotationDeg: Double
    ) {
        guard let pose else {
            return (0, 0.0, 0.0, 0.0, 90.0, 0.0, 0.0)
        }
        let canvasPt = renderer.viewToCanvas(pose.location, viewSize: bounds.size)
        let rawZ = Double(pose.zOffset)
        let hoverZ = rawZ.isFinite ? min(max(rawZ, 0.0), 1.0) : 0.0
        let rawAlt = Double(pose.altitudeAngle) * 180.0 / .pi
        let altDeg = rawAlt.isFinite ? min(max(rawAlt, 0.0), 90.0) : 90.0
        let rawAz = Double(pose.azimuthAngle) * 180.0 / .pi
        let azDeg = rawAz.isFinite ? rawAz : 0.0
        let rawRoll = Double(pose.rollAngle) * 180.0 / .pi
        let rollDeg = rawRoll.isFinite ? rawRoll : 0.0
        return (1, Double(canvasPt.x), Double(canvasPt.y), hoverZ, altDeg, azDeg, rollDeg)
    }

    private func dispatchPencilInteraction(
        kind: UInt32,
        phase: UInt32,
        preferredAction: UInt32,
        hasHoverPose: UInt32,
        x: Double,
        y: Double,
        hoverZ: Double,
        altitudeDeg: Double,
        azimuthDeg: Double,
        barrelRotationDeg: Double
    ) {
        if misarin_bridge_pencil_interaction(
            kind,
            phase,
            preferredAction,
            hasHoverPose,
            x,
            y,
            hoverZ,
            altitudeDeg,
            azimuthDeg,
            barrelRotationDeg
        ) != 0 {
            let res = renderer.pollAndSyncDetailed(force: false)
            requestRedraw(
                metal: res.needsMetal,
                overlay: res.needsOverlay,
                ruler: res.needsRulerCheck,
                cursor: true
            )
        }
    }

    // Fallback for iOS 17.0–17.4 (iOS 17.5+ routes through `pencilInteraction(_:didReceiveTap:)`).
    func pencilInteractionDidTap(_ interaction: UIPencilInteraction) {
        let action = mapPencilPreferredAction(UIPencilInteraction.preferredTapAction)
        if action != BridgePencilAction.ignore {
            pencilTapFeedback.selectionChanged()
        }
        dispatchPencilInteraction(
            kind: BridgePencilInteraction.doubleTap,
            phase: BridgePencilPhase.ended,
            preferredAction: action,
            hasHoverPose: 0,
            x: 0.0,
            y: 0.0,
            hoverZ: 0.0,
            altitudeDeg: 90.0,
            azimuthDeg: 0.0,
            barrelRotationDeg: 0.0
        )
    }

    @available(iOS 17.5, *)
    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveTap tap: UIPencilInteraction.Tap) {
        let action = mapPencilPreferredAction(UIPencilInteraction.preferredTapAction)
        let pose = extractHoverPose(tap.hoverPose)
        if action != BridgePencilAction.ignore {
            pencilTapFeedback.selectionChanged()
        }
        dispatchPencilInteraction(
            kind: BridgePencilInteraction.doubleTap,
            phase: BridgePencilPhase.ended,
            preferredAction: action,
            hasHoverPose: pose.hasPose,
            x: pose.x,
            y: pose.y,
            hoverZ: pose.hoverZ,
            altitudeDeg: pose.altitudeDeg,
            azimuthDeg: pose.azimuthDeg,
            barrelRotationDeg: pose.barrelRotationDeg
        )
    }

    @available(iOS 17.5, *)
    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze) {
        let phase = mapPencilPhase(squeeze.phase)
        let action = mapPencilPreferredAction(UIPencilInteraction.preferredSqueezeAction)
        let pose = extractHoverPose(squeeze.hoverPose)
        if squeeze.phase == .began {
            pencilSqueezeFeedback.prepare()
        } else if squeeze.phase == .ended && action != BridgePencilAction.ignore {
            pencilSqueezeFeedback.impactOccurred(intensity: 0.7)
        }
        dispatchPencilInteraction(
            kind: BridgePencilInteraction.squeeze,
            phase: phase,
            preferredAction: action,
            hasHoverPose: pose.hasPose,
            x: pose.x,
            y: pose.y,
            hoverZ: pose.hoverZ,
            altitudeDeg: pose.altitudeDeg,
            azimuthDeg: pose.azimuthDeg,
            barrelRotationDeg: pose.barrelRotationDeg
        )
    }

    // MARK: Hover Cursor (Apple Pencil Hover / iPad Trackpad)

    private func hoverPoseMetrics(for recognizer: UIHoverGestureRecognizer) -> (
        tiltX: Double,
        tiltY: Double,
        barrelRotationDeg: Double,
        hoverZ: Double,
        altitudeDeg: Double,
        azimuthDeg: Double
    ) {
        var hoverZ = 0.0
        if #available(iOS 16.1, *) {
            let rawZ = Double(recognizer.zOffset)
            if rawZ.isFinite {
                hoverZ = min(max(rawZ, 0.0), 1.0)
            }
        }

        var tiltX = 0.0
        var tiltY = 0.0
        var altitudeDeg = 90.0
        var azimuthDeg = 0.0
        if #available(iOS 16.4, *) {
            let unit = recognizer.azimuthUnitVector(in: self)
            let altRad = Double(recognizer.altitudeAngle)
            let azRad = Double(recognizer.azimuthAngle(in: self))
            let hasPose = (abs(unit.dx) > 1e-4 || abs(unit.dy) > 1e-4 || altRad > 1e-4)
            if hasPose {
                if altRad.isFinite {
                    altitudeDeg = min(max(altRad * 180.0 / .pi, 0.0), 90.0)
                    let cosAlt = cos(altRad)
                    let tx = Double(unit.dx) * cosAlt
                    let ty = Double(unit.dy) * cosAlt
                    if tx.isFinite { tiltX = tx }
                    if ty.isFinite { tiltY = ty }
                }
                if azRad.isFinite {
                    azimuthDeg = azRad * 180.0 / .pi
                }
            }
        }

        var barrelRotationDeg = 0.0
        if #available(iOS 17.5, *) {
            let rollDeg = Double(recognizer.rollAngle) * 180.0 / .pi
            if rollDeg.isFinite {
                barrelRotationDeg = rollDeg
            }
        }

        return (tiltX, tiltY, barrelRotationDeg, hoverZ, altitudeDeg, azimuthDeg)
    }

    private func sendHoverCancelToCore(
        deviceType: UInt32 = BridgeDeviceType.stylus,
        timestampMs: Double = CACurrentMediaTime() * 1000.0
    ) {
        _ = misarin_bridge_pointer_event_pencil(
            BridgePointerKind.cancel,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            90.0,
            0.0,
            deviceType,
            0,
            timestampMs
        )
        pendingBridgeSync = true
    }

    private func clearHoverState(notifyCore: Bool, resumeClock: Bool = true) {
        isPencilHoverActive = false
        renderer.hoverViewPoint = nil
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        if notifyCore {
            sendHoverCancelToCore()
        }
        if !renderer.hasMetalBackend {
            if resumeClock {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        } else if notifyCore && resumeClock {
            resumeDisplayLink()
        }
    }

    @objc private func handleHover(_ recognizer: UIHoverGestureRecognizer) {
        switch recognizer.state {
        case .began, .changed:
            isPencilHoverActive = true
            let pt = recognizer.location(in: self)
            renderer.hoverViewPoint = (pt.x >= CanvasSurfaceRenderer.rulerThickness
                && pt.y >= CanvasSurfaceRenderer.rulerThickness) ? pt : nil
            let canvasPt = renderer.viewToCanvas(pt, viewSize: bounds.size)
            let pose = hoverPoseMetrics(for: recognizer)
            _ = misarin_bridge_pointer_event_pencil(
                BridgePointerKind.hover,
                Double(canvasPt.x),
                Double(canvasPt.y),
                0.0,
                pose.tiltX,
                pose.tiltY,
                pose.barrelRotationDeg,
                pose.hoverZ,
                pose.altitudeDeg,
                pose.azimuthDeg,
                BridgeDeviceType.stylus,
                0,
                CACurrentMediaTime() * 1000.0
            )
            let ov = renderer.refreshOverlayDetailed(force: false)
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            if ov.overlayChanged {
                requestRedraw(
                    metal: ov.viewportChanged,
                    overlay: true,
                    ruler: ov.viewportChanged,
                    cursor: true
                )
            } else if !renderer.hasMetalBackend {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        case .ended, .cancelled:
            uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
            clearHoverState(
                notifyCore: activeStrokeTouch == nil
                    && activeToolTouch == nil
                    && !toolPanning
                    && !toolRotating
            )
        default:
            break
        }
    }

    // MARK: UITouch + 240Hz Apple Pencil Coalesced Sampling + Multi-Touch Gestures

    private func normalizedPressure(for touch: UITouch) -> Double {
        if touch.type == .pencil && !renderer.stylusPressureEnabled {
            return 1.0
        }
        let maxForce = Double(touch.maximumPossibleForce)
        guard maxForce > 0.0001 else { return 1.0 }
        let force = Double(touch.force)
        if !force.isFinite || !maxForce.isFinite {
            return 1.0
        }
        return min(max(force / maxForce, 0.0), 1.0)
    }

    private func tiltComponents(for touch: UITouch) -> (Double, Double) {
        guard touch.type == .pencil else { return (0.0, 0.0) }
        let unit = touch.azimuthUnitVector(in: self)
        let cosAlt = cos(Double(touch.altitudeAngle))
        let tx = Double(unit.dx) * cosAlt
        let ty = Double(unit.dy) * cosAlt
        return (tx.isFinite ? tx : 0.0, ty.isFinite ? ty : 0.0)
    }

    private func altitudeDegrees(for touch: UITouch) -> Double {
        guard touch.type == .pencil else { return 90.0 }
        let deg = Double(touch.altitudeAngle) * 180.0 / .pi
        return deg.isFinite ? min(max(deg, 0.0), 90.0) : 90.0
    }

    private func azimuthDegrees(for touch: UITouch) -> Double {
        guard touch.type == .pencil else { return 0.0 }
        let deg = Double(touch.azimuthAngle(in: self)) * 180.0 / .pi
        return deg.isFinite ? deg : 0.0
    }

    private func barrelRotationDegrees(for touch: UITouch) -> Double {
        guard touch.type == .pencil else { return 0.0 }
        if #available(iOS 17.5, *) {
            let deg = Double(touch.rollAngle) * 180.0 / .pi
            return deg.isFinite ? deg : 0.0
        }
        return 0.0
    }

    private func captureTouchSample(_ touch: UITouch, event: UIEvent?) -> BufferedTouchSample {
        var modifiers: UInt32 = 0
        if let flags = event?.modifierFlags {
            if flags.contains(.command) { modifiers |= BridgeModifiers.meta }
            if flags.contains(.control) { modifiers |= BridgeModifiers.ctrl }
            if flags.contains(.alternate) { modifiers |= BridgeModifiers.alt }
            if flags.contains(.shift) { modifiers |= BridgeModifiers.shift }
        }
        if event?.buttonMask.contains(.secondary) == true { modifiers |= BridgeModifiers.secondary | BridgeModifiers.alt }
        let loc = touch.preciseLocation(in: self)
        let canvasPt = renderer.viewToCanvas(loc, viewSize: bounds.size)
        let dev: UInt32 = touch.type == .pencil ? BridgeDeviceType.stylus
            : (touch.type == .indirectPointer ? BridgeDeviceType.mouse : BridgeDeviceType.touch)
        let pressure = normalizedPressure(for: touch)
        let (tiltX, tiltY) = tiltComponents(for: touch)
        let barrelRotationDeg = barrelRotationDegrees(for: touch)
        let altitudeDeg = altitudeDegrees(for: touch)
        let azimuthDeg = azimuthDegrees(for: touch)
        let tsMs = touch.timestamp * 1000.0
        return BufferedTouchSample(
            viewLocation: loc,
            canvasPoint: canvasPt,
            pressure: pressure,
            tiltX: tiltX,
            tiltY: tiltY,
            barrelRotationDeg: barrelRotationDeg,
            altitudeDeg: altitudeDeg,
            azimuthDeg: azimuthDeg,
            deviceType: dev,
            modifiers: modifiers,
            timestampMs: tsMs
        )
    }

    private func dispatchBufferedSample(_ sample: BufferedTouchSample, kind: UInt32, touch: UITouch?) {
        let loc = sample.viewLocation
        renderer.hoverViewPoint = (kind == BridgePointerKind.up || kind == BridgePointerKind.cancel)
            ? nil
            : ((loc.x >= CanvasSurfaceRenderer.rulerThickness && loc.y >= CanvasSurfaceRenderer.rulerThickness) ? loc : nil)
        if kind == BridgePointerKind.down || kind == BridgePointerKind.move {
            lastStrokeCanvasPoint = sample.canvasPoint
            lastStrokeDeviceType = sample.deviceType
            lastStrokeEstimationUpdateIndex = (touch?.type == .pencil) ? touch?.estimationUpdateIndex : nil
            lastDispatchTsMs = sample.timestampMs
            lastDispatchMediaMs = CACurrentMediaTime() * 1000.0
        } else if kind == BridgePointerKind.up || kind == BridgePointerKind.cancel {
            lastStrokeCanvasPoint = nil
            lastStrokeEstimationUpdateIndex = nil
        }
        let prevLiveDiam = misarin_bridge_live_brush_cursor_diameter()
        _ = misarin_bridge_pointer_event_pencil(
            kind,
            Double(sample.canvasPoint.x),
            Double(sample.canvasPoint.y),
            sample.pressure,
            sample.tiltX,
            sample.tiltY,
            sample.barrelRotationDeg,
            0.0,
            sample.altitudeDeg,
            sample.azimuthDeg,
            sample.deviceType,
            sample.modifiers,
            sample.timestampMs
        )
        let nextLiveDiam = misarin_bridge_live_brush_cursor_diameter()
        if nextLiveDiam != prevLiveDiam {
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            } else {
                requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
            }
        }
    }

    private func dispatchTouchSample(_ touch: UITouch, kind: UInt32, event: UIEvent?) {
        let sample = captureTouchSample(touch, event: event)
        dispatchBufferedSample(sample, kind: kind, touch: touch)
    }

    private func cancelPendingDirectTouch() {
        pendingDirectTouchGeneration &+= 1
        pendingDirectTouchTimer?.invalidate()
        pendingDirectTouchTimer = nil
        pendingDirectTouch = nil
    }

    private func beginPendingDirectTouch(_ touch: UITouch, startLocation: CGPoint, event: UIEvent?) {
        cancelPendingDirectTouch()
        let downSample = captureTouchSample(touch, event: event)
        pendingDirectTouch = PendingDirectTouch(
            touch: touch,
            startLocation: startLocation,
            downMediaTime: CACurrentMediaTime(),
            tapCount: touch.tapCount,
            downSample: downSample,
            moveSamples: [],
            maxMoveDist: 0.0
        )
        let generation = pendingDirectTouchGeneration
        let timer = Timer(timeInterval: Self.directTouchBufferDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.flushPendingDirectTouchIfCurrent(generation: generation)
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        pendingDirectTouchTimer = timer
    }

    private func flushPendingDirectTouchIfCurrent(generation: UInt64) {
        guard generation == pendingDirectTouchGeneration,
              let pending = pendingDirectTouch
        else { return }
        guard window != nil,
              !isMultiTouchGestureActive,
              activeTouchOrder.count == 1,
              activeTouchOrder.first === pending.touch,
              activeStrokeTouch == nil,
              activeToolTouch == nil
        else {
            cancelPendingDirectTouch()
            return
        }
        flushPendingDirectTouch()
    }

    private func flushPendingDirectTouch() {
        guard let pending = pendingDirectTouch else { return }
        cancelPendingDirectTouch()
        if isCanvasTextEditingActive() && pending.tapCount >= 2 {
            if misarin_bridge_text_pointer_click(
                Double(pending.downSample.canvasPoint.x),
                Double(pending.downSample.canvasPoint.y),
                UInt32(pending.tapCount),
                0
            ) != 0 {
                didMutateCanvasText()
            }
            return
        }
        activeStrokeTouch = pending.touch
        dispatchBufferedSample(pending.downSample, kind: BridgePointerKind.down, touch: pending.touch)
        for sample in pending.moveSamples {
            dispatchBufferedSample(sample, kind: BridgePointerKind.move, touch: pending.touch)
        }
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        if renderer.activeTool == "text" || isCanvasTextEditingActive() {
            _ = renderer.refreshOverlayDetailed(force: false)
            syncTextEditingStateFromOverlay()
        }
        pendingBridgeSync = true
        requestRedraw(metal: true, overlay: false, ruler: false, cursor: false)
    }

    override func touchesEstimatedPropertiesUpdated(_ touches: Set<UITouch>) {
        super.touchesEstimatedPropertiesUpdated(touches)
        // UIKit reuses/mutates the active UITouch instance in-place to deliver delayed (25-50ms old)
        // estimated-property revisions for historical coalesced samples. Dispatching those historical
        // samples as `BridgePointerKind.move` causes the live stroke to jump backward and retrace old
        // segments every frame. Only forward an update when it matches the exact latest dispatched
        // sample at rest (same estimationUpdateIndex, same timestamp, same canvas position) so a
        // stationary tap can still receive its finalized pressure without ever moving backward.
        guard let stroke = activeStrokeTouch,
              stroke.type == .pencil,
              let latestEstIdx = lastStrokeEstimationUpdateIndex,
              let lastCanvasPt = lastStrokeCanvasPoint
        else { return }
        guard let sample = touches.first(where: { touch in
            touch.type == .pencil
                && touch.phase != .ended
                && touch.phase != .cancelled
                && touch.estimationUpdateIndex == latestEstIdx
        }) else { return }
        let tsMs = sample.timestamp * 1000.0
        guard abs(tsMs - lastDispatchTsMs) <= 0.5 else { return }
        let canvasPt = renderer.viewToCanvas(sample.preciseLocation(in: self), viewSize: bounds.size)
        guard hypot(canvasPt.x - lastCanvasPt.x, canvasPt.y - lastCanvasPt.y) <= 0.05 else { return }
        dispatchTouchSample(sample, kind: BridgePointerKind.move, event: nil)
        if renderer.hasMetalBackend {
            cursorController.sync(renderer: renderer, viewSize: bounds.size)
        }
        pendingBridgeSync = true
        requestRedraw(metal: true, overlay: false, ruler: false, cursor: false)
    }

    private func resetSingleFingerDoubleTapHistory() {
        hasLastSingleTap = false
        lastSingleTapUpTime = 0.0
        lastSingleTapDownLoc = .zero
        tap1CommittedUndo = false
    }

    private func resetSingleFingerTapTracking(clearHistory: Bool) {
        trackingSingleTapTouch = nil
        trackingSingleTapDownTime = 0.0
        trackingSingleTapDownLoc = .zero
        trackingSingleTapMaxDist = 0.0
        trackingSingleTapMaxTouchCount = 0
        trackingSingleTapStartPixelRev = 0
        trackingSingleTapStartOverlayRev = 0
        pendingSingleFingerDoubleTap = false
        tap2DownPixelRev = 0
        tap2DownOverlayRev = 0
        if clearHistory {
            resetSingleFingerDoubleTapHistory()
        }
    }

    private func isSingleFingerDoubleTapBlocked(activeTool: String, touchDrawingEnabled: Bool) -> Bool {
        if isCanvasTextEditingActive() {
            return true
        }
        if touchDrawingEnabled {
            switch activeTool {
            case "text", "curve_pen", "vector_pen", "perspective_pen", "selection":
                return true
            default:
                return false
            }
        }
        return false
    }

    private func didTapCommitUndo(
        tool: String,
        touchDrawingEnabled: Bool,
        startPixelRev: UInt64,
        startOverlayRev: UInt64,
        endPixelRev: UInt64,
        endOverlayRev: UInt64
    ) -> Bool {
        guard touchDrawingEnabled else { return false }
        switch tool {
        case "selection_pen", "magic_wand":
            return endOverlayRev != startOverlayRev
        case "pen", "eraser", "intersect_eraser", "spray", "scatter", "smudge", "grab", "liquify", "bucket", "enclose_fill", "shape", "layer_adjust":
            return endPixelRev != startPixelRev
        default:
            return false
        }
    }

    private func didInstantToolCommitOnDown(
        tool: String,
        touchDrawingEnabled: Bool,
        beforePixelRev: UInt64,
        beforeOverlayRev: UInt64,
        afterPixelRev: UInt64,
        afterOverlayRev: UInt64
    ) -> Bool {
        guard touchDrawingEnabled else { return false }
        switch tool {
        case "bucket":
            return afterPixelRev != beforePixelRev
        case "magic_wand":
            return afterOverlayRev != beforeOverlayRev
        default:
            return false
        }
    }

    private func resetMultiTouchGestureState(clearTouchOrigins: Bool) {
        isMultiTouchGestureActive = false
        multiTouchStartTime = 0
        multiTouchFirstDownTime = 0
        multiTouchMaxCount = 0
        multiTouchMaxFingerTravel = 0
        multiTouchTapEligible = false
        multiTouchTransformLocked = false
        multiTouchEverReleasedFinger = false
        multiTouchCanceled = false
        multiInitialCentroid = .zero
        multiInitialSpan = 0
        multiInitialAngle = 0
        prevMultiCentroid = .zero
        prevMultiSpan = 0
        prevMultiAngle = 0
        if clearTouchOrigins {
            activeTouchStartLocations.removeAll()
            activeTouchDownTimes.removeAll()
        }
    }

    private func wrapAngleRad(_ angle: CGFloat) -> CGFloat {
        var wrapped = angle
        while wrapped > .pi { wrapped -= 2 * .pi }
        while wrapped < -.pi { wrapped += 2 * .pi }
        return wrapped
    }

    private func recordMultiTouchFingerTravel(for touches: [UITouch]) {
        for t in touches {
            let key = ObjectIdentifier(t)
            guard let startLoc = activeTouchStartLocations[key] else { continue }
            let curLoc = t.location(in: self)
            let travel = hypot(curLoc.x - startLoc.x, curLoc.y - startLoc.y)
            if travel > multiTouchMaxFingerTravel {
                multiTouchMaxFingerTravel = travel
            }
        }
        if multiTouchMaxFingerTravel > Self.multiTapMaxFingerTravelPt {
            multiTouchTapEligible = false
        }
    }

    private func multiTouchMetrics() -> (centroid: CGPoint, span: CGFloat, angle: CGFloat)? {
        guard activeTouchOrder.count >= 2 else { return nil }
        let p0 = activeTouchOrder[0].location(in: self)
        let p1 = activeTouchOrder[1].location(in: self)
        let centroid = CGPoint(x: (p0.x + p1.x) * 0.5, y: (p0.y + p1.y) * 0.5)
        let dx = p1.x - p0.x
        let dy = p1.y - p0.y
        let span = max(1.0, hypot(dx, dy))
        let angle = atan2(dy, dx)
        return (centroid, span, angle)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        let hasActivePencil = (activeStrokeTouch?.type == .pencil)
            || (activeToolTouch?.type == .pencil)
            || activeTouchOrder.contains(where: { $0.type == .pencil })
        let incomingPencil = touches.first(where: { $0.type == .pencil })

        // 1) Palm rejection while Apple Pencil is active: ignore any incoming non-Pencil touches
        //    so a resting palm/finger can never cancel the Pencil stroke or enter multi-touch gestures.
        if hasActivePencil && incomingPencil == nil {
            return
        }

        // 2) Apple Pencil (240Hz coalesced, or screen-space Hand/Rotate when active tool is hand/rotate).
        //    If an accidental finger/palm stroke or gesture was already active, cancel it cleanly first.
        if let pencil = incomingPencil {
            cancelPendingDirectTouch()
            resetSingleFingerTapTracking(clearHistory: true)
            if let prevStroke = activeStrokeTouch, prevStroke.type != .pencil {
                dispatchTouchSample(prevStroke, kind: BridgePointerKind.cancel, event: event)
                activeStrokeTouch = nil
            }
            if let prevTool = activeToolTouch, prevTool.type != .pencil {
                activeToolTouch = nil
                toolPanning = false
                toolRotating = false
                renderer.suppressCursorOverlay = false
            }
            resetMultiTouchGestureState(clearTouchOrigins: true)
            activeTouchOrder.removeAll { $0.type != .pencil }
            if !activeTouchOrder.contains(pencil) {
                activeTouchOrder.append(pencil)
            }

            _ = renderer.refreshOverlayDetailed(force: false)
            let isScreenHand = (renderer.activeTool == "hand")
            let isScreenRotate = (renderer.activeTool == "rotate")

            let pLoc = pencil.preciseLocation(in: self)
            if pLoc.x < CanvasSurfaceRenderer.rulerThickness || pLoc.y < CanvasSurfaceRenderer.rulerThickness {
                return
            }
            if isScreenHand || isScreenRotate {
                activeToolTouch = pencil
                toolPanning = isScreenHand
                toolRotating = isScreenRotate
                lastToolTouchPoint = pLoc
                renderer.suppressCursorOverlay = true
                if renderer.hasMetalBackend {
                    cursorController.sync(renderer: renderer, viewSize: bounds.size)
                }
                return
            }
            activeStrokeTouch = pencil
            let samples = event?.coalescedTouches(for: pencil) ?? [pencil]
            for (idx, sample) in samples.enumerated() {
                dispatchTouchSample(sample, kind: idx == 0 ? BridgePointerKind.down : BridgePointerKind.move, event: event)
            }
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: false, ruler: false, cursor: false)
            return
        }

        // 3) Hover palm rejection on canvas: while Apple Pencil is hovering above the canvas
        //    and outer-UI touch guard is enabled, ignore direct finger/palm touches landing on
        //    the canvas unless a multi-touch gesture is already active (do not block indirectPointer).
        let incomingTouches: Set<UITouch>
        if renderer.blockUiTouchWhileDrawing && isPencilHoverActive && !isMultiTouchGestureActive {
            incomingTouches = touches.filter { $0.type != .direct }
            if incomingTouches.isEmpty {
                cancelPendingDirectTouch()
                resetSingleFingerTapTracking(clearHistory: true)
                return
            }
        } else {
            incomingTouches = touches
        }

        let touchBeganNow = CACurrentMediaTime()
        for t in incomingTouches where !activeTouchOrder.contains(t) {
            activeTouchOrder.append(t)
            let key = ObjectIdentifier(t)
            activeTouchStartLocations[key] = t.location(in: self)
            activeTouchDownTimes[key] = touchBeganNow
        }
        _ = renderer.refreshOverlayDetailed(force: false)

        let isScreenHand = (renderer.activeTool == "hand")
        let isScreenRotate = (renderer.activeTool == "rotate")

        // Two or more finger touches -> cancel any accidental finger stroke / tool nav and begin multi-touch gesture.
        if activeTouchOrder.count >= 2 || isMultiTouchGestureActive {
            cancelPendingDirectTouch()
            resetSingleFingerTapTracking(clearHistory: true)
            if let stroke = activeStrokeTouch, stroke.type != .pencil {
                dispatchTouchSample(stroke, kind: BridgePointerKind.cancel, event: event)
                activeStrokeTouch = nil
            }
            if activeToolTouch != nil {
                activeToolTouch = nil
                toolPanning = false
                toolRotating = false
                renderer.suppressCursorOverlay = false
            }
            if renderer.hoverViewPoint != nil {
                renderer.hoverViewPoint = nil
                if renderer.hasMetalBackend {
                    cursorController.sync(renderer: renderer, viewSize: bounds.size)
                } else {
                    requestRedraw(metal: false, overlay: false, ruler: false, cursor: true)
                }
            }
            if !isMultiTouchGestureActive {
                isMultiTouchGestureActive = true
                multiTouchStartTime = touchBeganNow
                let earliestDown = activeTouchOrder.compactMap { activeTouchDownTimes[ObjectIdentifier($0)] }.min()
                    ?? touchBeganNow
                multiTouchFirstDownTime = earliestDown
                multiTouchMaxCount = activeTouchOrder.count
                multiTouchMaxFingerTravel = 0
                multiTouchEverReleasedFinger = false
                multiTouchCanceled = false
                recordMultiTouchFingerTravel(for: activeTouchOrder)
                let stagger = touchBeganNow - earliestDown
                multiTouchTapEligible = stagger >= 0.0
                    && stagger <= Self.multiTapMaxStagger
                    && multiTouchMaxFingerTravel <= Self.multiTapMaxFingerTravelPt
                multiTouchTransformLocked = !multiTouchTapEligible
                if let m = multiTouchMetrics() {
                    multiInitialCentroid = m.centroid
                    multiInitialSpan = m.span
                    multiInitialAngle = m.angle
                    prevMultiCentroid = m.centroid
                    prevMultiSpan = m.span
                    prevMultiAngle = m.angle
                }
            } else {
                // Re-placing a finger after lifting one (e.g. 2 -> 1 -> 2) is never a tap.
                if multiTouchEverReleasedFinger {
                    multiTouchTapEligible = false
                    multiTouchTransformLocked = true
                } else if (touchBeganNow - multiTouchFirstDownTime) > Self.multiTapMaxStagger {
                    multiTouchTapEligible = false
                }
                multiTouchMaxCount = max(multiTouchMaxCount, activeTouchOrder.count)
                recordMultiTouchFingerTravel(for: activeTouchOrder)
                if let m = multiTouchMetrics() {
                    prevMultiCentroid = m.centroid
                    prevMultiSpan = m.span
                    prevMultiAngle = m.angle
                    if !multiTouchTransformLocked && multiInitialSpan <= 0 {
                        multiInitialCentroid = m.centroid
                        multiInitialSpan = m.span
                        multiInitialAngle = m.angle
                    }
                }
            }
            return
        }

        // Single finger touch: screen-space Hand/Rotate always works (navigation, not drawing);
        // otherwise obey MisaRin2's explicit `touchDrawingEnabled` preference (which defaults to true
        // so direct touch and iOS Simulator mouse drags work immediately, while still rejecting
        // palms/fingers whenever an Apple Pencil stroke is active above or when touch drawing is turned off).
        if let finger = activeTouchOrder.first {
            let fLoc = finger.preciseLocation(in: self)
            if fLoc.x < CanvasSurfaceRenderer.rulerThickness || fLoc.y < CanvasSurfaceRenderer.rulerThickness {
                cancelPendingDirectTouch()
                resetSingleFingerTapTracking(clearHistory: true)
                return
            }

            let activeTool = renderer.activeTool
            let canDirectTouchDraw = renderer.touchDrawingEnabled
            if finger.type == .direct {
                let now = CACurrentMediaTime()
                let inPostTransformCooldown =
                    (now - lastMultiTouchTransformEndTime) < Self.postMultiTouchTransformCooldown
                if inPostTransformCooldown || isSingleFingerDoubleTapBlocked(
                    activeTool: activeTool,
                    touchDrawingEnabled: canDirectTouchDraw
                ) {
                    resetSingleFingerTapTracking(clearHistory: true)
                } else {
                    let pixelRevBefore = misarin_bridge_pixel_revision()
                    let overlayRevBefore = misarin_bridge_overlay_revision()
                    let dt = now - lastSingleTapUpTime
                    let dist = hypot(fLoc.x - lastSingleTapDownLoc.x, fLoc.y - lastSingleTapDownLoc.y)
                    let matchesTap1 = hasLastSingleTap
                        && dt >= 0.0
                        && dt <= Self.doubleTapMaxGap
                        && dist <= Self.doubleTapMaxDistPt
                    if !matchesTap1 {
                        resetSingleFingerDoubleTapHistory()
                    }
                    trackingSingleTapTouch = finger
                    trackingSingleTapDownTime = now
                    trackingSingleTapDownLoc = fLoc
                    trackingSingleTapMaxDist = 0.0
                    trackingSingleTapMaxTouchCount = 1
                    trackingSingleTapStartPixelRev = pixelRevBefore
                    trackingSingleTapStartOverlayRev = overlayRevBefore
                    trackingSingleTapTool = activeTool
                    trackingSingleTapTouchDrawing = canDirectTouchDraw
                    pendingSingleFingerDoubleTap = matchesTap1
                    tap2DownPixelRev = matchesTap1 ? pixelRevBefore : 0
                    tap2DownOverlayRev = matchesTap1 ? overlayRevBefore : 0
                }
            } else {
                // Non-direct touch (indirectPointer / mouse): never intercept for single-finger double-tap.
                resetSingleFingerTapTracking(clearHistory: true)
            }

            if isScreenHand || isScreenRotate {
                activeToolTouch = finger
                toolPanning = isScreenHand
                toolRotating = isScreenRotate
                lastToolTouchPoint = fLoc
                renderer.suppressCursorOverlay = true
                if renderer.hasMetalBackend {
                    cursorController.sync(renderer: renderer, viewSize: bounds.size)
                }
                return
            }

            if finger.type == .indirectPointer || canDirectTouchDraw {
                if finger.type == .direct {
                    beginPendingDirectTouch(finger, startLocation: fLoc, event: event)
                } else {
                    if isCanvasTextEditingActive() && finger.tapCount >= 2 {
                        let canvasPt = renderer.viewToCanvas(fLoc, viewSize: bounds.size)
                        if misarin_bridge_text_pointer_click(
                            Double(canvasPt.x),
                            Double(canvasPt.y),
                            UInt32(finger.tapCount),
                            0
                        ) != 0 {
                            didMutateCanvasText()
                        }
                        return
                    }
                    activeStrokeTouch = finger
                    dispatchTouchSample(finger, kind: BridgePointerKind.down, event: event)
                    if renderer.hasMetalBackend {
                        cursorController.sync(renderer: renderer, viewSize: bounds.size)
                    }
                    if renderer.activeTool == "text" || isCanvasTextEditingActive() {
                        _ = renderer.refreshOverlayDetailed(force: false)
                        syncTextEditingStateFromOverlay()
                    }
                    pendingBridgeSync = true
                    requestRedraw(metal: true, overlay: false, ruler: false, cursor: false)
                }
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let tracked = trackingSingleTapTouch, touches.contains(tracked) {
            let samples = event?.coalescedTouches(for: tracked) ?? [tracked]
            for sample in samples {
                let pt = sample.preciseLocation(in: self)
                let dist = hypot(pt.x - trackingSingleTapDownLoc.x, pt.y - trackingSingleTapDownLoc.y)
                if dist > trackingSingleTapMaxDist {
                    trackingSingleTapMaxDist = dist
                }
            }
            if trackingSingleTapMaxDist > Self.singleTapMaxMovePt
                || (CACurrentMediaTime() - trackingSingleTapDownTime) > Self.singleTapMaxDuration
            {
                resetSingleFingerTapTracking(clearHistory: true)
            }
        }

        if let toolTouch = activeToolTouch, touches.contains(toolTouch) {
            let cur = toolTouch.preciseLocation(in: self)
            let dx = Double(cur.x - lastToolTouchPoint.x)
            let dy = Double(cur.y - lastToolTouchPoint.y)
            lastToolTouchPoint = cur
            if toolPanning {
                pendingPanDx += dx
                pendingPanDy += dy
                pendingFocalDx = 0.0
                pendingFocalDy = 0.0
                resumeDisplayLink()
            } else if toolRotating {
                let dRad = dx * 0.005
                if abs(dRad) > 1e-6 {
                    pendingRotateRad += dRad
                    pendingFocalDx = 0.0
                    pendingFocalDy = 0.0
                    resumeDisplayLink()
                }
            }
            return
        }

        if var pending = pendingDirectTouch, touches.contains(pending.touch) {
            let samples = event?.coalescedTouches(for: pending.touch) ?? [pending.touch]
            var maxDist = pending.maxMoveDist
            for sample in samples {
                let buffered = captureTouchSample(sample, event: event)
                let dist = hypot(
                    buffered.viewLocation.x - pending.startLocation.x,
                    buffered.viewLocation.y - pending.startLocation.y
                )
                if dist > maxDist {
                    maxDist = dist
                }
                pending.moveSamples.append(buffered)
            }
            pending.maxMoveDist = maxDist
            pendingDirectTouch = pending
            if maxDist >= Self.directTouchBufferMoveThresholdPt {
                flushPendingDirectTouch()
            }
            return
        }

        if let stroke = activeStrokeTouch, touches.contains(stroke) {
            if misarin_bridge_is_scene3d_camera_dragging() != 0 {
                dispatchTouchSample(stroke, kind: BridgePointerKind.move, event: event)
            } else {
                let samples = event?.coalescedTouches(for: stroke) ?? [stroke]
                for sample in samples {
                    dispatchTouchSample(sample, kind: BridgePointerKind.move, event: event)
                }
            }
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: false, ruler: false, cursor: false)
            return
        }

        if isMultiTouchGestureActive {
            recordMultiTouchFingerTravel(for: activeTouchOrder)
            if let m = multiTouchMetrics() {
                if !multiTouchTransformLocked {
                    let centroidDist = hypot(
                        m.centroid.x - multiInitialCentroid.x,
                        m.centroid.y - multiInitialCentroid.y
                    )
                    let spanDelta = abs(m.span - multiInitialSpan)
                    let scaleRatio: CGFloat = multiInitialSpan >= Self.multiTapMinScaleSpanPt
                        ? max(m.span / multiInitialSpan, multiInitialSpan / max(1.0, m.span))
                        : 1.0
                    let rotDelta = abs(wrapAngleRad(m.angle - multiInitialAngle))
                    let elapsed = CACurrentMediaTime() - multiTouchFirstDownTime
                    let exceededDeadzone = !multiTouchTapEligible
                        || multiTouchMaxFingerTravel > Self.multiTapMaxFingerTravelPt
                        || centroidDist > Self.multiTapMaxCentroidTravelPt
                        || spanDelta > Self.multiTapMaxSpanDeltaPt
                        || scaleRatio > (1.0 + Self.multiTapMaxScaleDelta)
                        || rotDelta > Self.multiTapMaxRotationRad
                        || elapsed > Self.multiTapMaxDuration
                    if exceededDeadzone {
                        multiTouchTransformLocked = true
                        multiTouchTapEligible = false
                    }
                }
                if multiTouchTransformLocked {
                    let dx = m.centroid.x - prevMultiCentroid.x
                    let dy = m.centroid.y - prevMultiCentroid.y
                    let scale = prevMultiSpan > 1.0 ? Double(m.span / prevMultiSpan) : 1.0
                    let dAngle = wrapAngleRad(m.angle - prevMultiAngle)
                    let (focalDx, focalDy) = renderer.focalOffset(for: m.centroid, viewSize: bounds.size)
                    prevMultiCentroid = m.centroid
                    prevMultiSpan = m.span
                    prevMultiAngle = m.angle

                    pendingPanDx += Double(dx)
                    pendingPanDy += Double(dy)
                    pendingZoomFactor = max(0.1, min(10.0, pendingZoomFactor * scale))
                    pendingRotateRad += Double(dAngle)
                    pendingFocalDx = focalDx
                    pendingFocalDy = focalDy
                    resumeDisplayLink()
                }
            }
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        var shouldTriggerSingleFingerDoubleTapUndo = false
        var doubleTapTool = "pen"
        var doubleTapTouchDrawing = false
        var doubleTapTap1CommittedUndo = false
        var doubleTap2BeforePixelRev: UInt64 = 0
        var doubleTap2BeforeOverlayRev: UInt64 = 0

        var recordAsTap1Candidate = false
        var tap1DownLoc: CGPoint = .zero
        var tap1UpTime: TimeInterval = 0.0
        var tap1Tool = "pen"
        var tap1TouchDrawing = false
        var tap1StartPixelRev: UInt64 = 0
        var tap1StartOverlayRev: UInt64 = 0

        if let tracked = trackingSingleTapTouch, touches.contains(tracked) {
            let endTime = CACurrentMediaTime()
            let endLoc = tracked.preciseLocation(in: self)
            let endDist = hypot(endLoc.x - trackingSingleTapDownLoc.x, endLoc.y - trackingSingleTapDownLoc.y)
            let maxDist = max(trackingSingleTapMaxDist, endDist)
            let duration = endTime - trackingSingleTapDownTime
            let isValidSingleTap = !isMultiTouchGestureActive
                && trackingSingleTapMaxTouchCount == 1
                && duration >= 0.0
                && duration <= Self.singleTapMaxDuration
                && maxDist <= Self.singleTapMaxMovePt
                && !isSingleFingerDoubleTapBlocked(
                    activeTool: trackingSingleTapTool,
                    touchDrawingEnabled: trackingSingleTapTouchDrawing
                )

            if isValidSingleTap && pendingSingleFingerDoubleTap {
                shouldTriggerSingleFingerDoubleTapUndo = true
                doubleTapTool = trackingSingleTapTool
                doubleTapTouchDrawing = trackingSingleTapTouchDrawing
                doubleTapTap1CommittedUndo = tap1CommittedUndo
                doubleTap2BeforePixelRev = tap2DownPixelRev
                doubleTap2BeforeOverlayRev = tap2DownOverlayRev
                resetSingleFingerTapTracking(clearHistory: true)
            } else if isValidSingleTap {
                recordAsTap1Candidate = true
                tap1DownLoc = trackingSingleTapDownLoc
                tap1UpTime = endTime
                tap1Tool = trackingSingleTapTool
                tap1TouchDrawing = trackingSingleTapTouchDrawing
                tap1StartPixelRev = trackingSingleTapStartPixelRev
                tap1StartOverlayRev = trackingSingleTapStartOverlayRev
                resetSingleFingerTapTracking(clearHistory: false)
            } else {
                resetSingleFingerTapTracking(clearHistory: true)
            }
        }

        if let toolTouch = activeToolTouch, touches.contains(toolTouch) {
            let endedToolType = toolTouch.type
            activeToolTouch = nil
            uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
            toolPanning = false
            toolRotating = false
            renderer.suppressCursorOverlay = false
            if endedToolType == .pencil && !isPencilHoverActive {
                sendHoverCancelToCore(deviceType: BridgeDeviceType.stylus, timestampMs: toolTouch.timestamp * 1000.0)
            }
            pendingGestureEndFlush = true
            cursorNeedsSync = true
            resumeDisplayLink()
        }

        if let pending = pendingDirectTouch, touches.contains(pending.touch) {
            cancelPendingDirectTouch()
            if !shouldTriggerSingleFingerDoubleTapUndo {
                if isCanvasTextEditingActive() && pending.tapCount >= 2 {
                    if misarin_bridge_text_pointer_click(
                        Double(pending.downSample.canvasPoint.x),
                        Double(pending.downSample.canvasPoint.y),
                        UInt32(pending.tapCount),
                        0
                    ) != 0 {
                        didMutateCanvasText()
                    }
                } else {
                    dispatchBufferedSample(pending.downSample, kind: BridgePointerKind.down, touch: pending.touch)
                    for sample in pending.moveSamples {
                        dispatchBufferedSample(sample, kind: BridgePointerKind.move, touch: pending.touch)
                    }
                    if misarin_bridge_is_scene3d_camera_dragging() != 0 {
                        dispatchTouchSample(pending.touch, kind: BridgePointerKind.up, event: event)
                    } else {
                        let samples = event?.coalescedTouches(for: pending.touch) ?? [pending.touch]
                        for sample in samples.dropLast() {
                            dispatchTouchSample(sample, kind: BridgePointerKind.move, event: event)
                        }
                        dispatchTouchSample(samples.last ?? pending.touch, kind: BridgePointerKind.up, event: event)
                    }
                    uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
                    if renderer.hasMetalBackend {
                        cursorController.sync(renderer: renderer, viewSize: bounds.size)
                    }
                    if renderer.activeTool == "text" || isCanvasTextEditingActive() {
                        _ = renderer.refreshOverlayDetailed(force: false)
                        syncTextEditingStateFromOverlay()
                    }
                    pendingBridgeSync = true
                    requestRedraw(metal: true, overlay: false, ruler: false, cursor: !renderer.hasMetalBackend)
                }
            }
        }

        if let stroke = activeStrokeTouch, touches.contains(stroke) {
            let endedTouchType = stroke.type
            if shouldTriggerSingleFingerDoubleTapUndo {
                // Cancel Tap 2's in-progress stroke in-place so the core rolls back pixels without pushing undo.
                dispatchTouchSample(stroke, kind: BridgePointerKind.cancel, event: event)
            } else if misarin_bridge_is_scene3d_camera_dragging() != 0 {
                dispatchTouchSample(stroke, kind: BridgePointerKind.up, event: event)
            } else {
                let samples = event?.coalescedTouches(for: stroke) ?? [stroke]
                for sample in samples.dropLast() {
                    dispatchTouchSample(sample, kind: BridgePointerKind.move, event: event)
                }
                dispatchTouchSample(samples.last ?? stroke, kind: BridgePointerKind.up, event: event)
            }
            if !shouldTriggerSingleFingerDoubleTapUndo
                && endedTouchType == .pencil
                && !isPencilHoverActive
            {
                sendHoverCancelToCore(deviceType: BridgeDeviceType.stylus, timestampMs: stroke.timestamp * 1000.0)
            }
            activeStrokeTouch = nil
            uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            if !shouldTriggerSingleFingerDoubleTapUndo
                && (renderer.activeTool == "text" || isCanvasTextEditingActive())
            {
                _ = renderer.refreshOverlayDetailed(force: false)
                syncTextEditingStateFromOverlay()
            }
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: false, ruler: false, cursor: !renderer.hasMetalBackend)
        }

        if recordAsTap1Candidate {
            if isCanvasTextEditingActive() {
                resetSingleFingerDoubleTapHistory()
            } else {
                let endPixelRev = misarin_bridge_pixel_revision()
                let endOverlayRev = misarin_bridge_overlay_revision()
                hasLastSingleTap = true
                lastSingleTapUpTime = tap1UpTime
                lastSingleTapDownLoc = tap1DownLoc
                tap1CommittedUndo = didTapCommitUndo(
                    tool: tap1Tool,
                    touchDrawingEnabled: tap1TouchDrawing,
                    startPixelRev: tap1StartPixelRev,
                    startOverlayRev: tap1StartOverlayRev,
                    endPixelRev: endPixelRev,
                    endOverlayRev: endOverlayRev
                )
            }
        } else if shouldTriggerSingleFingerDoubleTapUndo {
            let afterTap2PixelRev = misarin_bridge_pixel_revision()
            let afterTap2OverlayRev = misarin_bridge_overlay_revision()
            if didInstantToolCommitOnDown(
                tool: doubleTapTool,
                touchDrawingEnabled: doubleTapTouchDrawing,
                beforePixelRev: doubleTap2BeforePixelRev,
                beforeOverlayRev: doubleTap2BeforeOverlayRev,
                afterPixelRev: afterTap2PixelRev,
                afterOverlayRev: afterTap2OverlayRev
            ) {
                _ = misarin_bridge_gesture(BridgeGestureKind.twoFingerTapUndo, 1.0, 0.0, 0.0, 0.0)
            }
            if doubleTapTap1CommittedUndo {
                _ = misarin_bridge_gesture(BridgeGestureKind.twoFingerTapUndo, 1.0, 0.0, 0.0, 0.0)
            }
            if let onUndo {
                onUndo()
            } else {
                _ = misarin_bridge_gesture(BridgeGestureKind.twoFingerTapUndo, 1.0, 0.0, 0.0, 0.0)
            }
            resetSingleFingerTapTracking(clearHistory: true)
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: true, ruler: false, cursor: true)
        }

        if isMultiTouchGestureActive {
            recordMultiTouchFingerTravel(for: Array(touches))
        }
        for t in touches {
            let key = ObjectIdentifier(t)
            activeTouchStartLocations.removeValue(forKey: key)
            activeTouchDownTimes.removeValue(forKey: key)
        }
        activeTouchOrder.removeAll { touches.contains($0) }

        if isMultiTouchGestureActive {
            if activeTouchOrder.isEmpty {
                let now = CACurrentMediaTime()
                let duration = now - multiTouchFirstDownTime
                let count = multiTouchMaxCount
                let maxFingerTravel = multiTouchMaxFingerTravel
                let canTriggerTap = !multiTouchCanceled
                    && !multiTouchTransformLocked
                    && multiTouchTapEligible
                    && duration >= 0.0
                    && duration <= Self.multiTapMaxDuration
                    && maxFingerTravel <= Self.multiTapMaxFingerTravelPt
                let wasTransformed = multiTouchTransformLocked
                resetMultiTouchGestureState(clearTouchOrigins: true)

                if canTriggerTap {
                    pendingPanDx = 0.0
                    pendingPanDy = 0.0
                    pendingZoomFactor = 1.0
                    pendingRotateRad = 0.0
                    if count == 2 {
                        if let onUndo {
                            onUndo()
                        } else {
                            _ = misarin_bridge_gesture(BridgeGestureKind.twoFingerTapUndo, 1.0, 0.0, 0.0, 0.0)
                        }
                        pendingBridgeSync = true
                        requestRedraw(metal: true, overlay: true, ruler: false, cursor: true)
                    } else if count >= 3 {
                        if let onRedo {
                            onRedo()
                        } else {
                            _ = misarin_bridge_gesture(BridgeGestureKind.threeFingerTapRedo, 1.0, 0.0, 0.0, 0.0)
                        }
                        pendingBridgeSync = true
                        requestRedraw(metal: true, overlay: true, ruler: false, cursor: true)
                    }
                } else {
                    if wasTransformed {
                        lastMultiTouchTransformEndTime = now
                    }
                    pendingGestureEndFlush = true
                    cursorNeedsSync = true
                    resumeDisplayLink()
                }
            } else {
                multiTouchEverReleasedFinger = true
                if let m = multiTouchMetrics() {
                    prevMultiCentroid = m.centroid
                    prevMultiSpan = m.span
                    prevMultiAngle = m.angle
                }
            }
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let pending = pendingDirectTouch, touches.contains(pending.touch) {
            cancelPendingDirectTouch()
        }
        resetSingleFingerTapTracking(clearHistory: true)
        if let toolTouch = activeToolTouch, touches.contains(toolTouch) {
            let cancelledToolType = toolTouch.type
            activeToolTouch = nil
            uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
            toolPanning = false
            toolRotating = false
            renderer.suppressCursorOverlay = false
            if cancelledToolType == .pencil && !isPencilHoverActive {
                sendHoverCancelToCore(deviceType: BridgeDeviceType.stylus, timestampMs: toolTouch.timestamp * 1000.0)
            }
            pendingGestureEndFlush = true
            cursorNeedsSync = true
            resumeDisplayLink()
        }
        if let stroke = activeStrokeTouch, touches.contains(stroke) {
            if stroke.type == .pencil,
               misarin_bridge_is_freehand_stroke_active() != 0,
               let lastPt = lastStrokeCanvasPoint {
                renderer.hoverViewPoint = nil
                let deviceType = lastStrokeDeviceType
                _ = misarin_bridge_pointer_event_pencil(
                    BridgePointerKind.up,
                    Double(lastPt.x),
                    Double(lastPt.y),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    90.0,
                    0.0,
                    deviceType,
                    0,
                    stroke.timestamp * 1000.0
                )
                if !isPencilHoverActive {
                    sendHoverCancelToCore(deviceType: deviceType, timestampMs: stroke.timestamp * 1000.0)
                }
                lastStrokeCanvasPoint = nil
                lastStrokeEstimationUpdateIndex = nil
            } else {
                dispatchTouchSample(stroke, kind: BridgePointerKind.cancel, event: event)
            }
            activeStrokeTouch = nil
            uiTouchGuardCooldownUntil = CACurrentMediaTime() + Self.uiTouchGuardCooldownDuration
            if renderer.hasMetalBackend {
                cursorController.sync(renderer: renderer, viewSize: bounds.size)
            }
            pendingBridgeSync = true
            requestRedraw(metal: true, overlay: false, ruler: false, cursor: true)
        }
        if isMultiTouchGestureActive {
            multiTouchCanceled = true
            multiTouchTapEligible = false
        }
        for t in touches {
            let key = ObjectIdentifier(t)
            activeTouchStartLocations.removeValue(forKey: key)
            activeTouchDownTimes.removeValue(forKey: key)
        }
        activeTouchOrder.removeAll { touches.contains($0) }
        if activeTouchOrder.isEmpty {
            let wasTransformed = multiTouchTransformLocked
            resetMultiTouchGestureState(clearTouchOrigins: true)
            if wasTransformed {
                lastMultiTouchTransformEndTime = CACurrentMediaTime()
            }
        } else if isMultiTouchGestureActive, let m = multiTouchMetrics() {
            prevMultiCentroid = m.centroid
            prevMultiSpan = m.span
            prevMultiAngle = m.angle
        }
    }
}

private struct IOSCanvasSurfaceRepresentable: UIViewRepresentable {
    let props: CanvasSurfaceNativeProps
    let actions: CanvasSurfaceNativeActions
    let dark: Bool
    let chrome: CanvasChrome

    func makeUIView(context: Context) -> IOSCanvasSurfaceView {
        let view = IOSCanvasSurfaceView(frame: .zero)
        let enabled = props.showTooltips
        if BernTooltipSettings.shared.enabled != enabled {
            DispatchQueue.main.async {
                BernTooltipSettings.shared.setEnabled(enabled)
            }
        }
        view.onUndo = actions.undo
        view.onRedo = actions.redo
        view.onResetView = actions.resetView
        _ = view.renderer.applyProps(props, dark: dark, chrome: chrome)
        _ = view.renderer.pollAndSyncDetailed(force: true)
        view.requestRedraw(metal: true, overlay: true, ruler: true, cursor: true)
        return view
    }

    func updateUIView(_ view: IOSCanvasSurfaceView, context: Context) {
        let enabled = props.showTooltips
        if BernTooltipSettings.shared.enabled != enabled {
            DispatchQueue.main.async {
                BernTooltipSettings.shared.setEnabled(enabled)
            }
        }
        view.onUndo = actions.undo
        view.onRedo = actions.redo
        view.onResetView = actions.resetView
        let change = view.renderer.applyProps(props, dark: dark, chrome: chrome)
        // NEVER perform synchronous pixel pulls or Metal/CG rendering inside SwiftUI's updateUIView
        // transaction — coalesce onto the next CADisplayLink frame.
        if change.viewportOrAppearanceChanged {
            view.markPropsAppearanceDirty()
        } else if change.revisionChanged || view.renderer.hasBridgeChanges() {
            view.markPendingSync()
        }
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: canvas_surface`)

struct CanvasSurfaceNativeView: View {
    let props: CanvasSurfaceNativeProps
    let actions: CanvasSurfaceNativeActions
    let theme: BernNativeTheme

    var body: some View {
        let chrome = props.systemDynamicColor
            ? CanvasChrome.fromTheme(theme, dark: theme.dark)
            : CanvasChrome.neutral(dark: theme.dark)
        #if os(macOS)
        MacCanvasSurfaceRepresentable(props: props, actions: actions, dark: theme.dark, chrome: chrome)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #elseif os(iOS)
        IOSCanvasSurfaceRepresentable(props: props, actions: actions, dark: theme.dark, chrome: chrome)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #else
        Color.clear
        #endif
    }
}
