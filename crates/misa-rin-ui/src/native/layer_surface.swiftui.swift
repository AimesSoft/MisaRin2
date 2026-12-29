import SwiftUI
#if os(macOS)
import AppKit

// AppKit supplies the user's double-click timing without deferring single clicks.
// Measure from the row itself so a scroll during a drag still lands under the pointer.
private final class LayerPointerView: NSView {
    var isSelected: () -> Bool = { false }
    var isMultiSelected: () -> Bool = { false }
    var selectRow: () -> Void = {}
    var toggleSelectRow: () -> Void = {}
    var rangeSelectRow: () -> Void = {}
    var contextSelectRow: () -> Void = {}
    var rename: () -> Void = {}
    var move: (Double?, Bool) -> Void = { _, _ in }
    private var start: NSPoint?
    private var grabY: CGFloat = 0
    private var dragging = false
    private var doubleClick = false
    private var pendingCollapse = false

    override var isFlipped: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let isShift = flags.contains(.shift)
        let isCommand = flags.contains(.command)
        dragging = false
        doubleClick = false
        pendingCollapse = false
        if isShift {
            start = nil
            rangeSelectRow()
            return
        }
        if isCommand {
            start = nil
            toggleSelectRow()
            return
        }
        start = event.locationInWindow
        grabY = convert(event.locationInWindow, from: nil).y
        doubleClick = event.clickCount == 2
        if !isSelected() {
            selectRow()
        } else if isMultiSelected() && !doubleClick {
            pendingCollapse = true
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        // Do not collapse multi-selection on right-click; row context menu acts on
        // the clicked row or existing multi-selection without wiping selection/anchor.
        super.rightMouseDown(with: event)
    }

    private func offset(_ event: NSEvent) -> Double {
        (convert(event.locationInWindow, from: nil).y - grabY) / max(1, bounds.height)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let start else { return }
        if !dragging {
            guard abs(event.locationInWindow.y - start.y) >= 4 else { return }
            dragging = true
            pendingCollapse = false
        }
        autoscroll(with: event)
        move(offset(event), false)
    }

    override func mouseUp(with event: NSEvent) {
        guard start != nil else { return }
        start = nil
        let shouldCollapse = pendingCollapse
        pendingCollapse = false
        if dragging {
            dragging = false
            move(offset(event), true)
        } else if doubleClick && bounds.contains(convert(event.locationInWindow, from: nil)) {
            rename()
        } else if shouldCollapse {
            selectRow()
        }
    }

    override func cancelOperation(_ sender: Any?) {
        start = nil
        pendingCollapse = false
        doubleClick = false
        if dragging { move(nil, true) }
        dragging = false
    }
}

private struct LayerPointer: NSViewRepresentable {
    var isSelected: () -> Bool
    var isMultiSelected: () -> Bool
    var selectRow: () -> Void
    var toggleSelectRow: () -> Void
    var rangeSelectRow: () -> Void
    var contextSelectRow: () -> Void
    var rename: () -> Void
    var move: (Double?, Bool) -> Void

    func makeNSView(context: Context) -> LayerPointerView { LayerPointerView() }
    func updateNSView(_ view: LayerPointerView, context: Context) {
        view.isSelected = isSelected
        view.isMultiSelected = isMultiSelected
        view.selectRow = selectRow
        view.toggleSelectRow = toggleSelectRow
        view.rangeSelectRow = rangeSelectRow
        view.contextSelectRow = contextSelectRow
        view.rename = rename
        view.move = move
    }
}
#elseif os(iOS)
import UIKit
import UIKit.UIGestureRecognizerSubclass

@MainActor
private final class ModifierTapGestureRecognizer: UITapGestureRecognizer {
    private(set) var lastModifierFlags: UIKeyModifierFlags = []

    override func reset() {
        super.reset()
        lastModifierFlags = []
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        lastModifierFlags = event.modifierFlags
        super.touchesBegan(touches, with: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        if !event.modifierFlags.isEmpty {
            lastModifierFlags = event.modifierFlags
        }
        super.touchesEnded(touches, with: event)
    }
}

@MainActor
private final class LayerDirectDragGestureRecognizer: UIPanGestureRecognizer {
    var shouldAcceptTouchAt: ((CGPoint) -> Bool)?
    private(set) var startLocationInView: CGPoint = .zero
    private var startLocationInWindow: CGPoint = .zero
    private weak var trackedTouch: UITouch?

    override func reset() {
        super.reset()
        trackedTouch = nil
        startLocationInView = .zero
        startLocationInWindow = .zero
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesBegan(touches, with: event)
        guard touches.count == 1, let touch = touches.first, let host = view else {
            state = .failed
            return
        }
        guard touch.type == .direct || touch.type == .pencil else {
            state = .failed
            return
        }
        // Modifier-held taps (Shift / Cmd / Ctrl on hardware keyboard) are for multi-selection, not drag.
        let mods = event.modifierFlags
        if mods.contains(.shift) || mods.contains(.command) || mods.contains(.control) {
            state = .failed
            return
        }
        let localPoint = touch.location(in: host)
        guard shouldAcceptTouchAt?(localPoint) == true else {
            // Fail immediately in touchesBegan so UIScrollView.panGestureRecognizer
            // experiences zero delay when scrolling from the layer body.
            state = .failed
            return
        }
        trackedTouch = touch
        startLocationInView = localPoint
        startLocationInWindow = touch.location(in: nil)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        if state == .possible, let touch = trackedTouch, touches.contains(touch) {
            let current = touch.location(in: nil)
            let dy = abs(current.y - startLocationInWindow.y)
            let dx = abs(current.x - startLocationInWindow.x)
            if dx > 20.0 && dy < 4.0 {
                state = .failed
                return
            }
            if dy >= 5.0 {
                super.touchesMoved(touches, with: event)
                if state == .possible {
                    state = .began
                }
                return
            }
        }
        super.touchesMoved(touches, with: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesEnded(touches, with: event)
        if state == .possible {
            state = .failed
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        super.touchesCancelled(touches, with: event)
        if state == .possible {
            state = .failed
        }
    }

    override func canPrevent(_ preventedGestureRecognizer: UIGestureRecognizer) -> Bool {
        // Only prevent other recognizers (such as UIContextMenuInteraction / UIScrollView pan)
        // once a vertical drag has actually begun; stationary long-presses stay free for ContextMenu.
        state == .began || state == .changed
    }

    override func canBePrevented(by preventingGestureRecognizer: UIGestureRecognizer) -> Bool {
        false
    }
}

@MainActor
private final class IOSLayerDragAnimator {
    private struct RowBucket {
        var views: [(view: UIView, originalAlpha: CGFloat)] = []
        var layers: [(layer: CALayer, originalOpacity: Float)] = []
    }

    private(set) var isActive: Bool = false
    private(set) var isSettling: Bool = false
    private(set) var isAwaitingCommitSync: Bool = false
    private(set) var sourceIndex: Int = 0
    private(set) var currentDest: Int = 0

    private var rowCount: Int = 0
    private var rowHeight: CGFloat = 44.0
    private var listOriginY: CGFloat = 0.0
    private var touchOffsetFromCardCenterY: CGFloat = 0.0
    private var lastPointerInOverlayY: CGFloat = 0.0
    private var appliedOffsets: [Int: CGFloat] = [:]
    private var buckets: [Int: RowBucket] = [:]

    private weak var scrollView: UIScrollView?
    private weak var overlayContainer: UIView?
    private weak var floatingCard: UIView?
    private weak var insertionIndicator: UIView?
    private var restoreScrollOnTeardown: Bool = false

    private var autoScrollTimer: Timer?
    private var commitSyncTimer: Timer?
    private var impactGenerator = UIImpactFeedbackGenerator(style: .medium)
    private var selectionGenerator = UISelectionFeedbackGenerator()
    private var sessionToken: UInt64 = 0

    func beginDrag(
        pointerView: IOSLayerPointerView,
        scrollView: UIScrollView?,
        recognizer: UIGestureRecognizer,
        sourceIndex: Int,
        rowCount: Int,
        layerName: String,
        dark: Bool,
        accentColor: UIColor,
        surfaceColor: UIColor,
        textColor: UIColor,
        borderColor: UIColor
    ) {
        teardownImmediately()

        guard rowCount > 1 else { return }
        sessionToken &+= 1
        isActive = true
        isSettling = false
        isAwaitingCommitSync = false
        self.sourceIndex = min(max(0, sourceIndex), rowCount - 1)
        self.currentDest = self.sourceIndex
        self.rowCount = rowCount
        self.scrollView = scrollView

        impactGenerator.prepare()
        selectionGenerator.prepare()
        impactGenerator.impactOccurred()

        guard let sv = scrollView else {
            return
        }

        let pointerRectInScroll = pointerView.convert(pointerView.bounds, to: sv)
        self.rowHeight = max(36.0, pointerRectInScroll.height)
        self.listOriginY = pointerRectInScroll.minY - CGFloat(self.sourceIndex) * self.rowHeight

        // Lock scroll view while dragging and cancel any active scroll pan.
        if sv.isScrollEnabled {
            restoreScrollOnTeardown = true
            sv.isScrollEnabled = false
        } else {
            restoreScrollOnTeardown = false
        }
        if sv.panGestureRecognizer.state == .began || sv.panGestureRecognizer.state == .changed {
            sv.panGestureRecognizer.isEnabled = false
            sv.panGestureRecognizer.isEnabled = true
        }

        let hostView = sv.superview ?? sv
        let overlay = UIView(frame: hostView === sv ? sv.bounds : sv.frame)
        overlay.backgroundColor = .clear
        overlay.isUserInteractionEnabled = false
        overlay.clipsToBounds = true
        if hostView === sv {
            sv.addSubview(overlay)
        } else {
            hostView.insertSubview(overlay, aboveSubview: sv)
        }
        self.overlayContainer = overlay

        // Compute full-width row rect in scrollView and capture snapshot BEFORE dimming source row.
        let sourceRowRectInScroll = CGRect(
            x: sv.bounds.minX,
            y: listOriginY + CGFloat(self.sourceIndex) * rowHeight,
            width: max(sv.bounds.width, pointerRectInScroll.width),
            height: rowHeight
        )
        let sourceRectInHost = sv.convert(sourceRowRectInScroll, to: hostView)
        let sourceRectInOverlay = sv.convert(sourceRowRectInScroll, to: overlay)

        // Discover row views/layers in the scroll view for live spring displacement.
        self.buckets = collectRowBuckets(
            in: sv,
            pointerView: pointerView,
            overlay: overlay,
            rowCount: rowCount,
            rowHeight: rowHeight,
            listOriginY: listOriginY
        )

        // Build insertion indicator (below floating card).
        let indicator = buildInsertionIndicator(width: overlay.bounds.width, accentColor: accentColor)
        indicator.alpha = 0.0
        indicator.center = CGPoint(x: overlay.bounds.midX, y: sourceRectInOverlay.midY)
        overlay.addSubview(indicator)
        self.insertionIndicator = indicator

        // Build floating card snapshot (above insertion indicator).
        let cardFrame = sourceRectInOverlay.insetBy(dx: 2.0, dy: 0.0)
        let card = buildFloatingCard(
            frame: cardFrame,
            sourceRectInHost: sourceRectInHost,
            hostView: hostView,
            layerName: layerName,
            dark: dark,
            accentColor: accentColor,
            surfaceColor: surfaceColor,
            textColor: textColor,
            borderColor: borderColor
        )
        overlay.addSubview(card)
        self.floatingCard = card

        let pointerInOverlay = recognizer.location(in: overlay)
        self.lastPointerInOverlayY = pointerInOverlay.y
        self.touchOffsetFromCardCenterY = card.center.y - pointerInOverlay.y

        // Lift floating card smoothly with spring physics and dim source slot.
        UIView.animate(
            withDuration: 0.16,
            delay: 0,
            usingSpringWithDamping: 0.78,
            initialSpringVelocity: 0.5,
            options: [.beginFromCurrentState, .allowUserInteraction]
        ) {
            card.transform = CGAffineTransform(scaleX: 1.03, y: 1.03)
            card.alpha = 0.96
        }

        applySourceSlotDimming(dimmed: true, animated: true)
        startAutoScrollTimer(in: sv)
    }

    func updateDrag(recognizer: UIGestureRecognizer) {
        guard isActive, !isSettling else { return }
        guard let overlay = overlayContainer else { return }
        let pointerInOverlay = recognizer.location(in: overlay)
        lastPointerInOverlayY = pointerInOverlay.y
        updateCardAndTarget(pointerInOverlayY: pointerInOverlay.y, fromAutoScroll: false)
    }

    func endDrag(commit: @escaping @MainActor (Int64) -> Void) {
        guard isActive, !isSettling else { return }
        stopAutoScrollTimer()
        isSettling = true

        let finalDest = currentDest
        let finalOffset = Int64(finalDest - sourceIndex)
        let token = sessionToken

        guard let sv = scrollView, overlayContainer != nil, let card = floatingCard else {
            teardownImmediately()
            if finalOffset != 0 {
                commit(finalOffset)
            }
            return
        }

        let targetCenterYInScroll = listOriginY + (CGFloat(finalDest) + 0.5) * rowHeight
        let targetCenterYInOverlay = targetCenterYInScroll - sv.contentOffset.y

        if let indicator = insertionIndicator {
            UIView.animate(withDuration: 0.10, delay: 0, options: [.beginFromCurrentState, .curveEaseOut]) {
                indicator.alpha = 0.0
            }
        }

        UIView.animate(
            withDuration: 0.14,
            delay: 0,
            usingSpringWithDamping: 0.88,
            initialSpringVelocity: 0.4,
            options: [.beginFromCurrentState, .allowUserInteraction]
        ) {
            card.center = CGPoint(x: card.center.x, y: targetCenterYInOverlay)
            card.transform = .identity
            card.alpha = 1.0
        } completion: { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.sessionToken == token else { return }
                if finalOffset != 0 {
                    // Keep the settled card and neighbor transforms in place until SwiftUI
                    // applies the reordered layer list (zero-flicker handoff), with a short
                    // safety timeout in case the reorder is rejected or unchanged.
                    self.isAwaitingCommitSync = true
                    self.unlockScrollViewIfNeeded()
                    commit(finalOffset)
                    self.scheduleCommitSyncFallback(token: token)
                } else {
                    self.teardownImmediately()
                }
            }
        }
    }

    func notifyModelUpdated(newRowIndex: Int) {
        guard isAwaitingCommitSync else { return }
        if newRowIndex != sourceIndex {
            teardownImmediately()
        }
    }

    func cancelDrag() {
        teardownImmediately()
    }

    func teardownImmediately() {
        sessionToken &+= 1
        stopAutoScrollTimer()
        commitSyncTimer?.invalidate()
        commitSyncTimer = nil

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for (_, bucket) in buckets {
            for item in bucket.views {
                item.view.layer.removeAllAnimations()
                item.view.transform = .identity
                item.view.alpha = item.originalAlpha
            }
            for item in bucket.layers {
                item.layer.removeAnimation(forKey: "iosLayerDragShift")
                item.layer.setAffineTransform(.identity)
                item.layer.opacity = item.originalOpacity
            }
        }
        overlayContainer?.removeFromSuperview()
        CATransaction.commit()

        buckets.removeAll()
        appliedOffsets.removeAll()
        overlayContainer = nil
        floatingCard = nil
        insertionIndicator = nil
        unlockScrollViewIfNeeded()
        scrollView = nil
        isActive = false
        isSettling = false
        isAwaitingCommitSync = false
    }

    private func unlockScrollViewIfNeeded() {
        if restoreScrollOnTeardown, let sv = scrollView {
            sv.isScrollEnabled = true
        }
        restoreScrollOnTeardown = false
    }

    private func scheduleCommitSyncFallback(token: UInt64) {
        commitSyncTimer?.invalidate()
        commitSyncTimer = Timer.scheduledTimer(withTimeInterval: 0.12, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.sessionToken == token else { return }
                self.teardownImmediately()
            }
        }
    }

    private func stopAutoScrollTimer() {
        autoScrollTimer?.invalidate()
        autoScrollTimer = nil
    }

    private func startAutoScrollTimer(in scrollView: UIScrollView) {
        stopAutoScrollTimer()
        let token = sessionToken
        autoScrollTimer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self, weak scrollView] _ in
            MainActor.assumeIsolated {
                guard let self, self.sessionToken == token, self.isActive, !self.isSettling, let sv = scrollView else {
                    return
                }
                let visibleH = sv.bounds.height
                guard visibleH > 88.0 else { return }
                let y = self.lastPointerInOverlayY
                let edgeZone: CGFloat = 42.0
                var delta: CGFloat = 0.0
                if y < edgeZone {
                    let ratio = max(0.0, min(1.0, (edgeZone - y) / edgeZone))
                    delta = -(1.8 + 7.2 * ratio * ratio)
                } else if y > visibleH - edgeZone {
                    let ratio = max(0.0, min(1.0, (y - (visibleH - edgeZone)) / edgeZone))
                    delta = 1.8 + 7.2 * ratio * ratio
                }
                guard abs(delta) > 0.05 else { return }
                let minY = -sv.adjustedContentInset.top
                let maxY = max(minY, sv.contentSize.height - visibleH + sv.adjustedContentInset.bottom)
                let nextY = min(max(sv.contentOffset.y + delta, minY), maxY)
                if abs(nextY - sv.contentOffset.y) > 0.1 {
                    sv.contentOffset = CGPoint(x: sv.contentOffset.x, y: nextY)
                    self.updateCardAndTarget(pointerInOverlayY: self.lastPointerInOverlayY, fromAutoScroll: true)
                }
            }
        }
    }

    private func updateCardAndTarget(pointerInOverlayY: CGFloat, fromAutoScroll: Bool) {
        guard let sv = scrollView, let overlay = overlayContainer, let card = floatingCard else { return }

        let minCenterY = rowHeight * 0.35
        let maxCenterY = max(minCenterY, overlay.bounds.height - rowHeight * 0.35)
        let desiredCenterY = pointerInOverlayY + touchOffsetFromCardCenterY
        let clampedCenterY = min(max(desiredCenterY, minCenterY), maxCenterY)

        // 1:1 120Hz finger tracking for the floating card.
        card.center = CGPoint(x: card.center.x, y: clampedCenterY)

        let cardCenterYInScroll = clampedCenterY + sv.contentOffset.y
        let nextDest = computeTargetDest(cardCenterYInScroll: cardCenterYInScroll)
        if nextDest != currentDest {
            currentDest = nextDest
            selectionGenerator.selectionChanged()
            selectionGenerator.prepare()
            animateNeighborDisplacements(to: nextDest)
            updateInsertionIndicator(for: nextDest, animated: true)
        } else if fromAutoScroll {
            updateInsertionIndicator(for: currentDest, animated: false)
        }
    }

    private func computeTargetDest(cardCenterYInScroll: CGFloat) -> Int {
        guard rowCount > 1 else { return 0 }
        let hysteresis: CGFloat = 3.0
        let raw = Int(floor((cardCenterYInScroll - listOriginY) / rowHeight))
        let clamped = min(max(0, raw), rowCount - 1)
        if clamped > currentDest {
            let boundary = listOriginY + CGFloat(currentDest + 1) * rowHeight + hysteresis
            if cardCenterYInScroll < boundary {
                return currentDest
            }
        } else if clamped < currentDest {
            let boundary = listOriginY + CGFloat(currentDest) * rowHeight - hysteresis
            if cardCenterYInScroll > boundary {
                return currentDest
            }
        }
        return clamped
    }

    private func applySourceSlotDimming(dimmed: Bool, animated: Bool) {
        guard let sourceBucket = buckets[sourceIndex] else { return }
        let applyViews = {
            for item in sourceBucket.views {
                item.view.alpha = dimmed ? min(item.originalAlpha, 0.22) : item.originalAlpha
            }
        }
        if animated {
            UIView.animate(withDuration: 0.12, delay: 0, options: [.beginFromCurrentState, .allowUserInteraction], animations: applyViews)
        } else {
            applyViews()
        }
        CATransaction.begin()
        CATransaction.setDisableActions(!animated)
        for item in sourceBucket.layers {
            item.layer.opacity = dimmed ? min(item.originalOpacity, 0.22) : item.originalOpacity
        }
        CATransaction.commit()
    }

    private func animateNeighborDisplacements(to dest: Int) {
        var viewUpdates: [(UIView, CGAffineTransform)] = []
        var layerUpdates: [(CALayer, CGFloat)] = []

        for row in 0..<rowCount {
            guard row != sourceIndex, let bucket = buckets[row] else { continue }
            let targetDy: CGFloat
            if dest > sourceIndex && row > sourceIndex && row <= dest {
                targetDy = -rowHeight
            } else if dest < sourceIndex && row >= dest && row < sourceIndex {
                targetDy = rowHeight
            } else {
                targetDy = 0.0
            }
            if appliedOffsets[row] == targetDy {
                continue
            }
            appliedOffsets[row] = targetDy
            let transform = targetDy == 0.0 ? CGAffineTransform.identity : CGAffineTransform(translationX: 0, y: targetDy)
            for item in bucket.views {
                viewUpdates.append((item.view, transform))
            }
            for item in bucket.layers {
                layerUpdates.append((item.layer, targetDy))
            }
        }

        if !viewUpdates.isEmpty {
            UIView.animate(
                withDuration: 0.22,
                delay: 0,
                usingSpringWithDamping: 0.82,
                initialSpringVelocity: 0.3,
                options: [.beginFromCurrentState, .allowUserInteraction]
            ) {
                for (view, transform) in viewUpdates {
                    view.transform = transform
                }
            }
        }

        for (layer, targetDy) in layerUpdates {
            let fromTy = layer.presentation()?.affineTransform().ty ?? layer.affineTransform().ty
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.setAffineTransform(targetDy == 0.0 ? .identity : CGAffineTransform(translationX: 0, y: targetDy))
            CATransaction.commit()

            let spring = CASpringAnimation(keyPath: "transform.translation.y")
            spring.fromValue = fromTy
            spring.toValue = targetDy
            spring.mass = 1.0
            spring.stiffness = 380.0
            spring.damping = 32.0
            spring.initialVelocity = 0.3
            spring.duration = spring.settlingDuration
            layer.add(spring, forKey: "iosLayerDragShift")
        }
    }

    private func updateInsertionIndicator(for dest: Int, animated: Bool) {
        guard let sv = scrollView, let indicator = insertionIndicator else { return }
        if dest == sourceIndex {
            if animated {
                UIView.animate(withDuration: 0.14, delay: 0, options: [.beginFromCurrentState, .curveEaseOut]) {
                    indicator.alpha = 0.0
                }
            } else {
                indicator.alpha = 0.0
            }
            return
        }

        let edgeYInScroll: CGFloat
        if dest > sourceIndex {
            let listBottom = listOriginY + CGFloat(rowCount) * rowHeight
            edgeYInScroll = min(listOriginY + CGFloat(dest + 1) * rowHeight, listBottom - 2.0)
        } else {
            edgeYInScroll = max(listOriginY + CGFloat(dest) * rowHeight, listOriginY + 2.0)
        }
        let targetYInOverlay = edgeYInScroll - sv.contentOffset.y

        let wasHidden = indicator.alpha < 0.05
        if wasHidden {
            indicator.center = CGPoint(x: indicator.center.x, y: targetYInOverlay)
        }

        if animated {
            UIView.animate(
                withDuration: 0.20,
                delay: 0,
                usingSpringWithDamping: 0.84,
                initialSpringVelocity: 0.3,
                options: [.beginFromCurrentState, .allowUserInteraction]
            ) {
                indicator.center = CGPoint(x: indicator.center.x, y: targetYInOverlay)
                indicator.alpha = 1.0
            }
        } else {
            indicator.center = CGPoint(x: indicator.center.x, y: targetYInOverlay)
            indicator.alpha = 1.0
        }
    }

    private func buildInsertionIndicator(width: CGFloat, accentColor: UIColor) -> UIView {
        let container = UIView(frame: CGRect(x: 0, y: 0, width: max(40.0, width), height: 8.0))
        container.backgroundColor = .clear
        container.isUserInteractionEnabled = false

        let dot = UIView(frame: CGRect(x: 6.0, y: 0.5, width: 7.0, height: 7.0))
        dot.backgroundColor = accentColor
        dot.layer.cornerRadius = 3.5
        dot.layer.shadowColor = accentColor.cgColor
        dot.layer.shadowOpacity = 0.35
        dot.layer.shadowRadius = 3.0
        dot.layer.shadowOffset = .zero
        container.addSubview(dot)

        let lineWidth = max(16.0, container.bounds.width - 18.0)
        let line = UIView(frame: CGRect(x: 11.0, y: 2.75, width: lineWidth, height: 2.5))
        line.backgroundColor = accentColor
        line.layer.cornerRadius = 1.25
        line.autoresizingMask = [.flexibleWidth]
        container.addSubview(line)

        return container
    }

    private func buildFloatingCard(
        frame: CGRect,
        sourceRectInHost: CGRect,
        hostView: UIView,
        layerName: String,
        dark: Bool,
        accentColor: UIColor,
        surfaceColor: UIColor,
        textColor: UIColor,
        borderColor: UIColor
    ) -> UIView {
        let card = UIView(frame: frame)
        card.backgroundColor = .clear
        card.isUserInteractionEnabled = false
        card.layer.shadowColor = UIColor.black.cgColor
        card.layer.shadowOpacity = dark ? 0.46 : 0.20
        card.layer.shadowRadius = 12.0
        card.layer.shadowOffset = CGSize(width: 0, height: 6)
        card.layer.shadowPath = UIBezierPath(roundedRect: card.bounds, cornerRadius: 8.0).cgPath

        let clip = UIView(frame: card.bounds)
        clip.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        clip.layer.cornerRadius = 8.0
        clip.layer.cornerCurve = .continuous
        clip.clipsToBounds = true
        clip.layer.borderWidth = 1.0
        clip.layer.borderColor = accentColor.withAlphaComponent(dark ? 0.52 : 0.44).cgColor

        // Adaptive opaque surface plate so underlying rows never bleed through.
        let fallbackPlate = dark
            ? UIColor(white: 0.19, alpha: 0.96)
            : UIColor(white: 0.99, alpha: 0.96)
        clip.backgroundColor = fallbackPlate

        let tintPlate = UIView(frame: clip.bounds)
        tintPlate.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        tintPlate.backgroundColor = surfaceColor.withAlphaComponent(dark ? 0.55 : 0.45)
        clip.addSubview(tintPlate)

        if sourceRectInHost.width > 4, sourceRectInHost.height > 4,
           let snapshot = hostView.resizableSnapshotView(
               from: sourceRectInHost,
               afterScreenUpdates: false,
               withCapInsets: .zero
           ) {
            snapshot.frame = CGRect(
                x: (clip.bounds.width - sourceRectInHost.width) * 0.5,
                y: (clip.bounds.height - sourceRectInHost.height) * 0.5,
                width: sourceRectInHost.width,
                height: sourceRectInHost.height
            )
            clip.addSubview(snapshot)
        } else {
            // Safe fallback card if compositor snapshot is unavailable.
            let accentPill = UIView(frame: CGRect(x: 8, y: 9, width: 3, height: max(12, clip.bounds.height - 18)))
            accentPill.backgroundColor = accentColor
            accentPill.layer.cornerRadius = 1.5
            clip.addSubview(accentPill)

            let label = UILabel(frame: CGRect(x: 18, y: 0, width: max(40, clip.bounds.width - 36), height: clip.bounds.height))
            label.text = layerName
            label.font = .systemFont(ofSize: 14, weight: .medium)
            label.textColor = textColor
            label.lineBreakMode = .byTruncatingTail
            clip.addSubview(label)
            _ = borderColor
        }

        card.addSubview(clip)
        return card
    }

    private func collectRowBuckets(
        in scrollView: UIScrollView,
        pointerView: IOSLayerPointerView,
        overlay: UIView,
        rowCount: Int,
        rowHeight: CGFloat,
        listOriginY: CGFloat
    ) -> [Int: RowBucket] {
        var allPointers: [IOSLayerPointerView] = []
        collectPointerViews(in: scrollView, into: &allPointers)

        let listContainer: UIView
        if allPointers.count >= 2 {
            listContainer = lowestCommonAncestor(of: allPointers, boundedBy: scrollView) ?? scrollView
        } else {
            listContainer = scrollView
        }

        var result: [Int: RowBucket] = [:]
        let maxRowItemHeight = rowHeight + 10.0

        func collectViews(in container: UIView, depth: Int) {
            for subview in container.subviews {
                if subview === overlay || subview.isHidden {
                    continue
                }
                if container is UIScrollView {
                    let typeName = String(describing: type(of: subview))
                    if typeName.contains("ScrollIndicator") || (subview.bounds.width <= 12.0 && subview.bounds.height > rowHeight * 1.2) {
                        continue
                    }
                }
                let rectInScroll = subview.convert(subview.bounds, to: scrollView)
                guard rectInScroll.width > 0.5, rectInScroll.height > 0.5 else { continue }

                if rectInScroll.height <= maxRowItemHeight && countPointerViews(in: subview) <= 1 {
                    let band = Int(floor((rectInScroll.midY - listOriginY) / rowHeight))
                    if band >= 0 && band < rowCount {
                        result[band, default: RowBucket()].views.append((subview, subview.alpha))
                    }
                } else if depth < 4 {
                    collectViews(in: subview, depth: depth + 1)
                }
            }

            collectStandaloneSublayers(of: container.layer, depth: depth)
        }

        func collectStandaloneSublayers(of parentLayer: CALayer, depth: Int) {
            guard let sublayers = parentLayer.sublayers else { return }
            for sublayer in sublayers {
                if sublayer.delegate is UIView || sublayer.isHidden {
                    continue
                }
                let rectInScroll = scrollView.layer.convert(sublayer.bounds, from: sublayer)
                guard rectInScroll.width > 0.5, rectInScroll.height > 0.5 else { continue }

                if rectInScroll.height <= maxRowItemHeight {
                    let band = Int(floor((rectInScroll.midY - listOriginY) / rowHeight))
                    if band >= 0 && band < rowCount {
                        result[band, default: RowBucket()].layers.append((sublayer, sublayer.opacity))
                    }
                } else if depth < 4 {
                    collectStandaloneSublayers(of: sublayer, depth: depth + 1)
                }
            }
        }

        collectViews(in: listContainer, depth: 0)
        _ = pointerView
        return result
    }

    private func collectPointerViews(in root: UIView, into result: inout [IOSLayerPointerView]) {
        if let pointer = root as? IOSLayerPointerView {
            result.append(pointer)
            return
        }
        for subview in root.subviews {
            collectPointerViews(in: subview, into: &result)
        }
    }

    private func countPointerViews(in root: UIView) -> Int {
        if root is IOSLayerPointerView {
            return 1
        }
        var total = 0
        for subview in root.subviews {
            total += countPointerViews(in: subview)
            if total > 1 { return total }
        }
        return total
    }

    private func lowestCommonAncestor(of views: [UIView], boundedBy boundary: UIView) -> UIView? {
        guard let first = views.first else { return nil }
        var chain: [UIView] = []
        var cur: UIView? = first
        while let v = cur {
            chain.append(v)
            if v === boundary { break }
            cur = v.superview
        }
        var shared = Set(chain.map { ObjectIdentifier($0) })
        for v in views.dropFirst() {
            var currentSet = Set<ObjectIdentifier>()
            var node: UIView? = v
            while let n = node {
                currentSet.insert(ObjectIdentifier(n))
                if n === boundary { break }
                node = n.superview
            }
            shared.formIntersection(currentSet)
        }
        return chain.first { shared.contains(ObjectIdentifier($0)) }
    }
}

@MainActor
private final class IOSLayerPointerView: UIView, UIGestureRecognizerDelegate {
    var rowIndex: Int = 0
    var rowCount: Int = 0
    var layerName: String = ""
    var dark: Bool = true
    var accentColor: UIColor = .systemBlue
    var surfaceColor: UIColor = .secondarySystemBackground
    var textColor: UIColor = .label
    var borderColor: UIColor = .separator

    var isSelected: () -> Bool = { false }
    var isMultiSelected: () -> Bool = { false }
    var selectRow: () -> Void = {}
    var toggleSelectRow: () -> Void = {}
    var rangeSelectRow: () -> Void = {}
    var rename: () -> Void = {}
    var commitMove: (Int64) -> Void = { _ in }

    private let animator = IOSLayerDragAnimator()
    private weak var activeDragRecognizer: UIGestureRecognizer?
    private var directDragRecognizer: LayerDirectDragGestureRecognizer!

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isUserInteractionEnabled = true
        isMultipleTouchEnabled = false

        let touchTypes: [NSNumber] = [
            NSNumber(value: UITouch.TouchType.direct.rawValue),
            NSNumber(value: UITouch.TouchType.pencil.rawValue),
        ]

        let singleTap = ModifierTapGestureRecognizer(target: self, action: #selector(handleSingleTap(_:)))
        singleTap.numberOfTapsRequired = 1
        addGestureRecognizer(singleTap)

        let doubleTap = ModifierTapGestureRecognizer(target: self, action: #selector(handleDoubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        addGestureRecognizer(doubleTap)

        // Direct vertical drag on the selected row, on the left thumbnail drag zone (x <= 46pt),
        // or anywhere when the list does not need scrolling. Stationary long-presses never start
        // dragging so SwiftUI's native ContextMenu pops up cleanly on every row.
        let directDrag = LayerDirectDragGestureRecognizer(
            target: self,
            action: #selector(handleDragGesture(_:))
        )
        directDrag.maximumNumberOfTouches = 1
        directDrag.cancelsTouchesInView = true
        directDrag.allowedTouchTypes = touchTypes
        directDrag.delegate = self
        directDrag.shouldAcceptTouchAt = { [weak self] localPoint in
            self?.isEligibleForDirectDrag(at: localPoint) ?? false
        }
        addGestureRecognizer(directDrag)
        self.directDragRecognizer = directDrag
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            activeDragRecognizer = nil
            animator.cancelDrag()
        }
    }

    func notifyModelUpdated(newRowIndex: Int) {
        animator.notifyModelUpdated(newRowIndex: newRowIndex)
    }

    private func findEnclosingScrollView() -> UIScrollView? {
        var current = superview
        while let view = current {
            if let sv = view as? UIScrollView {
                return sv
            }
            current = view.superview
        }
        return nil
    }

    private func scrollViewNeedsVerticalScroll(_ scrollView: UIScrollView) -> Bool {
        let inset = scrollView.adjustedContentInset
        let visibleHeight = scrollView.bounds.height - inset.top - inset.bottom
        let effectiveContentHeight = max(scrollView.contentSize.height, CGFloat(rowCount) * max(1.0, bounds.height))
        return effectiveContentHeight > visibleHeight + 2.0
    }

    private func isEligibleForDirectDrag(at localPoint: CGPoint? = nil) -> Bool {
        guard rowCount > 1 else { return false }
        if isSelected() {
            return true
        }
        // Left thumbnail area acts as an immediate reorder handle even on unselected rows
        // inside a long scrollable list, keeping body swipes for scrolling and stationary
        // long-presses free for the native ContextMenu.
        if let pt = localPoint, pt.x <= 46.0 {
            return true
        }
        // When the layer list fits inside the viewport and does not need vertical scrolling,
        // allow direct drag from anywhere on any row without rubber-band bounce.
        if let sv = findEnclosingScrollView(), !scrollViewNeedsVerticalScroll(sv) {
            return true
        }
        return false
    }

    // MARK: UIGestureRecognizerDelegate

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if gestureRecognizer === directDragRecognizer {
            guard touch.type == .direct || touch.type == .pencil else { return false }
            guard rowCount > 1 else { return false }
            return true
        }
        return true
    }

    override func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        if gestureRecognizer === directDragRecognizer {
            return isEligibleForDirectDrag(at: directDragRecognizer.startLocationInView)
        }
        return super.gestureRecognizerShouldBegin(gestureRecognizer)
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
        if gestureRecognizer === directDragRecognizer {
            if let sv = otherGestureRecognizer.view as? UIScrollView,
               otherGestureRecognizer === sv.panGestureRecognizer {
                return true
            }
        }
        return false
    }

    // MARK: Actions

    @objc private func handleSingleTap(_ recognizer: ModifierTapGestureRecognizer) {
        guard !animator.isActive, !animator.isSettling else { return }
        let mods = recognizer.lastModifierFlags
        if mods.contains(.shift) {
            rangeSelectRow()
            return
        }
        if mods.contains(.command) || mods.contains(.control) {
            toggleSelectRow()
            return
        }
        if !isSelected() || isMultiSelected() {
            selectRow()
        }
    }

    @objc private func handleDoubleTap(_ recognizer: ModifierTapGestureRecognizer) {
        guard !animator.isActive, !animator.isSettling else { return }
        let mods = recognizer.lastModifierFlags
        if mods.contains(.shift) {
            rangeSelectRow()
            return
        }
        if mods.contains(.command) || mods.contains(.control) {
            toggleSelectRow()
            return
        }
        if !isSelected() {
            selectRow()
        }
        rename()
    }

    @objc private func handleDragGesture(_ recognizer: UIGestureRecognizer) {
        switch recognizer.state {
        case .began:
            if activeDragRecognizer != nil && activeDragRecognizer !== recognizer {
                return
            }
            activeDragRecognizer = recognizer
            if !isSelected() {
                selectRow()
            }
            animator.beginDrag(
                pointerView: self,
                scrollView: findEnclosingScrollView(),
                recognizer: recognizer,
                sourceIndex: rowIndex,
                rowCount: rowCount,
                layerName: layerName,
                dark: dark,
                accentColor: accentColor,
                surfaceColor: surfaceColor,
                textColor: textColor,
                borderColor: borderColor
            )
        case .changed:
            guard activeDragRecognizer === recognizer else { return }
            animator.updateDrag(recognizer: recognizer)
        case .ended:
            guard activeDragRecognizer === recognizer else { return }
            activeDragRecognizer = nil
            animator.endDrag { [weak self] finalOffset in
                self?.commitMove(finalOffset)
            }
        case .cancelled, .failed:
            guard activeDragRecognizer === recognizer else { return }
            activeDragRecognizer = nil
            animator.cancelDrag()
        default:
            break
        }
    }
}

private struct IOSLayerPointer: UIViewRepresentable {
    var rowIndex: Int
    var rowCount: Int
    var layerName: String
    var dark: Bool
    var accentColor: UIColor
    var surfaceColor: UIColor
    var textColor: UIColor
    var borderColor: UIColor
    var isSelected: () -> Bool
    var isMultiSelected: () -> Bool
    var selectRow: () -> Void
    var toggleSelectRow: () -> Void
    var rangeSelectRow: () -> Void
    var rename: () -> Void
    var commitMove: (Int64) -> Void

    func makeUIView(context: Context) -> IOSLayerPointerView { IOSLayerPointerView() }
    func updateUIView(_ view: IOSLayerPointerView, context: Context) {
        view.rowIndex = rowIndex
        view.rowCount = rowCount
        view.layerName = layerName
        view.dark = dark
        view.accentColor = accentColor
        view.surfaceColor = surfaceColor
        view.textColor = textColor
        view.borderColor = borderColor
        view.isSelected = isSelected
        view.isMultiSelected = isMultiSelected
        view.selectRow = selectRow
        view.toggleSelectRow = toggleSelectRow
        view.rangeSelectRow = rangeSelectRow
        view.rename = rename
        view.commitMove = commitMove
        view.notifyModelUpdated(newRowIndex: rowIndex)
    }
}
#endif

private struct LayerRenameEditor: View {
    let props: LayerSurfaceNativeProps
    var save: (String) -> Void
    var cancel: () -> Void
    @State var name: String
    @FocusState private var focused: Bool

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(verbatim: props.layerNameLabel).font(.headline)
            TextField("", text: $name)
                .accessibilityLabel(Text(verbatim: props.layerNameLabel))
                .textFieldStyle(.roundedBorder)
                .focused($focused)
                .onSubmit { if !trimmed.isEmpty { save(trimmed) } }
            HStack {
                Spacer()
                Button(action: cancel) { Text(verbatim: props.cancelText) }
                    .keyboardShortcut(.cancelAction)
                Button { save(trimmed) } label: { Text(verbatim: props.saveText) }
                    .keyboardShortcut(.defaultAction)
                    .disabled(trimmed.isEmpty)
            }
        }
        .frame(width: 212)
        .padding(12)
        .presentationCompactAdaptation(.popover)
        .onAppear { focused = true }
    }
}

struct LayerSurfaceNativeView: View {
    let props: LayerSurfaceNativeProps
    let actions: LayerSurfaceNativeActions
    let theme: BernNativeTheme
    @State private var editing = false
    @State private var moving = false

    private func select() {
        if !props.selected { actions.selectRow() }
    }

    private func selectSingle() {
        if !props.selected || props.multiSelected { actions.selectRow() }
    }

    private func move(_ offset: Double?, _ ended: Bool) {
        let index = props.rowIndex
        let position = min(max(0, Double(index) + (offset ?? 0)), Double(max(0, props.rowCount - 1)))
        let dest = Int64(position.rounded())
        let preview = dest == index ? -1 : dest
        if !ended {
            actions.setMovePosition(position * props.rowHeight)
            if !moving {
                moving = true
                actions.setMoveFrom(index)
            }
        }
        if ended || props.moveTo != preview { actions.setMoveTo(preview) }
        if ended {
            if preview >= 0 {
                actions.reorder()
                actions.setMoveTo(-1)
            }
            if moving {
                moving = false
                actions.setMoveFrom(-1)
            }
        }
    }

    @ViewBuilder private var pointer: some View {
        #if os(macOS)
        LayerPointer(
            isSelected: { props.selected },
            isMultiSelected: { props.multiSelected },
            selectRow: { actions.selectRow() },
            toggleSelectRow: { actions.toggleSelectRow() },
            rangeSelectRow: { actions.rangeSelectRow() },
            contextSelectRow: { actions.contextSelectRow() },
            rename: { editing = true },
            move: move
        )
            .bernTooltip(props.moveFrom < 0 ? props.layerName : "",
                         detail: props.moveFrom < 0 ? props.hint : "")
        #elseif os(iOS)
        IOSLayerPointer(
            rowIndex: Int(props.rowIndex),
            rowCount: Int(props.rowCount),
            layerName: props.layerName,
            dark: theme.dark,
            accentColor: UIColor(theme.accent),
            surfaceColor: UIColor(theme.role("surface.panel")),
            textColor: UIColor(theme.textPrimary),
            borderColor: UIColor(theme.border),
            isSelected: { props.selected },
            isMultiSelected: { props.multiSelected },
            selectRow: { actions.selectRow() },
            toggleSelectRow: { actions.toggleSelectRow() },
            rangeSelectRow: { actions.rangeSelectRow() },
            rename: { editing = true },
            commitMove: { offset in move(Double(offset), true) }
        )
        #else
        GeometryReader { proxy in
            Color.clear.contentShape(Rectangle())
                .onTapGesture { selectSingle() }
                .simultaneousGesture(TapGesture(count: 2).onEnded { select(); editing = true })
                .simultaneousGesture(
                    LongPressGesture(minimumDuration: 0.28).sequenced(before: DragGesture(minimumDistance: 0))
                        .onChanged { phase in
                            if case .second(true, let drag?) = phase {
                                if !moving { select() }
                                move(drag.translation.height / max(proxy.size.height, 1), false)
                            }
                        }
                        .onEnded { phase in
                            if case .second(true, let drag?) = phase {
                                move(drag.translation.height / max(proxy.size.height, 1), true)
                            } else { move(nil, true) }
                        }
                )
        }
        #endif
    }

    var body: some View {
        pointer
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: props.layerName))
            .accessibilityHint(Text(verbatim: props.hint))
            .accessibilityAddTraits(props.selected ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { selectSingle() }
            .accessibilityAction(named: Text(verbatim: props.layerNameLabel)) { select(); editing = true }
            .accessibilityAdjustableAction { direction in move(direction == .increment ? -1 : 1, true) }
            .bernPopover(isPresented: $editing, placement: "below") {
                LayerRenameEditor(props: props, save: { name in
                    if name != props.layerName { actions.setLayerName(name) }
                    editing = false
                }, cancel: { editing = false }, name: props.layerName)
            }
            .onChange(of: editing) { _, open in actions.setRenameOpen(open) }
            .onChange(of: props.selected) { _, selected in if !selected { editing = false } }
            .onDisappear {
                if moving { move(nil, true) }
                if editing { actions.setRenameOpen(false) }
            }
    }
}
