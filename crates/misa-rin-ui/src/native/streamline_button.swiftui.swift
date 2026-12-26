import SwiftUI

private struct StreamlineInk: View, Animatable {
    let pressure: Bool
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
                    let y = pressure ? 17 - 6 * u :
                        14 - 3.9 * sin(2 * .pi * u) + 2.55 * (1 - t) * env * sin(9 * .pi * u)
                    let r = pressure ? 1.5 * (1 - t) + 3.5 * t * env :
                        0.5 + 1.1 * env * (0.65 + 0.35 * t)
                    let p = CGPoint(x: size.width - 67 + 38 * u, y: edge == 0 ? y - r : y + r)
                    if edge == 0 && i == 0 { ink.move(to: p) } else { ink.addLine(to: p) }
                }
            }
            ink.closeSubpath()
            ctx.fill(ink, with: .color(color.opacity(0.68 + 0.32 * t)))
        }
    }
}

private struct StreamlineFace: ButtonStyle {
    let hover: Bool
    let theme: BernNativeTheme
    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background(RoundedRectangle(cornerRadius: 2).fill(theme.role(pressed ? "selection.background" : hover ? "fill.strong" : "fill.subtle")))
            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(pressed ? theme.textPrimary : hover ? theme.textSecondary : theme.border, lineWidth: 1))
    }
}

struct StreamlineButtonNativeView: View {
    let props: StreamlineButtonNativeProps
    let actions: StreamlineButtonNativeActions
    let theme: BernNativeTheme

    var body: some View {
        HStack(spacing: 6) {
            StrokeSwitch(theme: theme, pressure: false, isOn: props.penStreamline, title: props.penStreamlineLabel,
                         caption: props.caption, hint: props.hint, onText: props.onText,
                         offText: props.offText, set: actions.setPenStreamline)
            StrokeSwitch(theme: theme, pressure: true, isOn: props.virtualPressure, title: props.virtualPressureLabel,
                         caption: props.pressureCaption, hint: props.pressureHint, onText: props.onText,
                         offText: props.offText, set: actions.setVirtualPressure)
        }
    }
}

private struct StrokeSwitch: View {
    let theme: BernNativeTheme
    let pressure: Bool
    let isOn: Bool
    let title, caption, hint, onText, offText: String
    let set: @MainActor (Bool) -> Void
    private var width: CGFloat { pressure ? 130 : 106 }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false
    @State private var showHint = false
    @State private var held = false

    var body: some View {
        Button {
            if !held { set(!isOn) }
            held = false
        } label: {
            ZStack(alignment: .topLeading) {
                StreamlineInk(pressure: pressure, color: theme.textPrimary, t: isOn ? 1 : 0)
                    .animation(reduceMotion ? nil : .timingCurve(1/3, 1, 2/3, 1, duration: 0.115), value: isOn)
                Text(verbatim: caption)
                    .foregroundColor(theme.textPrimary)
                    .frame(height: 28).offset(x: 6)
                Rectangle().fill(theme.border).frame(width: 1, height: 18).offset(x: width - 24, y: 5)
                Text(verbatim: isOn ? onText : offText)
                    .foregroundColor(theme.textPrimary.opacity(isOn ? 1 : 0.8))
                    .position(x: width - 12, y: 14)
            }
            .font(.system(size: 12))
            .frame(width: width, height: 28)
            .contentShape(Rectangle())
        }
        .buttonStyle(StreamlineFace(hover: hovered, theme: theme))
        .onHover { hovered = $0 }
        .accessibilityLabel(Text(verbatim: title))
        .accessibilityValue(Text(verbatim: isOn ? onText : offText))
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
