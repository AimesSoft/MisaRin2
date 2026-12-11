import SwiftUI

private func streamlineGray(_ byte: Double) -> Color {
    Color(.sRGB, white: byte / 255, opacity: 1)
}

private struct StreamlineInk: View, Animatable {
    nonisolated var t: Double
    nonisolated var animatableData: Double {
        get { t }
        set { t = newValue }
    }

    var body: some View {
        Canvas { ctx, _ in
            var ink = Path()
            for edge in 0...1 {
                for i in 0...56 {
                    let u = Double(edge == 0 ? i : 56 - i) / 56
                    let env = sin(.pi * u)
                    let y = 14 - 3.9 * sin(2 * .pi * u) + 2.55 * (1 - t) * env * sin(9 * .pi * u)
                    let r = 0.5 + 1.1 * env * (0.65 + 0.35 * t)
                    let p = CGPoint(x: 39 + 38 * u, y: edge == 0 ? y - r : y + r)
                    if edge == 0 && i == 0 { ink.move(to: p) } else { ink.addLine(to: p) }
                }
            }
            ink.closeSubpath()
            ctx.fill(ink, with: .color(streamlineGray((150 + 82 * t).rounded())))
        }
    }
}

private struct StreamlineFace: ButtonStyle {
    let hover: Bool
    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .background(RoundedRectangle(cornerRadius: 2).fill(streamlineGray(pressed ? 57 : hover ? 48 : 40)))
            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(streamlineGray(pressed ? 236 : hover ? 140 : 86), lineWidth: 1))
    }
}

struct StreamlineButtonNativeView: View {
    let props: StreamlineButtonNativeProps
    let actions: StreamlineButtonNativeActions
    let theme: BernNativeTheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hovered = false
    @State private var showHint = false
    @State private var held = false

    var body: some View {
        Button {
            if !held { actions.setPenStreamline(!props.penStreamline) }
            held = false
        } label: {
            ZStack(alignment: .topLeading) {
                StreamlineInk(t: props.penStreamline ? 1 : 0)
                    .animation(reduceMotion ? nil : .timingCurve(1/3, 1, 2/3, 1, duration: 0.115), value: props.penStreamline)
                Text(verbatim: props.caption)
                    .foregroundColor(streamlineGray(188))
                    .frame(height: 28).offset(x: 6)
                Rectangle().fill(streamlineGray(82)).frame(width: 1, height: 18).offset(x: 82, y: 5)
                Text(verbatim: props.penStreamline ? props.onText : props.offText)
                    .foregroundColor(streamlineGray(props.penStreamline ? 236 : 188))
                    .position(x: 94, y: 14)
            }
            .font(.system(size: 12))
            .frame(width: 106, height: 28)
            .contentShape(Rectangle())
        }
        .buttonStyle(StreamlineFace(hover: hovered))
        .onHover { hovered = $0 }
        .accessibilityLabel(Text(verbatim: props.penStreamlineLabel))
        .accessibilityValue(Text(verbatim: props.penStreamline ? props.onText : props.offText))
        .accessibilityHint(Text(verbatim: props.hint))
        #if os(macOS)
        .help(Text(verbatim: props.penStreamlineLabel + "\n" + props.hint))
        #else
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.48, maximumDistance: 8).onEnded { _ in
            held = true
            showHint = true
        })
        .popover(isPresented: $showHint) {
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: props.penStreamlineLabel).bold()
                Text(verbatim: props.hint)
            }.font(.caption).padding(10)
        }
        .onChange(of: showHint) { if !showHint { held = false } }
        #endif
    }
}
