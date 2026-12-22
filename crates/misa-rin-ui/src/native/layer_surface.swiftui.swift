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
    var move: (Int64?, Bool) -> Void = { _, _ in }
    private var start: NSPoint?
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
        doubleClick = event.clickCount == 2
        if !isSelected() {
            selectRow()
        } else if isMultiSelected() && !doubleClick {
            pendingCollapse = true
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        if !isSelected() {
            contextSelectRow()
        }
        super.rightMouseDown(with: event)
    }

    private func offset(_ event: NSEvent) -> Int64 {
        Int64(floor(convert(event.locationInWindow, from: nil).y / max(1, bounds.height)))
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
    var move: (Int64?, Bool) -> Void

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
    @State private var hovering = false
    @State private var moving = false

    private func select() {
        if !props.selected { actions.selectRow() }
    }

    private func selectSingle() {
        if !props.selected || props.multiSelected { actions.selectRow() }
    }

    private func move(_ offset: Int64?, _ ended: Bool) {
        let index = props.rowIndex
        let dest = offset.map { min(max(0, index + $0), props.rowCount - 1) } ?? index
        moving = !ended
        let preview = dest == index ? -1 : dest
        if props.moveTo != preview { actions.setMoveTo(preview) }
        if ended && preview >= 0 {
            actions.reorder()
            actions.setMoveTo(-1)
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
            .onHover { hovering = $0 }
            .bernTooltip(props.layerName, detail: props.hint)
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
                                move(Int64(floor(drag.location.y / max(proxy.size.height, 1))), false)
                            }
                        }
                        .onEnded { phase in
                            if case .second(true, let drag?) = phase {
                                move(Int64(floor(drag.location.y / max(proxy.size.height, 1))), true)
                            } else { move(nil, true) }
                        }
                )
        }
        #endif
    }

    var body: some View {
        pointer
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(hovering && !moving ? theme.textPrimary.opacity(0.06) : Color.clear)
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
                if moving { actions.setMoveTo(-1) }
                if editing { actions.setRenameOpen(false) }
            }
    }
}
