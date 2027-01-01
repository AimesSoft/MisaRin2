import SwiftUI
#if os(macOS)
import AppKit

// AppKit supplies native double-click timing without deferring single clicks,
// consumes left clicks/double-clicks so titlebar double-click never zooms or
// minimizes the window, and leaves scrollWheel untouched for the horizontal strip.
private final class TabPointerView: NSView {
    var isActive: () -> Bool = { false }
    var selectTab: () -> Void = {}
    var rename: () -> Void = {}
    private var mouseIsDown = false
    private var pendingDoubleClick = false

    override var isFlipped: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        mouseIsDown = true
        pendingDoubleClick = (event.clickCount == 2)
        if !isActive() {
            selectTab()
        }
    }

    override func mouseUp(with event: NSEvent) {
        guard mouseIsDown else { return }
        mouseIsDown = false
        let wasDouble = pendingDoubleClick
        pendingDoubleClick = false
        if wasDouble && bounds.contains(convert(event.locationInWindow, from: nil)) {
            rename()
        }
    }

    override func cancelOperation(_ sender: Any?) {
        mouseIsDown = false
        pendingDoubleClick = false
    }
}

private struct TabPointer: NSViewRepresentable {
    var isActive: () -> Bool
    var selectTab: () -> Void
    var rename: () -> Void

    func makeNSView(context: Context) -> TabPointerView { TabPointerView() }
    func updateNSView(_ view: TabPointerView, context: Context) {
        view.isActive = isActive
        view.selectTab = selectTab
        view.rename = rename
    }
}
#elseif os(iOS)
import UIKit

@MainActor
private final class IOSTabPointerView: UIView {
    var isActive: () -> Bool = { false }
    var selectTab: () -> Void = {}
    var rename: () -> Void = {}

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isUserInteractionEnabled = true
        isMultipleTouchEnabled = false

        let singleTap = UITapGestureRecognizer(target: self, action: #selector(handleSingleTap))
        singleTap.numberOfTapsRequired = 1
        addGestureRecognizer(singleTap)

        let doubleTap = UITapGestureRecognizer(target: self, action: #selector(handleDoubleTap))
        doubleTap.numberOfTapsRequired = 2
        addGestureRecognizer(doubleTap)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    @objc private func handleSingleTap() {
        if !isActive() {
            selectTab()
        }
    }

    @objc private func handleDoubleTap() {
        if !isActive() {
            selectTab()
        }
        rename()
    }
}

private struct IOSTabPointer: UIViewRepresentable {
    var isActive: () -> Bool
    var selectTab: () -> Void
    var rename: () -> Void

    func makeUIView(context: Context) -> IOSTabPointerView { IOSTabPointerView() }
    func updateUIView(_ view: IOSTabPointerView, context: Context) {
        view.isActive = isActive
        view.selectTab = selectTab
        view.rename = rename
    }
}
#endif

private struct TabRenameEditor: View {
    let props: TabSurfaceNativeProps
    var save: (String) -> Void
    var cancel: () -> Void
    @State var title: String
    @FocusState private var focused: Bool

    private var trimmed: String { title.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(verbatim: props.tabTitleLabel).font(.headline)
            TextField("", text: $title)
                .accessibilityLabel(Text(verbatim: props.tabTitleLabel))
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
        .onAppear {
            focused = true
            Task { @MainActor in
                #if os(macOS)
                _ = NSApplication.shared.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil)
                #elseif os(iOS)
                _ = UIApplication.shared.sendAction(#selector(UIResponder.selectAll(_:)), to: nil, from: nil, for: nil)
                #endif
            }
        }
    }
}

struct TabSurfaceNativeView: View {
    let props: TabSurfaceNativeProps
    let actions: TabSurfaceNativeActions
    let theme: BernNativeTheme
    @State private var editing = false

    private func select() {
        if !props.active { actions.selectTab() }
    }

    @ViewBuilder private var pointer: some View {
        #if os(macOS)
        TabPointer(
            isActive: { props.active },
            selectTab: { actions.selectTab() },
            rename: { editing = true }
        )
        .bernTooltip(props.tabTitle, detail: props.hint)
        #elseif os(iOS)
        IOSTabPointer(
            isActive: { props.active },
            selectTab: { actions.selectTab() },
            rename: { editing = true }
        )
        #else
        Color.clear.contentShape(Rectangle())
            .onTapGesture { select() }
            .simultaneousGesture(TapGesture(count: 2).onEnded { select(); editing = true })
        #endif
    }

    var body: some View {
        pointer
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: props.tabTitle))
            .accessibilityHint(Text(verbatim: props.hint))
            .accessibilityAddTraits(props.active ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { select() }
            .accessibilityAction(named: Text(verbatim: props.tabTitleLabel)) { select(); editing = true }
            .bernPopover(isPresented: $editing, placement: "below") {
                TabRenameEditor(props: props, save: { title in
                    if title != props.tabTitle { actions.setTabTitle(title) }
                    editing = false
                }, cancel: { editing = false }, title: props.tabTitle)
            }
            .onChange(of: editing) { _, open in actions.setRenameOpen(open) }
            .onChange(of: props.active) { _, active in if !active { editing = false } }
            .onDisappear {
                if editing { actions.setRenameOpen(false) }
            }
    }
}
