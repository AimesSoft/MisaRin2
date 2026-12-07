import SwiftUI
import CoreGraphics
import Foundation
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

// MARK: - In-process Rust C ABI Bridge (`misa-rin-core/src/native_bridge.rs`)

@_silgen_name("misarin_bridge_card_focus")
private func misarin_bridge_card_focus(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int
) -> Int32

@_silgen_name("misarin_bridge_card_drag")
private func misarin_bridge_card_drag(
    _ idPtr: UnsafePointer<UInt8>?,
    _ idLen: Int,
    _ dx: Double,
    _ dy: Double
) -> Int32

// MARK: - Shared Bridge & Grip Drawing Helpers

@MainActor
private enum FloatingDragBarBridge {
    static func focus(cardId: String) {
        guard !cardId.isEmpty else { return }
        let bytes = Array(cardId.utf8)
        bytes.withUnsafeBufferPointer { buf in
            _ = misarin_bridge_card_focus(buf.baseAddress, buf.count)
        }
    }

    static func drag(cardId: String, dx: Double, dy: Double) {
        guard !cardId.isEmpty, dx.isFinite, dy.isFinite else { return }
        guard abs(dx) > 1e-6 || abs(dy) > 1e-6 else { return }
        let bytes = Array(cardId.utf8)
        bytes.withUnsafeBufferPointer { buf in
            _ = misarin_bridge_card_drag(buf.baseAddress, buf.count, dx, dy)
        }
    }

    /// Draws a subtle 2x3 micro-dot drag grip on the leading edge and returns the X origin for the title.
    static func drawGrip(in ctx: CGContext, viewSize: CGSize, isDark: Bool) -> CGFloat {
        let dotSize: CGFloat = 2.0
        let colStep: CGFloat = 3.5
        let rowStep: CGFloat = 3.5
        let cols = 3
        let rows = 2
        let gripW = CGFloat(cols - 1) * colStep + dotSize
        let gripH = CGFloat(rows - 1) * rowStep + dotSize
        let startX: CGFloat = 6.0
        let startY = (viewSize.height - gripH) * 0.5

        ctx.saveGState()
        if isDark {
            ctx.setFillColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.30)
        } else {
            ctx.setFillColor(red: 0.0, green: 0.0, blue: 0.0, alpha: 0.28)
        }
        for r in 0..<rows {
            for c in 0..<cols {
                let rect = CGRect(
                    x: startX + CGFloat(c) * colStep,
                    y: startY + CGFloat(r) * rowStep,
                    width: dotSize,
                    height: dotSize
                )
                ctx.fillEllipse(in: rect)
            }
        }
        ctx.restoreGState()
        return startX + gripW + 6.0
    }
}

// MARK: - macOS AppKit Drag Bar

#if os(macOS)
@MainActor
private final class MacFloatingDragBarNSView: NSView {
    var cardId: String = ""
    var titleText: String = ""
    var isDark: Bool = true
    var onFocusCard: (@MainActor () -> Void)?

    private var isDragging: Bool = false
    private var lastScreenPoint: CGPoint = .zero

    override var isFlipped: Bool { true }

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

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        true
    }

    override func resetCursorRects() {
        super.resetCursorRects()
        addCursorRect(bounds, cursor: isDragging ? .closedHand : .openHand)
    }

    func applyProps(_ props: FloatingDragBarNativeProps, actions: FloatingDragBarNativeActions, dark: Bool) {
        onFocusCard = actions.focusCard
        var needsRedraw = false
        if props.cardId != cardId {
            cardId = props.cardId
        }
        if props.title != titleText {
            titleText = props.title
            needsRedraw = true
        }
        if dark != isDark {
            isDark = dark
            needsRedraw = true
        }
        if needsRedraw {
            needsDisplay = true
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        guard bounds.width > 1.0, bounds.height > 1.0 else { return }

        let titleX = FloatingDragBarBridge.drawGrip(in: ctx, viewSize: bounds.size, isDark: isDark)
        guard !titleText.isEmpty else { return }

        let rightPad: CGFloat = 6.0
        let availW = max(0.0, bounds.width - titleX - rightPad)
        guard availW > 4.0 else { return }

        let paragraph = NSMutableParagraphStyle()
        paragraph.lineBreakMode = .byTruncatingTail
        paragraph.alignment = .left

        let font = NSFont.systemFont(ofSize: 11.5, weight: .semibold)
        let color: NSColor = isDark
            ? NSColor(white: 0.92, alpha: 0.94)
            : NSColor(white: 0.12, alpha: 0.92)
        let attrs: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: color,
            .paragraphStyle: paragraph,
        ]
        let attrStr = NSAttributedString(string: titleText, attributes: attrs)
        let textH = ceil(font.ascender - font.descender + font.leading)
        let textRect = CGRect(
            x: titleX,
            y: floor((bounds.height - textH) * 0.5),
            width: availW,
            height: textH
        )
        attrStr.draw(with: textRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
    }

    override func mouseDown(with event: NSEvent) {
        // Bring card to front immediately before tracking drag.
        FloatingDragBarBridge.focus(cardId: cardId)
        onFocusCard?()

        // Use global screen coordinates so card movement never introduces local-coord jitter.
        lastScreenPoint = NSEvent.mouseLocation
        isDragging = true
        window?.invalidateCursorRects(for: self)
    }

    override func mouseDragged(with event: NSEvent) {
        guard isDragging else { return }
        let cur = NSEvent.mouseLocation
        let dx = Double(cur.x - lastScreenPoint.x)
        // macOS screen coordinates have Y pointing upward; negate to match top-down UI layout.
        let dy = Double(-(cur.y - lastScreenPoint.y))
        lastScreenPoint = cur
        FloatingDragBarBridge.drag(cardId: cardId, dx: dx, dy: dy)
    }

    override func mouseUp(with event: NSEvent) {
        isDragging = false
        window?.invalidateCursorRects(for: self)
    }
}

private struct MacFloatingDragBarRepresentable: NSViewRepresentable {
    let props: FloatingDragBarNativeProps
    let actions: FloatingDragBarNativeActions
    let dark: Bool

    func makeNSView(context: Context) -> MacFloatingDragBarNSView {
        let view = MacFloatingDragBarNSView(frame: .zero)
        view.applyProps(props, actions: actions, dark: dark)
        return view
    }

    func updateNSView(_ view: MacFloatingDragBarNSView, context: Context) {
        view.applyProps(props, actions: actions, dark: dark)
    }
}
#endif

// MARK: - iOS / iPadOS UIKit Drag Bar

#if os(iOS)
@MainActor
private final class IOSFloatingDragBarUIView: UIView {
    var cardId: String = ""
    var titleText: String = ""
    var isDark: Bool = true
    var onFocusCard: (@MainActor () -> Void)?

    private var isDragging: Bool = false
    private var lastWindowPoint: CGPoint = .zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .redraw
        backgroundColor = .clear
        clipsToBounds = true
        layer.masksToBounds = true
        isMultipleTouchEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func applyProps(_ props: FloatingDragBarNativeProps, actions: FloatingDragBarNativeActions, dark: Bool) {
        onFocusCard = actions.focusCard
        var needsRedraw = false
        if props.cardId != cardId {
            cardId = props.cardId
        }
        if props.title != titleText {
            titleText = props.title
            needsRedraw = true
        }
        if dark != isDark {
            isDark = dark
            needsRedraw = true
        }
        if needsRedraw {
            setNeedsDisplay()
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        guard bounds.width > 1.0, bounds.height > 1.0 else { return }

        let titleX = FloatingDragBarBridge.drawGrip(in: ctx, viewSize: bounds.size, isDark: isDark)
        guard !titleText.isEmpty else { return }

        let rightPad: CGFloat = 6.0
        let availW = max(0.0, bounds.width - titleX - rightPad)
        guard availW > 4.0 else { return }

        let paragraph = NSMutableParagraphStyle()
        paragraph.lineBreakMode = .byTruncatingTail
        paragraph.alignment = .left

        let font = UIFont.systemFont(ofSize: 12.0, weight: .semibold)
        let color: UIColor = isDark
            ? UIColor(white: 0.92, alpha: 0.94)
            : UIColor(white: 0.12, alpha: 0.92)
        let attrs: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: color,
            .paragraphStyle: paragraph,
        ]
        let attrStr = NSAttributedString(string: titleText, attributes: attrs)
        let textH = ceil(font.lineHeight)
        let textRect = CGRect(
            x: titleX,
            y: floor((bounds.height - textH) * 0.5),
            width: availW,
            height: textH
        )
        attrStr.draw(with: textRect, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], context: nil)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = touches.first else { return }
        FloatingDragBarBridge.focus(cardId: cardId)
        onFocusCard?()
        // Use window-space coordinates so moving the card does not shift our reference frame.
        lastWindowPoint = touch.location(in: window)
        isDragging = true
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard isDragging, let touch = touches.first else { return }
        let cur = touch.location(in: window)
        let dx = Double(cur.x - lastWindowPoint.x)
        let dy = Double(cur.y - lastWindowPoint.y)
        lastWindowPoint = cur
        FloatingDragBarBridge.drag(cardId: cardId, dx: dx, dy: dy)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        isDragging = false
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        isDragging = false
    }
}

private struct IOSFloatingDragBarRepresentable: UIViewRepresentable {
    let props: FloatingDragBarNativeProps
    let actions: FloatingDragBarNativeActions
    let dark: Bool

    func makeUIView(context: Context) -> IOSFloatingDragBarUIView {
        let view = IOSFloatingDragBarUIView(frame: .zero)
        view.applyProps(props, actions: actions, dark: dark)
        return view
    }

    func updateUIView(_ view: IOSFloatingDragBarUIView, context: Context) {
        view.applyProps(props, actions: actions, dark: dark)
    }
}
#endif

// MARK: - Bern NativeView Entry Point (`id: floating_drag_bar`)

struct FloatingDragBarNativeView: View {
    let props: FloatingDragBarNativeProps
    let actions: FloatingDragBarNativeActions
    let theme: BernNativeTheme

    var body: some View {
        #if os(macOS)
        MacFloatingDragBarRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #elseif os(iOS)
        IOSFloatingDragBarRepresentable(props: props, actions: actions, dark: theme.dark)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #else
        Color.clear
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
        #endif
    }
}
