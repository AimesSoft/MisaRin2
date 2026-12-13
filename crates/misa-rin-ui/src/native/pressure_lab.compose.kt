import android.os.SystemClock
import android.view.MotionEvent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Locale
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.truncate

private data class PressureLabPalette(
    val isDark: Boolean,
    val surfaceCanvas: Color,
    val surfacePanel: Color,
    val surfaceRaised: Color,
    val selectionBg: Color,
    val controlBorder: Color,
    val divider: Color,
    val accent: Color,
    val onAccent: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
) {
    private data class Anchor(
        val b: Double,
        val canvas: Double,
        val panel: Double,
        val raised: Double,
        val sel: Double,
        val border: Double,
        val divider: Double,
        val accent: Double,
        val onAccent: Double,
        val t1: Double,
        val t2: Double,
        val t3: Double,
    )

    companion object {
        private val anchors = listOf(
            Anchor(0.00, 16.0, 24.0, 30.0, 52.0, 60.0, 44.0, 230.0, 16.0, 232.0, 170.0, 102.0),
            Anchor(0.25, 30.0, 39.0, 46.0, 66.0, 74.0, 56.0, 232.0, 24.0, 234.0, 180.0, 112.0),
            Anchor(0.50, 40.0, 50.0, 58.0, 78.0, 86.0, 66.0, 234.0, 30.0, 236.0, 188.0, 126.0),
            Anchor(0.80, 52.0, 63.0, 71.0, 93.0, 102.0, 80.0, 239.0, 34.0, 240.0, 200.0, 142.0),
            Anchor(1.00, 62.0, 73.0, 82.0, 105.0, 114.0, 92.0, 244.0, 36.0, 245.0, 210.0, 154.0),
        )

        private fun gray(v: Double): Color {
            val c = (v.coerceIn(0.0, 255.0) / 255.0).toFloat()
            return Color(c, c, c, 1f)
        }

        fun resolve(isDark: Boolean, darkBrightness: Double): PressureLabPalette {
            if (!isDark) {
                return PressureLabPalette(
                    isDark = false,
                    surfaceCanvas = Color(0xFFECECEF),
                    surfacePanel = Color(0xFFE5E5E9),
                    surfaceRaised = Color(0xFFF4F4F6),
                    selectionBg = Color(0xFFD6D6DF),
                    controlBorder = Color(0xFFBCBCC6),
                    divider = Color(0xFFD0D0D8),
                    accent = Color(0xFF18181C),
                    onAccent = Color(0xFFF8F8FA),
                    textPrimary = Color(0xFF141418),
                    textSecondary = Color(0xFF52525C),
                    textMuted = Color(0xFF8A8A94),
                )
            }
            val b = if (darkBrightness.isFinite()) darkBrightness.coerceIn(0.0, 1.0) else 0.50
            val i0 = when {
                b <= anchors[1].b -> 0
                b <= anchors[2].b -> 1
                b <= anchors[3].b -> 2
                else -> 3
            }
            val a = anchors[i0]
            val z = anchors[i0 + 1]
            val span = z.b - a.b
            val t = if (span > 1e-9) (b - a.b) / span else 0.0
            fun lerp(u: Double, v: Double): Color = gray(u + (v - u) * t)
            return PressureLabPalette(
                isDark = true,
                surfaceCanvas = lerp(a.canvas, z.canvas),
                surfacePanel = lerp(a.panel, z.panel),
                surfaceRaised = lerp(a.raised, z.raised),
                selectionBg = lerp(a.sel, z.sel),
                controlBorder = lerp(a.border, z.border),
                divider = lerp(a.divider, z.divider),
                accent = lerp(a.accent, z.accent),
                onAccent = lerp(a.onAccent, z.onAccent),
                textPrimary = lerp(a.t1, z.t1),
                textSecondary = lerp(a.t2, z.t2),
                textMuted = lerp(a.t3, z.t3),
            )
        }
    }
}

private enum class PressureLabNib(val minW: Double, val maxW: Double) {
    PENCIL(0.6, 6.2),
    CEL(0.6, 14.5),
    INK(0.6, 20.0),
}

private data class LabStrokePoint(
    val nx: Double,
    val ny: Double,
    val raw: Double,
    val tiltDeg: Double,
)

private data class LabStroke(
    val nib: PressureLabNib,
    val isDemo: Boolean,
    val points: MutableList<LabStrokePoint>,
)

private object PressureLabMath {
    const val GAMMA_MIN = 0.25
    const val GAMMA_MAX = 3.20
    val PRESETS = doubleArrayOf(0.65, 1.00, 1.55, 2.20)

    fun clamp01(v: Double): Double = if (v.isFinite()) v.coerceIn(0.0, 1.0) else 0.0

    fun snapGamma(v: Double): Double {
        val c = if (v.isFinite()) v.coerceIn(GAMMA_MIN, GAMMA_MAX) else 1.0
        return (c * 100.0).roundToInt() / 100.0
    }

    fun mapPressure(raw: Double, gamma: Double, enabled: Boolean): Double {
        val r = clamp01(raw)
        if (!enabled) return 1.0
        return r.pow(gamma.coerceIn(GAMMA_MIN, GAMMA_MAX))
    }

    fun widthFor(mapped: Double, nib: PressureLabNib): Double {
        return nib.minW + (nib.maxW - nib.minW) * clamp01(mapped)
    }

    fun makeDemoStroke(nib: PressureLabNib): LabStroke {
        val n = 110
        val pts = ArrayList<LabStrokePoint>(n + 1)
        for (i in 0..n) {
            val t = i.toDouble() / n.toDouble()
            val nx = 0.10 + 0.80 * t
            val ny = 0.53 - 0.25 * sin(t * PI * 1.92) + 0.03 * cos(t * PI * 3.0)
            val env = sin(t * PI).coerceAtLeast(0.0).pow(1.35)
            val swell = 0.62 + 0.38 * sin(t * PI * 2.15 - 0.25)
            val raw = (env * swell * 1.18).coerceIn(0.015, 0.99)
            pts.add(LabStrokePoint(nx, ny, raw, 0.0))
        }
        return LabStroke(nib, true, pts)
    }
}

private object PressureLabTiltReader {
    private val motionEventMethod by lazy {
        runCatching {
            PointerEvent::class.java.declaredMethods.firstOrNull { m ->
                m.parameterTypes.isEmpty() &&
                    MotionEvent::class.java.isAssignableFrom(m.returnType) &&
                    m.name.startsWith("getMotionEvent")
            }?.apply { isAccessible = true }
        }.getOrNull()
    }

    fun tiltDegrees(event: PointerEvent, pointerId: Long): Double {
        val me = runCatching { motionEventMethod?.invoke(event) as? MotionEvent }.getOrNull()
            ?: return 0.0
        if (me.pointerCount <= 0) return 0.0
        val idx = me.findPointerIndex(pointerId.toInt()).let { if (it in 0 until me.pointerCount) it else 0 }
        val rad = me.getAxisValue(MotionEvent.AXIS_TILT, idx).toDouble()
        if (!rad.isFinite()) return 0.0
        return Math.toDegrees(rad).coerceIn(0.0, 90.0)
    }
}

private fun DrawScope.drawLabStrokeSegment(
    p0: LabStrokePoint,
    p1: LabStrokePoint,
    nib: PressureLabNib,
    gamma: Double,
    pressureEnabled: Boolean,
    densityScale: Float,
) {
    val x0 = (p0.nx * size.width).toDouble()
    val y0 = (p0.ny * size.height).toDouble()
    val x1 = (p1.nx * size.width).toDouble()
    val y1 = (p1.ny * size.height).toDouble()
    val m0 = PressureLabMath.mapPressure(p0.raw, gamma, pressureEnabled)
    val m1 = PressureLabMath.mapPressure(p1.raw, gamma, pressureEnabled)
    val w0 = PressureLabMath.widthFor(m0, nib) * densityScale
    val w1 = PressureLabMath.widthFor(m1, nib) * densityScale
    val dx = x1 - x0
    val dy = y1 - y0
    val dist = hypot(dx, dy)
    val steps = max(1, ceil(dist / (1.4 * densityScale)).toInt())

    for (i in 0..steps) {
        val t = i.toDouble() / steps.toDouble()
        val x = (x0 + dx * t).toFloat()
        val y = (y0 + dy * t).toFloat()
        val bw = (w0 + (w1 - w0) * t).toFloat()
        val m = m0 + (m1 - m0) * t
        when (nib) {
            PressureLabNib.PENCIL -> {
                val a = (0.20 + m * 0.72).toFloat().coerceIn(0f, 1f)
                drawCircle(Color(26, 26, 28).copy(alpha = a), radius = bw * 0.5f, center = Offset(x, y))
                val rawG = sin((x / densityScale) * 12.9898 + (y / densityScale) * 78.233) * 43758.5453
                val grain = rawG - truncate(rawG)
                if (abs(grain) > 0.35) {
                    val gx = (x + grain * bw * 0.6).toFloat()
                    val gy = (y - grain * bw * 0.5).toFloat()
                    drawRect(
                        color = Color(40, 40, 44).copy(alpha = a * 0.45f),
                        topLeft = Offset(gx, gy),
                        size = Size(1.1f * densityScale, 1.1f * densityScale),
                    )
                }
            }
            PressureLabNib.INK -> {
                drawCircle(Color(12, 12, 14).copy(alpha = 0.12f), radius = bw * 0.58f, center = Offset(x, y))
                drawCircle(Color(0xFF0D0D0F), radius = bw * 0.48f, center = Offset(x, y))
            }
            PressureLabNib.CEL -> {
                drawCircle(Color(0xFF111113), radius = bw * 0.5f, center = Offset(x, y))
            }
        }
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current
    val d = density.density.coerceAtLeast(1f)
    val pal = PressureLabPalette.resolve(theme.dark, props.darkBrightness)

    var gamma by remember { mutableDoubleStateOf(PressureLabMath.snapGamma(props.curveGamma)) }
    var selectedNib by remember { mutableStateOf(PressureLabNib.CEL) }
    var draggingCurve by remember { mutableStateOf(false) }
    var liveRaw by remember { mutableStateOf<Double?>(null) }
    var liveMapped by remember { mutableStateOf<Double?>(null) }

    val strokes = remember { mutableListOf(PressureLabMath.makeDemoStroke(PressureLabNib.CEL)) }
    var strokeRevision by remember { mutableIntStateOf(0) }

    var telRaw by remember { mutableDoubleStateOf(0.62) }
    var telTiltDeg by remember { mutableDoubleStateOf(0.0) }
    var lastGammaDispatchMs by remember { mutableLongStateOf(0L) }
    var lastDispatchedGamma by remember { mutableDoubleStateOf(-1.0) }

    val latestProps by rememberUpdatedState(props)
    val latestActions by rememberUpdatedState(actions)

    LaunchedEffect(props.curveGamma) {
        val incoming = PressureLabMath.snapGamma(props.curveGamma)
        if (!draggingCurve && abs(incoming - gamma) > 1e-4) {
            gamma = incoming
            lastDispatchedGamma = incoming
        }
    }

    fun commitGamma(value: Double, force: Boolean) {
        val next = PressureLabMath.snapGamma(value)
        gamma = next
        val now = SystemClock.uptimeMillis()
        if (force || (abs(next - lastDispatchedGamma) > 1e-5 && (now - lastGammaDispatchMs) >= 25L)) {
            lastDispatchedGamma = next
            lastGammaDispatchMs = now
            latestActions.setCurveGamma(next)
        }
    }

    fun emitDiag(kind: String, x: Double, y: Double, raw: Double, mapped: Double, tiltDeg: Double) {
        val entry = String.format(
            Locale.US,
            "STYLUS %s (%.1f,%.1f) p=%.2f->%.2f tilt=%d°",
            kind,
            x,
            y,
            PressureLabMath.clamp01(raw),
            PressureLabMath.clamp01(mapped),
            tiltDeg.roundToInt(),
        )
        latestActions.setDiagEntry(entry)
    }

    val curTelMapped = if (telRaw > 0.0) {
        PressureLabMath.mapPressure(telRaw, gamma, props.pressureEnabled)
    } else {
        0.0
    }
    val curTelWidth = if (telRaw > 0.0) {
        PressureLabMath.widthFor(curTelMapped, selectedNib)
    } else {
        0.0
    }

    val shape2 = RoundedCornerShape(2.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(266.dp)
            .clip(shape2)
            .background(pal.surfaceCanvas)
            .border(1.dp, pal.controlBorder, shape2),
    ) {
        // LEFT PANE (50%): Interactive Gamma Pressure Curve
        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxHeight()
                .alpha(if (props.pressureEnabled) 1f else 0.45f),
        ) {
            // Left Header (30.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(30.dp)
                    .background(pal.surfacePanel)
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BasicText(
                    text = props.titleCurve,
                    style = TextStyle(
                        color = pal.textPrimary,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Box(
                    modifier = Modifier
                        .height(20.dp)
                        .clip(shape2)
                        .background(pal.surfaceRaised)
                        .border(1.dp, pal.controlBorder, shape2)
                        .padding(horizontal = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        text = String.format(Locale.US, "γ %.2f", gamma),
                        style = TextStyle(
                            color = pal.textPrimary,
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Medium,
                        ),
                        maxLines = 1,
                    )
                }
                Spacer(Modifier.width(4.dp))
                Box(
                    modifier = Modifier
                        .size(22.dp)
                        .clip(shape2)
                        .clickable { commitGamma(1.00, force = true) },
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        text = "↺",
                        style = TextStyle(
                            color = pal.textSecondary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                        ),
                        maxLines = 1,
                    )
                }
            }

            Box(Modifier.fillMaxWidth().height(1.dp).background(pal.controlBorder))

            // Middle Curve Plot Stage
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .background(pal.surfaceCanvas),
            ) {
                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .pointerInput(Unit) {
                            val padL = 26f * d
                            val padR = 14f * d
                            val padT = 14f * d
                            val padB = 22f * d
                            fun gammaAt(pos: Offset): Double {
                                val pW = max(24f, size.width - padL - padR)
                                val pH = max(24f, size.height - padT - padB)
                                val nx = ((pos.x - padL) / pW).toDouble().coerceIn(0.12, 0.88)
                                val ny = (1.0 - (pos.y - padT) / pH).toDouble().coerceIn(0.03, 0.97)
                                return PressureLabMath.snapGamma(ln(ny) / ln(nx))
                            }
                            awaitEachGesture {
                                val down = awaitFirstDown(requireUnconsumed = false)
                                draggingCurve = true
                                commitGamma(gammaAt(down.position), force = false)
                                down.consume()
                                while (true) {
                                    val ev = awaitPointerEvent()
                                    if (ev.type == PointerEventType.Scroll) {
                                        val deltaY = ev.changes.firstOrNull()?.scrollDelta?.y ?: 0f
                                        if (abs(deltaY) > 0.01f) {
                                            commitGamma(gamma + if (deltaY < 0f) -0.05 else 0.05, force = true)
                                        }
                                        continue
                                    }
                                    val ch = ev.changes.firstOrNull { it.id == down.id }
                                        ?: ev.changes.firstOrNull()
                                        ?: break
                                    if (!ch.pressed) {
                                        draggingCurve = false
                                        commitGamma(gammaAt(ch.position), force = true)
                                        ch.consume()
                                        break
                                    }
                                    commitGamma(gammaAt(ch.position), force = false)
                                    ch.consume()
                                }
                            }
                        },
                ) {
                    val pL = 26f * d
                    val pR = size.width - 14f * d
                    val pT = 14f * d
                    val pB = size.height - 22f * d
                    val pW = max(24f, pR - pL)
                    val pH = max(24f, pB - pT)

                    // 4x4 grid
                    for (step in 1..3) {
                        val f = step / 4f
                        val gx = pL + f * pW
                        val gy = pT + f * pH
                        drawLine(pal.divider, Offset(gx, pT), Offset(gx, pB), strokeWidth = d)
                        drawLine(pal.divider, Offset(pL, gy), Offset(pR, gy), strokeWidth = d)
                    }
                    // Plot frame
                    drawRect(
                        color = pal.controlBorder,
                        topLeft = Offset(pL, pT),
                        size = Size(pW, pH),
                        style = Stroke(width = d),
                    )
                    // Diagonal y = x
                    drawLine(
                        color = pal.textMuted.copy(alpha = 0.65f),
                        start = Offset(pL, pB),
                        end = Offset(pR, pT),
                        strokeWidth = d,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f * d, 4f * d), 0f),
                    )
                    // Area fill & curve
                    val curvePath = Path()
                    val fillPath = Path()
                    curvePath.moveTo(pL, pB)
                    fillPath.moveTo(pL, pB)
                    val steps = 64
                    for (i in 1..steps) {
                        val x = i.toDouble() / steps.toDouble()
                        val y = x.pow(gamma)
                        val px = pL + (x * pW).toFloat()
                        val py = pB - (y * pH).toFloat()
                        curvePath.lineTo(px, py)
                        fillPath.lineTo(px, py)
                    }
                    fillPath.lineTo(pR, pB)
                    fillPath.close()
                    drawPath(fillPath, color = pal.accent.copy(alpha = 0.09f))
                    drawPath(
                        curvePath,
                        color = pal.accent,
                        style = Stroke(width = 2f * d, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                    // Handle at x = 0.5
                    val hx = pL + 0.5f * pW
                    val hy = pB - (0.5.pow(gamma) * pH).toFloat()
                    val dashGuide = PathEffect.dashPathEffect(floatArrayOf(2f * d, 3f * d), 0f)
                    drawLine(pal.textMuted.copy(alpha = 0.5f), Offset(hx, pT), Offset(hx, pB), strokeWidth = d, pathEffect = dashGuide)
                    drawLine(pal.textMuted.copy(alpha = 0.5f), Offset(pL, hy), Offset(pR, hy), strokeWidth = d, pathEffect = dashGuide)
                    if (draggingCurve) {
                        drawCircle(pal.accent.copy(alpha = 0.18f), radius = 11f * d, center = Offset(hx, hy))
                    }
                    drawCircle(pal.surfaceCanvas, radius = 6.5f * d, center = Offset(hx, hy))
                    drawCircle(pal.accent, radius = 6.5f * d, center = Offset(hx, hy), style = Stroke(width = 2f * d))
                    drawCircle(pal.accent, radius = 2.2f * d, center = Offset(hx, hy))

                    // Live stylus tracking dot
                    val lr = liveRaw
                    val lm = liveMapped
                    if (lr != null && lm != null) {
                        val tx = pL + (PressureLabMath.clamp01(lr) * pW).toFloat()
                        val ty = pB - (PressureLabMath.clamp01(lm) * pH).toFloat()
                        val liveDash = PathEffect.dashPathEffect(floatArrayOf(3f * d, 2f * d), 0f)
                        drawLine(pal.accent.copy(alpha = 0.6f), Offset(tx, ty), Offset(tx, pB), strokeWidth = d, pathEffect = liveDash)
                        drawLine(pal.accent.copy(alpha = 0.6f), Offset(pL, ty), Offset(tx, ty), strokeWidth = d, pathEffect = liveDash)
                        drawCircle(pal.accent.copy(alpha = 0.22f), radius = 8f * d, center = Offset(tx, ty))
                        drawCircle(pal.accent, radius = 3.5f * d, center = Offset(tx, ty))
                    }
                }

                // Minimal monospace axis ticks
                val tickStyle = TextStyle(color = pal.textMuted, fontSize = 9.5.sp, fontFamily = FontFamily.Monospace)
                BasicText("1", style = tickStyle, modifier = Modifier.align(Alignment.TopStart).padding(start = 8.dp, top = 8.dp))
                BasicText(".5", style = tickStyle, modifier = Modifier.align(Alignment.CenterStart).padding(start = 4.dp, bottom = 8.dp))
                BasicText("0", style = tickStyle, modifier = Modifier.align(Alignment.BottomStart).padding(start = 8.dp, bottom = 18.dp))
                BasicText("0.0", style = tickStyle, modifier = Modifier.align(Alignment.BottomStart).padding(start = 26.dp, bottom = 4.dp))
                BasicText("0.5", style = tickStyle, modifier = Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, bottom = 4.dp))
                BasicText("1.0", style = tickStyle, modifier = Modifier.align(Alignment.BottomEnd).padding(end = 14.dp, bottom = 4.dp))
            }

            Box(Modifier.fillMaxWidth().height(1.dp).background(pal.controlBorder))

            // Left Footer: 4 Equal Preset Buttons (34.dp)
            val presetLabels = listOf(props.presetLight, props.presetLinear, props.presetHeavy, props.presetHard)
            val presetNums = listOf("0.65", "1.00", "1.55", "2.20")
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(34.dp)
                    .background(pal.surfacePanel),
            ) {
                for (i in 0 until 4) {
                    val pg = PressureLabMath.PRESETS[i]
                    val active = abs(gamma - pg) < 0.03
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .background(if (active) pal.selectionBg else Color.Transparent)
                            .clickable { commitGamma(pg, force = true) },
                    ) {
                        if (active) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(2.dp)
                                    .align(Alignment.TopCenter)
                                    .background(pal.accent),
                            )
                        }
                        Row(
                            modifier = Modifier.align(Alignment.Center).padding(horizontal = 2.dp),
                            horizontalArrangement = Arrangement.spacedBy(2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            BasicText(
                                text = presetLabels[i],
                                style = TextStyle(
                                    color = if (active) pal.textPrimary else pal.textSecondary,
                                    fontSize = 10.5.sp,
                                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                                ),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            BasicText(
                                text = presetNums[i],
                                style = TextStyle(
                                    color = if (active) pal.textPrimary else pal.textMuted,
                                    fontSize = 9.5.sp,
                                    fontFamily = FontFamily.Monospace,
                                ),
                                maxLines = 1,
                            )
                        }
                    }
                    if (i < 3) {
                        Box(Modifier.width(1.dp).fillMaxHeight().background(pal.controlBorder))
                    }
                }
            }
        }

        // Center 1dp vertical divider
        Box(Modifier.width(1.dp).fillMaxHeight().background(pal.controlBorder))

        // RIGHT PANE (50%): Pure White High-Contrast Stylus Test Pad
        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxHeight(),
        ) {
            // Right Header (30.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(30.dp)
                    .background(pal.surfacePanel)
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // 3-nib sharp segmented toggle
                val nibNames = listOf(props.brushPencil, props.brushCel, props.brushInk)
                val nibValues = listOf(PressureLabNib.PENCIL, PressureLabNib.CEL, PressureLabNib.INK)
                Row(
                    modifier = Modifier
                        .height(22.dp)
                        .clip(shape2)
                        .background(pal.surfaceCanvas)
                        .border(1.dp, pal.controlBorder, shape2),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    for (i in 0 until 3) {
                        val nib = nibValues[i]
                        val active = selectedNib == nib
                        Box(
                            modifier = Modifier
                                .fillMaxHeight()
                                .background(if (active) pal.accent else Color.Transparent)
                                .clickable {
                                    selectedNib = nib
                                    if (strokes.size == 1 && strokes[0].isDemo) {
                                        strokes[0] = strokes[0].copy(nib = nib)
                                        strokeRevision++
                                    }
                                }
                                .padding(horizontal = 7.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            BasicText(
                                text = nibNames[i],
                                style = TextStyle(
                                    color = if (active) pal.onAccent else pal.textSecondary,
                                    fontSize = 11.sp,
                                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                                ),
                                maxLines = 1,
                            )
                        }
                        if (i < 2) {
                            Box(Modifier.width(1.dp).fillMaxHeight().background(pal.controlBorder))
                        }
                    }
                }

                Spacer(Modifier.weight(1f))

                // Redraw & Clear buttons
                Box(
                    modifier = Modifier
                        .height(22.dp)
                        .clip(shape2)
                        .background(pal.surfaceRaised)
                        .border(1.dp, pal.controlBorder, shape2)
                        .clickable {
                            if (strokes.isEmpty()) {
                                strokes.add(PressureLabMath.makeDemoStroke(selectedNib))
                                telRaw = 0.62
                                telTiltDeg = 0.0
                            } else {
                                for (i in strokes.indices) {
                                    if (strokes[i].isDemo) strokes[i] = strokes[i].copy(nib = selectedNib)
                                }
                            }
                            strokeRevision++
                        }
                        .padding(horizontal = 7.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        text = props.btnRedraw,
                        style = TextStyle(color = pal.textPrimary, fontSize = 11.sp),
                        maxLines = 1,
                    )
                }
                Spacer(Modifier.width(5.dp))
                Box(
                    modifier = Modifier
                        .height(22.dp)
                        .clip(shape2)
                        .background(pal.surfaceRaised)
                        .border(1.dp, pal.controlBorder, shape2)
                        .clickable {
                            strokes.clear()
                            liveRaw = null
                            liveMapped = null
                            telRaw = 0.0
                            telTiltDeg = 0.0
                            strokeRevision++
                        }
                        .padding(horizontal = 7.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        text = props.btnClear,
                        style = TextStyle(color = pal.textPrimary, fontSize = 11.sp),
                        maxLines = 1,
                    )
                }
            }

            Box(Modifier.fillMaxWidth().height(1.dp).background(pal.controlBorder))

            // Middle Pure White Paper Drawing Area (NO placeholder text)
            Canvas(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .background(Color.White)
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val w = max(1f, size.width.toFloat())
                            val h = max(1f, size.height.toFloat())
                            val downPos = down.position
                            val startMs = SystemClock.uptimeMillis()
                            var lastMs = startMs
                            var lastPos = downPos
                            var simSmooth = 0.16

                            val isPen = down.type == PointerType.Stylus || down.type == PointerType.Eraser
                            val startRaw = when {
                                isPen && down.pressure > 0f -> down.pressure.toDouble().coerceIn(0.01, 1.0)
                                !latestProps.pressureEnabled && !latestProps.simulatePressure -> 1.0
                                else -> 0.18
                            }
                            val startTilt = if (isPen) PressureLabTiltReader.tiltDegrees(currentEvent, down.id.value) else 0.0
                            val startMapped = PressureLabMath.mapPressure(startRaw, gamma, latestProps.pressureEnabled)

                            val stroke = LabStroke(
                                nib = selectedNib,
                                isDemo = false,
                                points = mutableListOf(
                                    LabStrokePoint(
                                        (downPos.x / w).toDouble().coerceIn(0.0, 1.0),
                                        (downPos.y / h).toDouble().coerceIn(0.0, 1.0),
                                        startRaw,
                                        startTilt,
                                    ),
                                ),
                            )
                            strokes.add(stroke)
                            strokeRevision++
                            var peakRaw = startRaw
                            var peakTilt = startTilt

                            liveRaw = startRaw
                            liveMapped = startMapped
                            telRaw = startRaw
                            telTiltDeg = startTilt
                            emitDiag("DOWN", (downPos.x / d).toDouble(), (downPos.y / d).toDouble(), startRaw, startMapped, startTilt)
                            down.consume()

                            while (true) {
                                val ev = awaitPointerEvent()
                                val ch = ev.changes.firstOrNull { it.id == down.id }
                                    ?: ev.changes.firstOrNull()
                                    ?: break
                                val pos = ch.position
                                if (!ch.pressed) {
                                    val pm = PressureLabMath.mapPressure(peakRaw, gamma, latestProps.pressureEnabled)
                                    emitDiag("UP", (pos.x / d).toDouble(), (pos.y / d).toDouble(), peakRaw, pm, peakTilt)
                                    liveRaw = null
                                    liveMapped = null
                                    telRaw = peakRaw
                                    telTiltDeg = peakTilt
                                    ch.consume()
                                    break
                                }
                                val distPx = hypot((pos.x - lastPos.x).toDouble(), (pos.y - lastPos.y).toDouble())
                                val distDip = distPx / d
                                if (distDip >= 1.2) {
                                    val nowMs = SystemClock.uptimeMillis()
                                    val dtMs = max(1L, nowMs - lastMs).toDouble()
                                    val penMove = ch.type == PointerType.Stylus || ch.type == PointerType.Eraser
                                    val raw = if (penMove && ch.pressure > 0f) {
                                        ch.pressure.toDouble().coerceIn(0.01, 1.0)
                                    } else if (!latestProps.pressureEnabled && !latestProps.simulatePressure) {
                                        1.0
                                    } else {
                                        val speed = distDip / max(8.0, dtMs)
                                        val rampIn = min(1.0, (nowMs - startMs).toDouble() / 110.0)
                                        val k = if (latestProps.simulatePressure) 1.55 else 1.05
                                        val speedFactor = exp(-speed * k)
                                        val target = ((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn)).coerceIn(0.08, 0.96)
                                        simSmooth = simSmooth * 0.65 + target * 0.35
                                        simSmooth
                                    }
                                    val tilt = if (penMove) PressureLabTiltReader.tiltDegrees(ev, ch.id.value) else 0.0
                                    val mapped = PressureLabMath.mapPressure(raw, gamma, latestProps.pressureEnabled)
                                    stroke.points.add(
                                        LabStrokePoint(
                                            (pos.x / w).toDouble().coerceIn(0.0, 1.0),
                                            (pos.y / h).toDouble().coerceIn(0.0, 1.0),
                                            raw,
                                            tilt,
                                        ),
                                    )
                                    strokeRevision++
                                    if (raw > peakRaw) {
                                        peakRaw = raw
                                        peakTilt = tilt
                                    }
                                    lastPos = pos
                                    lastMs = nowMs
                                    liveRaw = raw
                                    liveMapped = mapped
                                    telRaw = raw
                                    telTiltDeg = tilt
                                }
                                ch.consume()
                            }
                        }
                    },
            ) {
                // Subscribe to strokeRevision so Canvas redraws on every stroke update
                val _rev = strokeRevision
                drawRect(Color.White)

                // Extremely faint crosshair guide
                val guide = Color.Black.copy(alpha = 0.055f)
                val midX = size.width * 0.5f
                val midY = size.height * 0.5f
                drawLine(guide, Offset(0f, midY), Offset(size.width, midY), strokeWidth = d)
                drawLine(guide, Offset(midX, 0f), Offset(midX, size.height), strokeWidth = d)

                for (s in strokes) {
                    val pts = s.points
                    if (pts.isEmpty()) continue
                    if (pts.size == 1) {
                        drawLabStrokeSegment(pts[0], pts[0], s.nib, gamma, props.pressureEnabled, d)
                    } else {
                        for (i in 1 until pts.size) {
                            drawLabStrokeSegment(pts[i - 1], pts[i], s.nib, gamma, props.pressureEnabled, d)
                        }
                    }
                }
            }

            Box(Modifier.fillMaxWidth().height(1.dp).background(pal.controlBorder))

            // Right Footer: Dual-Track Micro-Meter + Live Telemetry (34.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(34.dp)
                    .background(pal.surfacePanel)
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                // Dual-track pressure micro-meter
                Box(
                    modifier = Modifier
                        .size(width = 36.dp, height = 12.dp)
                        .clip(RoundedCornerShape(1.dp))
                        .background(pal.surfaceCanvas)
                        .border(1.dp, pal.controlBorder, RoundedCornerShape(1.dp)),
                ) {
                    Column(
                        modifier = Modifier.fillMaxSize().padding(2.dp),
                        verticalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(PressureLabMath.clamp01(telRaw).toFloat())
                                .height(3.dp)
                                .background(pal.textMuted),
                        )
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(PressureLabMath.clamp01(curTelMapped).toFloat())
                                .height(3.dp)
                                .background(pal.accent),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .align(Alignment.Center)
                            .width(1.dp)
                            .fillMaxHeight()
                            .background(pal.divider),
                    )
                }

                val telStyle = TextStyle(
                    color = pal.textSecondary,
                    fontSize = 10.sp,
                    fontFamily = FontFamily.Monospace,
                )
                BasicText(
                    text = String.format(
                        Locale.US,
                        "%s %.2f → %s %.2f",
                        props.lblRaw,
                        telRaw,
                        props.lblMapped,
                        curTelMapped,
                    ),
                    style = telStyle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                BasicText(
                    text = String.format(
                        Locale.US,
                        "%s %.1fpx · %s %d°",
                        props.lblWidth,
                        curTelWidth,
                        props.lblTilt,
                        telTiltDeg.roundToInt(),
                    ),
                    style = telStyle,
                    maxLines = 1,
                )
            }
        }
    }
}
