import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.isShiftPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Locale
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinCurveEditorBridge {
    external fun nativeSetBrushCurve(channelUtf8: ByteArray, curveUtf8: ByteArray): Int
}

private data class CurveControlPoint(
    val x: Double,
    val y: Double,
    val corner: Boolean = false,
)

private object CurveMath {
    const val MIN_POINTS = 2
    const val MAX_POINTS = 16
    const val MIN_X_GAP = 0.008
    const val ENDPOINT_SNAP_EPS = 0.015

    fun clamp01(v: Double): Double = if (v.isFinite()) v.coerceIn(0.0, 1.0) else 0.0

    fun defaultPoints(): List<CurveControlPoint> = listOf(
        CurveControlPoint(0.0, 0.0, false),
        CurveControlPoint(1.0, 1.0, false),
    )

    fun parse(raw: String): List<CurveControlPoint> {
        val pts = mutableListOf<CurveControlPoint>()
        for (piece in raw.split(';')) {
            var token = piece.trim()
            if (token.isEmpty()) continue
            var corner = false
            if (token.endsWith('@')) {
                corner = true
                token = token.dropLast(1).trim()
            }
            val comma = token.indexOf(',')
            if (comma <= 0 || comma >= token.length - 1) continue
            val x = token.substring(0, comma).trim().toDoubleOrNull()
            val y = token.substring(comma + 1).trim().toDoubleOrNull()
            if (x == null || y == null || !x.isFinite() || !y.isFinite()) continue
            pts.add(CurveControlPoint(clamp01(x), clamp01(y), corner))
        }
        if (pts.size < MIN_POINTS) return defaultPoints()
        pts.sortBy { it.x }
        val trimmed = if (pts.size > MAX_POINTS) {
            val last = pts.last()
            pts.take(MAX_POINTS - 1) + last
        } else {
            pts
        }.toMutableList()
        for (i in 1 until trimmed.size) {
            if (trimmed[i].x <= trimmed[i - 1].x + 1e-5) {
                trimmed[i] = trimmed[i].copy(x = min(1.0, trimmed[i - 1].x + 1e-4))
            }
        }
        return trimmed
    }

    fun serialize(points: List<CurveControlPoint>): String {
        val sorted = (if (points.size >= MIN_POINTS) points else defaultPoints()).sortedBy { it.x }
        val sb = StringBuilder(sorted.size * 14)
        for (p in sorted) {
            sb.append(String.format(Locale.US, "%.3f,%.3f", clamp01(p.x), clamp01(p.y)))
            if (p.corner) sb.append('@')
            sb.append(';')
        }
        return sb.toString()
    }

    private fun secondDerivatives(seg: List<CurveControlPoint>): DoubleArray {
        val m = seg.size
        val mVals = DoubleArray(m)
        if (m <= 2) return mVals

        val h = DoubleArray(m - 1) { i -> max(seg[i + 1].x - seg[i].x, 1e-6) }
        val k = m - 2
        val lower = DoubleArray(k)
        val diag = DoubleArray(k)
        val upper = DoubleArray(k)
        val rhs = DoubleArray(k)

        for (i in 0 until k) {
            val idx = i + 1
            val hPrev = h[idx - 1]
            val hNext = h[idx]
            lower[i] = hPrev
            diag[i] = 2.0 * (hPrev + hNext)
            upper[i] = hNext
            val slopeNext = (seg[idx + 1].y - seg[idx].y) / hNext
            val slopePrev = (seg[idx].y - seg[idx - 1].y) / hPrev
            rhs[i] = 6.0 * (slopeNext - slopePrev)
        }

        for (i in 1 until k) {
            val factor = lower[i] / max(diag[i - 1], 1e-12)
            diag[i] -= factor * upper[i - 1]
            rhs[i] -= factor * rhs[i - 1]
        }

        mVals[k] = rhs[k - 1] / max(diag[k - 1], 1e-12)
        for (i in k - 2 downTo 0) {
            mVals[i + 1] = (rhs[i] - upper[i] * mVals[i + 2]) / max(diag[i], 1e-12)
        }
        return mVals
    }

    fun sampleCurve(points: List<CurveControlPoint>, totalSegments: Int = 112): List<Pair<Double, Double>> {
        val pts = (if (points.size >= MIN_POINTS) points else defaultPoints()).sortedBy { it.x }
        val out = ArrayList<Pair<Double, Double>>(totalSegments + pts.size + 4)
        if (pts.first().x > 1e-6) {
            out.add(0.0 to clamp01(pts.first().y))
        }

        var segStart = 0
        while (segStart < pts.size - 1) {
            var segEnd = segStart + 1
            while (segEnd < pts.size - 1 && !pts[segEnd].corner) {
                segEnd += 1
            }
            val seg = pts.subList(segStart, segEnd + 1)
            val mVals = secondDerivatives(seg)

            for (i in 0 until seg.size - 1) {
                val p0 = seg[i]
                val p1 = seg[i + 1]
                val h = max(p1.x - p0.x, 1e-6)
                val steps = max(2, (h * totalSegments).roundToInt())
                val startStep = if (out.isEmpty()) 0 else 1
                for (s in startStep..steps) {
                    val t = s.toDouble() / steps.toDouble()
                    val x = p0.x + h * t
                    val y = if (seg.size == 2) {
                        p0.y + (p1.y - p0.y) * t
                    } else {
                        val dx = x - p0.x
                        val u = p1.x - x
                        val m0 = mVals[i]
                        val m1 = mVals[i + 1]
                        (m0 * u * u * u + m1 * dx * dx * dx) / (6.0 * h) +
                            (p0.y / h - m0 * h / 6.0) * u +
                            (p1.y / h - m1 * h / 6.0) * dx
                    }
                    out.add(clamp01(x) to clamp01(y))
                }
            }
            segStart = segEnd
        }

        if (pts.last().x < 1.0 - 1e-6) {
            out.add(1.0 to clamp01(pts.last().y))
        }
        return out
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current
    val d = density.density.coerceAtLeast(1f)
    val plotPadPx = with(density) { 12.dp.toPx() }
    val hitRadiusPx = with(density) { 16.dp.toPx() }
    val doubleTapDistPx = with(density) { 18.dp.toPx() }
    val longPressMoveSlopPx = with(density) { 7.dp.toPx() }

    var points by remember { mutableStateOf(CurveMath.parse(props.curve)) }
    var selectedIndex by remember { mutableIntStateOf(-1) }
    var draggingIndex by remember { mutableIntStateOf(-1) }
    var lastChannel by remember { mutableStateOf(props.channel) }
    var lastSyncedCurve by remember { mutableStateOf(props.curve) }
    var lastDispatchedCurve by remember { mutableStateOf("") }
    var lastDispatchMs by remember { mutableLongStateOf(0L) }

    var lastTapMs by remember { mutableLongStateOf(0L) }
    var lastTapPos by remember { mutableStateOf(Offset.Zero) }
    var lastTapIndex by remember { mutableIntStateOf(-1) }

    val latestChannel by rememberUpdatedState(props.channel)
    val latestActions by rememberUpdatedState(actions)

    LaunchedEffect(props.channel, props.curve) {
        val channelChanged = props.channel != lastChannel
        if (channelChanged) {
            lastChannel = props.channel
            draggingIndex = -1
            selectedIndex = -1
            lastSyncedCurve = ""
            lastDispatchedCurve = ""
        }
        if (draggingIndex < 0 || channelChanged) {
            if (props.curve != lastSyncedCurve) {
                lastSyncedCurve = props.curve
                points = CurveMath.parse(props.curve)
                if (selectedIndex >= points.size) {
                    selectedIndex = -1
                }
            }
        }
    }

    fun dispatchCurve(nextPoints: List<CurveControlPoint>, force: Boolean) {
        val serialized = CurveMath.serialize(nextPoints)
        val now = SystemClock.uptimeMillis()
        if (!force) {
            if (serialized == lastDispatchedCurve) return
            if (now - lastDispatchMs < 33L) return
        }
        lastDispatchedCurve = serialized
        lastSyncedCurve = serialized
        lastDispatchMs = now

        val chBytes = latestChannel.toByteArray(Charsets.UTF_8)
        val cvBytes = serialized.toByteArray(Charsets.UTF_8)
        runCatching {
            MisaRinCurveEditorBridge.nativeSetBrushCurve(chBytes, cvBytes)
        }
        latestActions.curveCommitted()
    }

    fun plotMetrics(w: Float, h: Float): FloatArray {
        val pL = plotPadPx
        val pT = plotPadPx
        val pW = max(16f, w - plotPadPx * 2f)
        val pH = max(16f, h - plotPadPx * 2f)
        return floatArrayOf(pL, pT, pW, pH)
    }

    fun normToView(pt: CurveControlPoint, m: FloatArray): Offset = Offset(
        x = m[0] + (pt.x * m[2]).toFloat(),
        y = m[1] + ((1.0 - pt.y) * m[3]).toFloat(),
    )

    fun viewToNorm(pos: Offset, m: FloatArray): Pair<Double, Double> {
        val nx = CurveMath.clamp01(((pos.x - m[0]) / m[2]).toDouble())
        val ny = CurveMath.clamp01(1.0 - ((pos.y - m[1]) / m[3]).toDouble())
        return nx to ny
    }

    fun hitTest(pos: Offset, list: List<CurveControlPoint>, m: FloatArray): Int {
        var bestIdx = -1
        var bestDist = hitRadiusPx
        for (i in list.indices) {
            val p = normToView(list[i], m)
            val dist = hypot(pos.x - p.x, pos.y - p.y)
            if (dist <= bestDist) {
                bestDist = dist
                bestIdx = i
            }
        }
        return bestIdx
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(180.dp),
    ) {
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        val m = plotMetrics(size.width.toFloat(), size.height.toFloat())
                        val downPos = down.position
                        val curEvent = currentEvent
                        val isSecondary = curEvent.buttons.isSecondaryPressed
                        val isShift = curEvent.keyboardModifiers.isShiftPressed
                        val hitIdx = hitTest(downPos, points, m)
                        val nowMs = SystemClock.uptimeMillis()

                        // Right-click or Shift+click toggles C^0 `@` corner on interior points.
                        if (isSecondary || (isShift && hitIdx >= 0)) {
                            if (hitIdx > 0 && hitIdx < points.size - 1) {
                                val updated = points.toMutableList()
                                updated[hitIdx] = updated[hitIdx].copy(corner = !updated[hitIdx].corner)
                                points = updated
                                selectedIndex = hitIdx
                                dispatchCurve(updated, force = true)
                            }
                            down.consume()
                            return@awaitEachGesture
                        }

                        var activeIdx: Int
                        var canLongPressToggle = false

                        if (hitIdx >= 0) {
                            val isDoubleTap = lastTapIndex == hitIdx &&
                                (nowMs - lastTapMs) <= 320L &&
                                hypot(downPos.x - lastTapPos.x, downPos.y - lastTapPos.y) <= doubleTapDistPx
                            if (isDoubleTap && hitIdx > 0 && hitIdx < points.size - 1 && points.size > CurveMath.MIN_POINTS) {
                                lastTapMs = 0L
                                lastTapIndex = -1
                                val updated = points.toMutableList()
                                updated.removeAt(hitIdx)
                                points = updated
                                selectedIndex = -1
                                draggingIndex = -1
                                dispatchCurve(updated, force = true)
                                down.consume()
                                return@awaitEachGesture
                            }
                            lastTapMs = nowMs
                            lastTapPos = downPos
                            lastTapIndex = hitIdx
                            activeIdx = hitIdx
                            selectedIndex = hitIdx
                            draggingIndex = hitIdx
                            canLongPressToggle = (hitIdx > 0 && hitIdx < points.size - 1)
                        } else {
                            lastTapMs = 0L
                            lastTapIndex = -1
                            if (points.size >= CurveMath.MAX_POINTS) {
                                selectedIndex = -1
                                draggingIndex = -1
                                down.consume()
                                return@awaitEachGesture
                            }
                            val (rawNx, ny) = viewToNorm(downPos, m)
                            var insertIdx = points.size
                            for (i in points.indices) {
                                if (rawNx < points[i].x) {
                                    insertIdx = i
                                    break
                                }
                            }
                            val minX = if (insertIdx > 0) points[insertIdx - 1].x + CurveMath.MIN_X_GAP else 0.0
                            val maxX = if (insertIdx < points.size) points[insertIdx].x - CurveMath.MIN_X_GAP else 1.0
                            if (minX > maxX) {
                                activeIdx = (insertIdx - 1).coerceIn(0, points.size - 1)
                                selectedIndex = activeIdx
                                draggingIndex = activeIdx
                            } else {
                                val nx = rawNx.coerceIn(minX, maxX)
                                val updated = points.toMutableList()
                                updated.add(insertIdx, CurveControlPoint(nx, ny, false))
                                points = updated
                                activeIdx = insertIdx
                                selectedIndex = insertIdx
                                draggingIndex = insertIdx
                                dispatchCurve(updated, force = false)
                            }
                        }

                        down.consume()
                        val pressStartMs = SystemClock.uptimeMillis()
                        var movedPastSlop = false
                        var longPressToggled = false

                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id }
                                ?: event.changes.firstOrNull()
                                ?: break

                            if (!change.pressed) {
                                if (canLongPressToggle && !movedPastSlop && !longPressToggled &&
                                    (SystemClock.uptimeMillis() - pressStartMs) >= 450L &&
                                    activeIdx > 0 && activeIdx < points.size - 1
                                ) {
                                    val updated = points.toMutableList()
                                    updated[activeIdx] = updated[activeIdx].copy(corner = !updated[activeIdx].corner)
                                    points = updated
                                    longPressToggled = true
                                }
                                draggingIndex = -1
                                dispatchCurve(points, force = true)
                                change.consume()
                                break
                            }

                            val curPos = change.position
                            if (!movedPastSlop &&
                                hypot(curPos.x - downPos.x, curPos.y - downPos.y) > longPressMoveSlopPx
                            ) {
                                movedPastSlop = true
                            }

                            if (!movedPastSlop && canLongPressToggle && !longPressToggled &&
                                (SystemClock.uptimeMillis() - pressStartMs) >= 450L &&
                                activeIdx > 0 && activeIdx < points.size - 1
                            ) {
                                val updated = points.toMutableList()
                                updated[activeIdx] = updated[activeIdx].copy(corner = !updated[activeIdx].corner)
                                points = updated
                                longPressToggled = true
                                dispatchCurve(updated, force = true)
                                change.consume()
                                continue
                            }

                            if (movedPastSlop && activeIdx in points.indices) {
                                val (rawX, rawY) = viewToNorm(curPos, m)
                                var nextX = rawX
                                if (activeIdx == 0) {
                                    val maxX = max(0.0, points[1].x - CurveMath.MIN_X_GAP)
                                    nextX = rawX.coerceIn(0.0, maxX)
                                    if (nextX <= CurveMath.ENDPOINT_SNAP_EPS) nextX = 0.0
                                } else if (activeIdx == points.size - 1) {
                                    val minX = min(1.0, points[activeIdx - 1].x + CurveMath.MIN_X_GAP)
                                    nextX = rawX.coerceIn(minX, 1.0)
                                    if (nextX >= 1.0 - CurveMath.ENDPOINT_SNAP_EPS) nextX = 1.0
                                } else {
                                    val minX = points[activeIdx - 1].x + CurveMath.MIN_X_GAP
                                    val maxX = points[activeIdx + 1].x - CurveMath.MIN_X_GAP
                                    nextX = rawX.coerceIn(minX, maxX)
                                }
                                val updated = points.toMutableList()
                                updated[activeIdx] = updated[activeIdx].copy(
                                    x = CurveMath.clamp01(nextX),
                                    y = CurveMath.clamp01(rawY),
                                )
                                points = updated
                                dispatchCurve(updated, force = false)
                            }
                            change.consume()
                        }
                    }
                },
        ) {
            val dark = theme.dark
            val bgColor = if (dark) {
                val b = CurveMath.clamp01(props.darkBrightness)
                val knots = doubleArrayOf(0.0, 0.25, 0.50, 0.80, 1.0)
                val anchors = doubleArrayOf(24.0, 32.0, 42.0, 52.0, 62.0)
                val i0 = when {
                    b <= knots[1] -> 0
                    b <= knots[2] -> 1
                    b <= knots[3] -> 2
                    else -> 3
                }
                val t = CurveMath.clamp01((b - knots[i0]) / (knots[i0 + 1] - knots[i0]))
                val v = ((anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t) / 255.0).toFloat()
                Color(v, v, min(1f, v + 0.012f), 1f)
            } else {
                Color(0xFFF1F2F6)
            }

            // 1. Rounded recessed backdrop + border
            val cornerRad = CornerRadius(8f * d, 8f * d)
            drawRoundRect(
                color = bgColor,
                topLeft = Offset(0.5f * d, 0.5f * d),
                size = Size(max(1f, size.width - d), max(1f, size.height - d)),
                cornerRadius = cornerRad,
            )
            drawRoundRect(
                color = if (dark) Color.White.copy(alpha = 0.11f) else Color.Black.copy(alpha = 0.12f),
                topLeft = Offset(0.5f * d, 0.5f * d),
                size = Size(max(1f, size.width - d), max(1f, size.height - d)),
                cornerRadius = cornerRad,
                style = Stroke(width = d),
            )

            val m = plotMetrics(size.width, size.height)
            val pL = m[0]
            val pT = m[1]
            val pW = m[2]
            val pH = m[3]
            val pR = pL + pW
            val pB = pT + pH

            // 2. 4x4 fine grid lines & 0..1 plot boundary
            val gridBase = if (dark) Color.White else Color.Black
            for (step in 1..3) {
                val frac = step / 4f
                val alpha = if (dark) (if (step == 2) 0.16f else 0.08f) else (if (step == 2) 0.14f else 0.07f)
                val col = gridBase.copy(alpha = alpha)
                val gx = pL + frac * pW
                val gy = pT + frac * pH
                drawLine(col, Offset(gx, pT), Offset(gx, pB), strokeWidth = d)
                drawLine(col, Offset(pL, gy), Offset(pR, gy), strokeWidth = d)
            }
            drawRect(
                color = gridBase.copy(alpha = if (dark) 0.18f else 0.16f),
                topLeft = Offset(pL, pT),
                size = Size(pW, pH),
                style = Stroke(width = d),
            )

            // 3. Dashed diagonal y = x reference line
            drawLine(
                color = gridBase.copy(alpha = if (dark) 0.22f else 0.18f),
                start = Offset(pL, pB),
                end = Offset(pR, pT),
                strokeWidth = d,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f * d, 4f * d), 0f),
            )

            // 4. Natural cubic spline fill + anti-aliased stroke
            val samples = CurveMath.sampleCurve(points, 112)
            val accent = if (dark) Color(0xFF63B5FF) else Color(0xFF1C73EB)
            if (samples.size >= 2) {
                val curvePath = Path()
                val fillPath = Path()
                val firstX = pL + (samples[0].first * pW).toFloat()
                val firstY = pB - (samples[0].second * pH).toFloat()
                curvePath.moveTo(firstX, firstY)
                fillPath.moveTo(firstX, pB)
                fillPath.lineTo(firstX, firstY)
                for (i in 1 until samples.size) {
                    val sx = pL + (samples[i].first * pW).toFloat()
                    val sy = pB - (samples[i].second * pH).toFloat()
                    curvePath.lineTo(sx, sy)
                    fillPath.lineTo(sx, sy)
                }
                val lastX = pL + (samples.last().first * pW).toFloat()
                fillPath.lineTo(lastX, pB)
                fillPath.close()

                drawPath(
                    path = fillPath,
                    brush = Brush.verticalGradient(
                        colors = listOf(
                            accent.copy(alpha = if (dark) 0.24f else 0.18f),
                            accent.copy(alpha = 0.02f),
                        ),
                        startY = pT,
                        endY = pB,
                    ),
                )
                drawPath(
                    path = curvePath,
                    color = accent,
                    style = Stroke(
                        width = 2.2f * d,
                        cap = StrokeCap.Round,
                        join = StrokeJoin.Round,
                    ),
                )
            }

            // 5. Control point handles (circle for smooth, diamond for `@` corner)
            for (i in points.indices) {
                val cp = points[i]
                val center = normToView(cp, m)
                val active = (i == draggingIndex || i == selectedIndex)

                if (active) {
                    val haloColor = if (cp.corner) Color(0xFFFFA840) else accent
                    drawCircle(
                        color = haloColor.copy(alpha = 0.28f),
                        radius = (if (cp.corner) 10.5f else 10.0f) * d,
                        center = center,
                    )
                }

                if (cp.corner) {
                    val r = (if (active) 7.0f else 5.8f) * d
                    val diamond = Path().apply {
                        moveTo(center.x, center.y - r)
                        lineTo(center.x + r, center.y)
                        lineTo(center.x, center.y + r)
                        lineTo(center.x - r, center.y)
                        close()
                    }
                    drawPath(diamond, color = Color(0xFFFFA638))
                    drawPath(diamond, color = Color(0xD90D0D14), style = Stroke(width = 2.6f * d))
                    drawPath(diamond, color = Color(0xF5FFFFFF), style = Stroke(width = 1.3f * d))
                } else {
                    val r = (if (active) 6.0f else 4.8f) * d
                    val fillColor = when {
                        active -> accent
                        dark -> Color(0xFF242933)
                        else -> Color.White
                    }
                    drawCircle(color = fillColor, radius = r, center = center)
                    drawCircle(
                        color = Color(0xFF0D0D14).copy(alpha = if (dark) 0.82f else 0.32f),
                        radius = r,
                        center = center,
                        style = Stroke(width = 2.6f * d),
                    )
                    drawCircle(
                        color = if (dark) Color(0xF5F2F7FF) else accent,
                        radius = r,
                        center = center,
                        style = Stroke(width = 1.5f * d),
                    )
                }
            }
        }

        // 6. Lightweight corner coordinate readout visible only while dragging
        val activeDragPt = points.getOrNull(draggingIndex)
        if (activeDragPt != null) {
            val avoidTopLeft = activeDragPt.x < 0.42 && activeDragPt.y > 0.62
            val label = String.format(
                Locale.US,
                "%.2f, %.2f%s",
                activeDragPt.x,
                activeDragPt.y,
                if (activeDragPt.corner) " @" else "",
            )
            val badgeBg = if (theme.dark) Color(0xD614161E) else Color(0xE2FFFFFF)
            val badgeBorder = if (theme.dark) Color.White.copy(alpha = 0.16f) else Color.Black.copy(alpha = 0.12f)
            val badgeFg = if (theme.dark) Color(0xF5F2F4F8) else Color(0xEB181A1E)

            Box(
                modifier = Modifier
                    .align(if (avoidTopLeft) Alignment.BottomEnd else Alignment.TopStart)
                    .padding(18.dp)
                    .background(badgeBg, RoundedCornerShape(4.5.dp))
                    .border(0.75.dp, badgeBorder, RoundedCornerShape(4.5.dp))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            ) {
                BasicText(
                    text = label,
                    style = TextStyle(
                        color = badgeFg,
                        fontSize = 10.5.sp,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Medium,
                    ),
                    maxLines = 1,
                )
            }
        }
    }
}
