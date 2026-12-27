import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinColorWheelBridge {
    external fun nativeSetHsv(h: Double, s: Double, v: Double): Int
}

private enum class WheelDragMode {
    NONE,
    HUE_RING,
    SV_SQUARE,
}

private fun hsvToColor(hDeg: Double, s: Double, v: Double): Color {
    var h = hDeg % 360.0
    if (h < 0.0) h += 360.0
    val sc = s.coerceIn(0.0, 1.0)
    val vc = v.coerceIn(0.0, 1.0)
    val c = vc * sc
    val x = c * (1.0 - abs((h / 60.0) % 2.0 - 1.0))
    val m = vc - c
    val (r1, g1, b1) = when {
        h < 60.0 -> Triple(c, x, 0.0)
        h < 120.0 -> Triple(x, c, 0.0)
        h < 180.0 -> Triple(0.0, c, x)
        h < 240.0 -> Triple(0.0, x, c)
        h < 300.0 -> Triple(x, 0.0, c)
        else -> Triple(c, 0.0, x)
    }
    return Color(
        red = (r1 + m).toFloat().coerceIn(0f, 1f),
        green = (g1 + m).toFloat().coerceIn(0f, 1f),
        blue = (b1 + m).toFloat().coerceIn(0f, 1f),
        alpha = 1f,
    )
}

private fun buildRainbowRingBitmap(outerPx: Int, innerPx: Int): ImageBitmap {
    val safeOut = max(16, outerPx)
    val safeIn = max(8, min(safeOut - 4, innerPx))
    val side = (safeOut + 2) * 2
    val pixels = IntArray(side * side)
    val center = side * 0.5
    val rOut = safeOut.toDouble()
    val rIn = safeIn.toDouble()

    for (y in 0 until side) {
        val dy = (y + 0.5) - center
        for (x in 0 until side) {
            val dx = (x + 0.5) - center
            val dist = hypot(dx, dy)
            if (dist < rIn - 1.5 || dist > rOut + 1.5) continue
            val outerCov = (rOut + 0.5 - dist).coerceIn(0.0, 1.0)
            val innerCov = (dist - (rIn - 0.5)).coerceIn(0.0, 1.0)
            val a = outerCov * innerCov
            if (a <= 0.0) continue

            var deg = atan2(dy, dx) * 180.0 / PI
            if (deg < 0.0) deg += 360.0
            val col = hsvToColor(deg, 1.0, 1.0)
            val ai = (a * 255.0).roundToInt().coerceIn(0, 255)
            val ri = (col.red * 255f).roundToInt().coerceIn(0, 255)
            val gi = (col.green * 255f).roundToInt().coerceIn(0, 255)
            val bi = (col.blue * 255f).roundToInt().coerceIn(0, 255)
            pixels[y * side + x] = (ai shl 24) or (ri shl 16) or (gi shl 8) or bi
        }
    }
    val bmp = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
    bmp.setPixels(pixels, 0, side, 0, 0, side, side)
    return bmp.asImageBitmap()
}

private data class WheelGeometry(
    val d: Float,
    val cx: Float,
    val cy: Float,
    val outerR: Float,
    val innerR: Float,
    val ringW: Float,
    val svLeft: Float,
    val svTop: Float,
    val svSide: Float,
)

private fun computeWheelGeometry(
    width: Float,
    height: Float,
    density: Float,
    maxDiamPx: Float,
    padPx: Float,
    ringTargetPx: Float,
    gapPx: Float,
): WheelGeometry {
    val d = density.coerceAtLeast(1f)
    val minSide = min(width, height)
    val diam = max(84f * d, min(maxDiamPx, minSide - padPx))
    val outerR = diam * 0.5f
    val ringW = max(12f * d, min(ringTargetPx, diam * (18f / 168f)))
    val innerR = max(24f * d, outerR - ringW)
    val cx = width * 0.5f
    val cy = height * 0.5f
    val halfSv = floor(max(16f * d, innerR - gapPx) * 0.70710678f)
    return WheelGeometry(
        d = d,
        cx = cx,
        cy = cy,
        outerR = outerR,
        innerR = innerR,
        ringW = ringW,
        svLeft = cx - halfSv,
        svTop = cy - halfSv,
        svSide = halfSv * 2f,
    )
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current
    val maxDiamPx = with(density) { 168.dp.toPx() }
    val padPx = with(density) { 12.dp.toPx() }
    val ringTargetPx = with(density) { 18.dp.toPx() }
    val gapPx = with(density) { 5.dp.toPx() }

    var hue by remember { mutableDoubleStateOf(props.hue) }
    var sat by remember { mutableDoubleStateOf(props.saturation.coerceIn(0.0, 1.0)) }
    var value by remember { mutableDoubleStateOf(props.value.coerceIn(0.0, 1.0)) }
    var dragMode by remember { mutableStateOf(WheelDragMode.NONE) }
    var ringCache by remember { mutableStateOf<Triple<Int, Int, ImageBitmap>?>(null) }

    val latestActions by rememberUpdatedState(actions)

    LaunchedEffect(props.hue, props.saturation, props.value, props.primaryRgb, props.secondaryRgb) {
        if (dragMode == WheelDragMode.NONE) {
            hue = props.hue
            sat = props.saturation.coerceIn(0.0, 1.0)
            value = props.value.coerceIn(0.0, 1.0)
        }
    }

    fun dispatchHsv(h: Double, s: Double, v: Double) {
        val ok = runCatching { MisaRinColorWheelBridge.nativeSetHsv(h, s, v) }.isSuccess
        if (!ok) {
            latestActions.setHueNum(h)
        }
    }

    Canvas(
        modifier = Modifier
            .fillMaxWidth()
            .height(184.dp)
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val pointerId = down.id
                    val g = computeWheelGeometry(
                        width = size.width.toFloat(),
                        height = size.height.toFloat(),
                        density = density.density,
                        maxDiamPx = maxDiamPx,
                        padPx = padPx,
                        ringTargetPx = ringTargetPx,
                        gapPx = gapPx,
                    )
                    val cx = g.cx
                    val cy = g.cy
                    val outerR = g.outerR
                    val innerR = g.innerR
                    val svLeft = g.svLeft
                    val svTop = g.svTop
                    val svSide = g.svSide

                    val startPos = down.position
                    val margin = 6f * g.d
                    dragMode = if (startPos.x >= svLeft - margin && startPos.x <= svLeft + svSide + margin &&
                        startPos.y >= svTop - margin && startPos.y <= svTop + svSide + margin
                    ) {
                        WheelDragMode.SV_SQUARE
                    } else {
                        val dist = hypot(startPos.x - cx, startPos.y - cy)
                        if (dist >= innerR - margin && dist <= outerR + margin * 1.5f) {
                            WheelDragMode.HUE_RING
                        } else {
                            WheelDragMode.NONE
                        }
                    }

                    fun applyAt(pos: Offset) {
                        when (dragMode) {
                            WheelDragMode.HUE_RING -> {
                                var deg = atan2((pos.y - cy).toDouble(), (pos.x - cx).toDouble()) * 180.0 / PI
                                if (deg < 0.0) deg += 360.0
                                hue = deg
                                dispatchHsv(hue, sat, value)
                            }
                            WheelDragMode.SV_SQUARE -> {
                                sat = ((pos.x - svLeft) / max(1f, svSide)).toDouble().coerceIn(0.0, 1.0)
                                value = 1.0 - ((pos.y - svTop) / max(1f, svSide)).toDouble().coerceIn(0.0, 1.0)
                                dispatchHsv(hue, sat, value)
                            }
                            WheelDragMode.NONE -> Unit
                        }
                    }

                    // Consume press inside the color wheel bounds immediately so an ancestor
                    // vertical ScrollView never steals touch color picking.
                    down.consume()
                    applyAt(startPos)

                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == pointerId } ?: break
                        if (!change.pressed) {
                            change.consume()
                            dragMode = WheelDragMode.NONE
                            break
                        }
                        applyAt(change.position)
                        change.consume()
                    }
                    dragMode = WheelDragMode.NONE
                }
            },
    ) {
        val darkRaisedGray = run {
            val b = if (props.darkBrightness.isFinite()) props.darkBrightness.coerceIn(0.0, 1.0) else 0.50
            val knots = doubleArrayOf(0.0, 0.25, 0.50, 0.80, 1.0)
            val anchors = intArrayOf(0x22, 0x2E, 0x3A, 0x47, 0x50)
            val i0 = when {
                b <= knots[1] -> 0
                b <= knots[2] -> 1
                b <= knots[3] -> 2
                else -> 3
            }
            val i1 = i0 + 1
            val t = ((b - knots[i0]) / (knots[i1] - knots[i0])).coerceIn(0.0, 1.0)
            (anchors[i0] + (anchors[i1] - anchors[i0]) * t).roundToInt().coerceIn(0, 255)
        }
        val bg = if (theme.dark) {
            Color((0xFF shl 24) or (darkRaisedGray shl 16) or (darkRaisedGray shl 8) or darkRaisedGray)
        } else {
            Color(0xFFF4F4F6)
        }
        drawRect(color = bg, size = size)

        val g = computeWheelGeometry(
            width = size.width,
            height = size.height,
            density = density.density,
            maxDiamPx = maxDiamPx,
            padPx = padPx,
            ringTargetPx = ringTargetPx,
            gapPx = gapPx,
        )
        val d = g.d
        val outerR = g.outerR
        val ringW = g.ringW
        val innerR = g.innerR
        val cx = g.cx
        val cy = g.cy
        val svLeft = g.svLeft
        val svTop = g.svTop
        val svSide = g.svSide

        // 1. Cached anti-aliased 360° rainbow HSV Hue ring
        val outI = outerR.roundToInt()
        val inI = innerR.roundToInt()
        val ringImg = ringCache?.takeIf { it.first == outI && it.second == inI }?.third
            ?: buildRainbowRingBitmap(outI, inI).also { ringCache = Triple(outI, inI, it) }

        val topLeftX = (cx - ringImg.width * 0.5f).roundToInt()
        val topLeftY = (cy - ringImg.height * 0.5f).roundToInt()
        drawImage(
            image = ringImg,
            dstOffset = IntOffset(topLeftX, topLeftY),
            dstSize = IntSize(ringImg.width, ringImg.height),
        )

        drawCircle(
            color = Color.White.copy(alpha = if (theme.dark) 0.08f else 0.14f),
            radius = outerR,
            center = Offset(cx, cy),
            style = Stroke(width = d),
        )
        drawCircle(
            color = Color.Black.copy(alpha = if (theme.dark) 0.45f else 0.18f),
            radius = innerR,
            center = Offset(cx, cy),
            style = Stroke(width = d),
        )

        // 2. Inscribed SV square (White -> Pure Hue horizontally, Transparent -> Black vertically)
        val pureHue = hsvToColor(hue, 1.0, 1.0)
        drawRect(
            brush = Brush.horizontalGradient(
                colors = listOf(Color.White, pureHue),
                startX = svLeft,
                endX = svLeft + svSide,
            ),
            topLeft = Offset(svLeft, svTop),
            size = Size(svSide, svSide),
        )
        drawRect(
            brush = Brush.verticalGradient(
                colors = listOf(Color.Transparent, Color.Black),
                startY = svTop,
                endY = svTop + svSide,
            ),
            topLeft = Offset(svLeft, svTop),
            size = Size(svSide, svSide),
        )
        drawRect(
            color = Color.White.copy(alpha = if (theme.dark) 0.16f else 0.24f),
            topLeft = Offset(svLeft, svTop),
            size = Size(svSide, svSide),
            style = Stroke(width = d),
        )

        // 3. Outer Hue ring dual-stroked circular cursor
        val hueRad = hue * PI / 180.0
        val rMid = (innerR + outerR) * 0.5f
        val hueCenter = Offset(
            x = cx + (cos(hueRad) * rMid).toFloat(),
            y = cy + (sin(hueRad) * rMid).toFloat(),
        )
        val hueCursorR = max(5.5f * d, ringW * 0.42f)
        drawCircle(color = pureHue, radius = hueCursorR, center = hueCenter)
        drawCircle(
            color = Color(0xD90D0D12),
            radius = hueCursorR,
            center = hueCenter,
            style = Stroke(width = 3.2f * d),
        )
        drawCircle(
            color = Color(0xFAFFFFFF),
            radius = hueCursorR,
            center = hueCenter,
            style = Stroke(width = 1.6f * d),
        )

        // 4. Central SV square dual-stroked circular cursor
        val svCenter = Offset(
            x = svLeft + (sat * svSide).toFloat(),
            y = svTop + ((1.0 - value) * svSide).toFloat(),
        )
        val currentCol = hsvToColor(hue, sat, value)
        val svCursorR = 5.5f * d
        drawCircle(color = currentCol, radius = svCursorR, center = svCenter)
        drawCircle(
            color = Color(0xD90D0D12),
            radius = svCursorR,
            center = svCenter,
            style = Stroke(width = 3.2f * d),
        )
        drawCircle(
            color = Color(0xFAFFFFFF),
            radius = svCursorR,
            center = svCenter,
            style = Stroke(width = 1.6f * d),
        )
    }
}
