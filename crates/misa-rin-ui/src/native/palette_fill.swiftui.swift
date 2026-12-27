import SwiftUI

// The same colors are mounted simultaneously in the dock and palette window.
// Paint them synchronously so a view never misses an asynchronous image load.
struct PaletteFillNativeView: View {
    let props: PaletteFillNativeProps
    let actions: PaletteFillNativeActions
    let theme: BernNativeTheme

    var body: some View {
        let argb = props.argb
        let alpha = Double((argb >> 24) & 255) / 255
        let color = Color(.sRGB, red: Double((argb >> 16) & 255) / 255,
                          green: Double((argb >> 8) & 255) / 255,
                          blue: Double(argb & 255) / 255, opacity: alpha)
        Button(action: { actions.setForeground() }) {
            ZStack {
                if alpha < 1 {
                    Canvas { context, size in
                        let w = size.width / 4
                        let h = size.height / 4
                        for y in 0..<4 {
                            for x in 0..<4 {
                                let white = (x + y).isMultiple(of: 2) ? 204.0 : 136.0
                                let cell = CGRect(x: CGFloat(x) * w, y: CGFloat(y) * h, width: w, height: h)
                                context.fill(Path(cell), with: .color(Color(.sRGB, white: white / 255)))
                            }
                        }
                    }
                }
                color
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: props.tooltip))
    }
}
