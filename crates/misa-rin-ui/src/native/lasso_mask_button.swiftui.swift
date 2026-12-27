import SwiftUI

private struct LassoMaskInk: View, Animatable {
    let color: Color
    nonisolated var t: Double
    nonisolated var animatableData: Double {
        get { t }
        set { t = newValue }
    }

    var body: some View {
        Canvas { ctx, size in
            var loop = Path()
            let cx = size.width - 48.0
            let cy = 14.0
            for i in 0..<32 {
                let a = (Double(i) / 32.0) * .pi * 2.0
                let wobble = 1.0 + 0.10 * sin(2.0 * a + 0.6) - 0.08 * cos(3.0 * a - 0.4)
                let p = CGPoint(x: cx + 14.5 * wobble * cos(a), y: cy + 7.4 * wobble * sin(a))
                if i == 0 { loop.move(to: p) } else { loop.addLine(to: p) }
            }
            loop.closeSubpath()
            if t > 0.01 {
                ctx.fill(
                    loop,
                    with: .color(Color(red: 138.0 / 255.0, green: 43.0 / 255.0, blue: 226.0 / 255.0).opacity(0.48 * t))
                )
            }
            ctx.stroke(
                loop,
                with: .color(color.opacity(0.72 + 0.28 * t)),
                style: StrokeStyle(lineWidth: 1.25, dash: [3.0, 2.5])
            )
        }
    }
}

private struct LassoMaskFace: ButtonStyle {
    let hover: Bool
    let theme: BernNativeTheme
    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background(RoundedRectangle(cornerRadius: 2).fill(theme.role(pressed ? "selection.background" : hover ? "fill.strong" : "fill.subtle")))
            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(pressed ? theme.textPrimary : hover ? theme.textSecondary : theme.border, lineWidth: 1))
    }
}

struct LassoMaskButtonNativeView: View {
    let props: LassoMaskButtonNativeProps
    let actions: LassoMaskButtonNativeActions
    let theme: BernNativeTheme

    private let width: CGFloat = 112
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false
    @State private var showHint = false
    @State private var held = false

    var body: some View {
        let isOn = props.maskEnabled
        let title = props.maskEnabledLabel
        let hint = props.hint
        let status = isOn ? props.onText : props.offText

        Button {
            if !held { actions.setMaskEnabled(!isOn) }
            held = false
        } label: {
            ZStack(alignment: .topLeading) {
                LassoMaskInk(color: theme.textPrimary, t: isOn ? 1 : 0)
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
        .buttonStyle(LassoMaskFace(hover: hovered, theme: theme))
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
