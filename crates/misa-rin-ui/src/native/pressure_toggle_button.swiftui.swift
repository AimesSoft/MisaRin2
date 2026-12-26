import SwiftUI

private struct PressureToggleInk: View, Animatable {
    let color: Color
    nonisolated var t: Double
    nonisolated var animatableData: Double {
        get { t }
        set { t = newValue }
    }

    var body: some View {
        Canvas { ctx, size in
            var ink = Path()
            for edge in 0...1 {
                for i in 0...56 {
                    let u = Double(edge == 0 ? i : 56 - i) / 56
                    let env = sin(.pi * u)
                    let y = 17 - 6 * u
                    let r = 1.5 * (1 - t) + 3.5 * t * env
                    let p = CGPoint(x: size.width - 67 + 38 * u, y: edge == 0 ? y - r : y + r)
                    if edge == 0 && i == 0 { ink.move(to: p) } else { ink.addLine(to: p) }
                }
            }
            ink.closeSubpath()
            ctx.fill(ink, with: .color(color.opacity(0.68 + 0.32 * t)))
        }
    }
}

private struct PressureToggleFace: ButtonStyle {
    let hover: Bool
    let theme: BernNativeTheme
    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background(RoundedRectangle(cornerRadius: 2).fill(theme.role(pressed ? "selection.background" : hover ? "fill.strong" : "fill.subtle")))
            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(pressed ? theme.textPrimary : hover ? theme.textSecondary : theme.border, lineWidth: 1))
    }
}

struct PressureToggleButtonNativeView: View {
    let props: PressureToggleButtonNativeProps
    let actions: PressureToggleButtonNativeActions
    let theme: BernNativeTheme

    private let width: CGFloat = 124
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false
    @State private var showHint = false
    @State private var held = false

    var body: some View {
        let isOn = props.pressureEnabled
        let title = props.pressureEnabledLabel
        let hint = props.hint
        let status = isOn ? props.onText : props.offText

        Button {
            if !held { actions.setPressureEnabled(!isOn) }
            held = false
        } label: {
            ZStack(alignment: .topLeading) {
                PressureToggleInk(color: theme.textPrimary, t: isOn ? 1 : 0)
                    .animation(reduceMotion ? nil : .timingCurve(1/3, 1, 2/3, 1, duration: 0.115), value: isOn)
                Text(verbatim: props.caption)
                    .foregroundColor(theme.textPrimary)
                    .frame(height: 28).offset(x: 6)
                Rectangle().fill(theme.border).frame(width: 1, height: 18).offset(x: width - 24, y: 5)
                Text(verbatim: status)
                    .foregroundColor(theme.textPrimary.opacity(isOn ? 1 : 0.8))
                    .position(x: width - 12, y: 14)
            }
            .font(.system(size: 12))
            .frame(width: width, height: 28)
            .contentShape(Rectangle())
        }
        .buttonStyle(PressureToggleFace(hover: hovered, theme: theme))
        .onHover { hovered = $0 }
        .accessibilityLabel(Text(verbatim: title))
        .accessibilityValue(Text(verbatim: status))
        #if os(macOS)
        .bernTooltip(title, detail: hint)
        #else
        .accessibilityHint(Text(verbatim: hint))
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.48, maximumDistance: 8).onEnded { _ in
            guard BernTooltipSettings.shared.enabled else { return }
            held = true
            showHint = true
        })
        .popover(isPresented: Binding(
            get: { showHint && BernTooltipSettings.shared.enabled },
            set: { showHint = $0 }
        )) {
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: title).bold()
                Text(verbatim: hint)
            }.font(.caption).padding(10)
        }
        .onChange(of: showHint) { if !showHint { held = false } }
        .onChange(of: BernTooltipSettings.shared.enabled) {
            if !BernTooltipSettings.shared.enabled {
                showHint = false
                held = false
            }
        }
        #endif
    }
}
