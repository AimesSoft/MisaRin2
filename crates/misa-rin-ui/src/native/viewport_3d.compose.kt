import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateRotation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinViewport3dBridge {
    external fun nativeViewport3dRevision(viewportIdUtf8: ByteArray): Long
    external fun nativeViewport3dMeta(viewportIdUtf8: ByteArray): LongArray
    external fun nativeViewport3dRgba(viewportIdUtf8: ByteArray): ByteArray
    external fun nativeViewport3dOrbit(viewportIdUtf8: ByteArray, dyawDeg: Double, dpitchDeg: Double): Int
    external fun nativeViewport3dPan(viewportIdUtf8: ByteArray, dxNorm: Double, dyNorm: Double): Int
    external fun nativeViewport3dRoll(viewportIdUtf8: ByteArray, drollDeg: Double): Int
    external fun nativeViewport3dZoom(viewportIdUtf8: ByteArray, factor: Double): Int
    external fun nativeViewport3dReset(viewportIdUtf8: ByteArray): Int
    external fun nativeViewport3dResize(viewportIdUtf8: ByteArray, width: Int, height: Int): Int
    external fun nativeViewport3dPointer(
        viewportIdUtf8: ByteArray,
        phase: Int,
        u: Double,
        v: Double,
        button: Int,
        modifiers: Int,
    ): Int
}

private const val ORBIT_YAW_DEG_PER_DP = 0.6
private const val ORBIT_PITCH_DEG_PER_DP = 0.5
private const val DOUBLE_TAP_TIMEOUT_MS = 320L

// Matches `RenderViewMode::SixView` 2x3 cell order in `bedrock_renderer.rs`:
// (0,0) 正面, (1,0) 底面, (0,1) 背面, (1,1) 左侧, (0,2) 顶面, (1,2) 右侧
private val SIX_VIEW_ROWS = arrayOf(
    arrayOf("正面", "底面"),
    arrayOf("背面", "左侧"),
    arrayOf("顶面", "右侧"),
)

private fun decodeRgbaBitmap(rgba: ByteArray, w: Int, h: Int): ImageBitmap? {
    val count = w * h
    if (w <= 0 || h <= 0 || rgba.size < count * 4) return null
    val pixels = IntArray(count)
    for (i in 0 until count) {
        val off = i * 4
        val r = rgba[off].toInt() and 0xFF
        val g = rgba[off + 1].toInt() and 0xFF
        val b = rgba[off + 2].toInt() and 0xFF
        val a = rgba[off + 3].toInt() and 0xFF
        pixels[i] = (a shl 24) or (r shl 16) or (g shl 8) or b
    }
    val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    bmp.setPixels(pixels, 0, w, 0, 0, w, h)
    return bmp.asImageBitmap()
}

private fun computeDrawSize(
    viewSize: IntSize,
    frameW: Int,
    frameH: Int,
): Pair<Double, Double> {
    val vw = viewSize.width.coerceAtLeast(1).toDouble()
    val vh = viewSize.height.coerceAtLeast(1).toDouble()
    return if (frameW > 0 && frameH > 0) {
        val fw = frameW.toDouble()
        val fh = frameH.toDouble()
        val scale = min(vw / fw, vh / fh)
        Pair((fw * scale).coerceAtLeast(1.0), (fh * scale).coerceAtLeast(1.0))
    } else {
        Pair(vw, vh)
    }
}

private fun computeNormalizedUV(
    pos: Offset,
    viewSize: IntSize,
    frameW: Int,
    frameH: Int,
): Pair<Double, Double> {
    val vw = viewSize.width.coerceAtLeast(1).toDouble()
    val vh = viewSize.height.coerceAtLeast(1).toDouble()
    val dx: Double
    val dy: Double
    val dw: Double
    val dh: Double
    if (frameW > 0 && frameH > 0) {
        val fw = frameW.toDouble()
        val fh = frameH.toDouble()
        val scale = min(vw / fw, vh / fh)
        dw = (fw * scale).coerceAtLeast(1.0)
        dh = (fh * scale).coerceAtLeast(1.0)
        dx = (vw - dw) * 0.5
        dy = (vh - dh) * 0.5
    } else {
        dx = 0.0
        dy = 0.0
        dw = vw
        dh = vh
    }
    val u = ((pos.x.toDouble() - dx) / dw).coerceIn(0.0, 1.0)
    val v = ((pos.y.toDouble() - dy) / dh).coerceIn(0.0, 1.0)
    return Pair(u, v)
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current.density.coerceAtLeast(1f)

    var cachedViewportId by remember { mutableStateOf("") }
    var fetchedRev by remember { mutableLongStateOf(0L) }
    var frameW by remember { mutableIntStateOf(0) }
    var frameH by remember { mutableIntStateOf(0) }
    var cachedImage by remember { mutableStateOf<ImageBitmap?>(null) }
    var surfaceSize by remember { mutableStateOf(IntSize.Zero) }
    var reportedW by remember { mutableIntStateOf(0) }
    var reportedH by remember { mutableIntStateOf(0) }

    val latestViewportId by rememberUpdatedState(props.viewportId)
    val latestSixView by rememberUpdatedState(props.sixView)
    val latestResetCamera by rememberUpdatedState(actions.resetCamera)

    fun reloadFrame(viewportId: String) {
        if (viewportId.isEmpty()) {
            frameW = 0
            frameH = 0
            cachedImage = null
            fetchedRev = 0L
            cachedViewportId = ""
            return
        }
        val idBytes = viewportId.toByteArray(Charsets.UTF_8)
        val meta = runCatching { MisaRinViewport3dBridge.nativeViewport3dMeta(idBytes) }.getOrNull()
        val w = meta?.getOrNull(0)?.toInt() ?: 0
        val h = meta?.getOrNull(1)?.toInt() ?: 0
        val rev = meta?.getOrNull(2) ?: 0L
        if (w > 0 && h > 0) {
            val rgba = runCatching {
                MisaRinViewport3dBridge.nativeViewport3dRgba(idBytes)
            }.getOrDefault(ByteArray(0))
            val img = decodeRgbaBitmap(rgba, w, h)
            if (img != null) {
                frameW = w
                frameH = h
                cachedImage = img
                fetchedRev = rev
            }
        } else {
            frameW = 0
            frameH = 0
            cachedImage = null
            fetchedRev = rev
        }
        cachedViewportId = viewportId
    }

    fun reportResize(viewportId: String, sz: IntSize, force: Boolean) {
        if (viewportId.isEmpty() || sz.width <= 0 || sz.height <= 0) return
        val rw = sz.width.coerceIn(64, 1600)
        val rh = sz.height.coerceIn(64, 1600)
        if (!force && rw == reportedW && rh == reportedH) return
        reportedW = rw
        reportedH = rh
        val idBytes = viewportId.toByteArray(Charsets.UTF_8)
        runCatching { MisaRinViewport3dBridge.nativeViewport3dResize(idBytes, rw, rh) }
    }

    LaunchedEffect(props.viewportId, props.revision) {
        val vpChanged = props.viewportId != cachedViewportId
        if (vpChanged && surfaceSize.width > 0 && surfaceSize.height > 0) {
            reportResize(props.viewportId, surfaceSize, force = true)
        }
        val curRev = if (props.viewportId.isNotEmpty()) {
            runCatching {
                MisaRinViewport3dBridge.nativeViewport3dRevision(
                    props.viewportId.toByteArray(Charsets.UTF_8),
                )
            }.getOrDefault(0L)
        } else {
            0L
        }
        if (vpChanged || curRev != fetchedRev || (curRev > 0L && cachedImage == null)) {
            reloadFrame(props.viewportId)
        }
    }

    // Lightweight 30Hz revision poller for async 3D render updates.
    LaunchedEffect(props.viewportId) {
        if (props.viewportId.isEmpty()) return@LaunchedEffect
        val idBytes = props.viewportId.toByteArray(Charsets.UTF_8)
        while (true) {
            delay(33L)
            val curRev = runCatching {
                MisaRinViewport3dBridge.nativeViewport3dRevision(idBytes)
            }.getOrDefault(0L)
            if (curRev != fetchedRev) {
                reloadFrame(latestViewportId)
            }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .clipToBounds()
            .onSizeChanged { newSize ->
                surfaceSize = newSize
                reportResize(latestViewportId, newSize, force = false)
            }
            .pointerInput(Unit) {
                var lastTapTimeMs = 0L
                var lastTapPos = Offset.Zero
                awaitEachGesture {
                    var downTimeMs = 0L
                    var downPos = Offset.Zero
                    var lastSinglePos = Offset.Zero
                    var hasSinglePos = false
                    var totalMovePx = 0f
                    var wasMultiTouch = false
                    var pointerCaptured = false
                    var lastPtrU = 0.5
                    var lastPtrV = 0.5
                    val tapSlopPx = 8f * density
                    val doubleTapSlopPx = 36f * density

                    while (true) {
                        val event = awaitPointerEvent()
                        val pressed = event.changes.filter { it.pressed }

                        if (pressed.isEmpty()) {
                            val vpId = latestViewportId
                            if (pointerCaptured) {
                                pointerCaptured = false
                                val upPos = event.changes.firstOrNull()?.position ?: lastSinglePos
                                val (u, v) = computeNormalizedUV(upPos, surfaceSize, frameW, frameH)
                                lastPtrU = u
                                lastPtrV = v
                                if (vpId.isNotEmpty()) {
                                    val handled = runCatching {
                                        MisaRinViewport3dBridge.nativeViewport3dPointer(
                                            vpId.toByteArray(Charsets.UTF_8),
                                            2,
                                            u,
                                            v,
                                            0,
                                            0,
                                        )
                                    }.getOrDefault(0)
                                    if (handled != 0) {
                                        reloadFrame(vpId)
                                    }
                                }
                                break
                            }
                            val now = System.currentTimeMillis()
                            if (!wasMultiTouch &&
                                totalMovePx <= tapSlopPx &&
                                downTimeMs > 0L &&
                                (now - downTimeMs) <= 300L
                            ) {
                                val dist = (downPos - lastTapPos).getDistance()
                                if (lastTapTimeMs > 0L &&
                                    (now - lastTapTimeMs) <= DOUBLE_TAP_TIMEOUT_MS &&
                                    dist <= doubleTapSlopPx
                                ) {
                                    lastTapTimeMs = 0L
                                    if (vpId.isNotEmpty()) {
                                        runCatching {
                                            MisaRinViewport3dBridge.nativeViewport3dReset(
                                                vpId.toByteArray(Charsets.UTF_8),
                                            )
                                        }
                                    }
                                    latestResetCamera()
                                } else {
                                    lastTapTimeMs = now
                                    lastTapPos = downPos
                                }
                            }
                            break
                        }

                        val vpId = latestViewportId
                        if (pressed.size >= 2) {
                            if (pointerCaptured) {
                                pointerCaptured = false
                                if (vpId.isNotEmpty()) {
                                    val handled = runCatching {
                                        MisaRinViewport3dBridge.nativeViewport3dPointer(
                                            vpId.toByteArray(Charsets.UTF_8),
                                            3,
                                            lastPtrU,
                                            lastPtrV,
                                            0,
                                            0,
                                        )
                                    }.getOrDefault(0)
                                    if (handled != 0) {
                                        reloadFrame(vpId)
                                    }
                                }
                            }
                            wasMultiTouch = true
                            hasSinglePos = false
                            val zoomDelta = event.calculateZoom().toDouble()
                            if (vpId.isNotEmpty() && zoomDelta.isFinite() && abs(zoomDelta - 1.0) > 1e-4) {
                                runCatching {
                                    MisaRinViewport3dBridge.nativeViewport3dZoom(
                                        vpId.toByteArray(Charsets.UTF_8),
                                        zoomDelta,
                                    )
                                }
                            }
                            val panDelta = event.calculatePan()
                            if (!latestSixView &&
                                vpId.isNotEmpty() &&
                                (abs(panDelta.x) > 1e-3f || abs(panDelta.y) > 1e-3f)
                            ) {
                                val (dw, dh) = computeDrawSize(surfaceSize, frameW, frameH)
                                runCatching {
                                    MisaRinViewport3dBridge.nativeViewport3dPan(
                                        vpId.toByteArray(Charsets.UTF_8),
                                        panDelta.x.toDouble() / dw,
                                        panDelta.y.toDouble() / dh,
                                    )
                                }
                            }
                            val rotDelta = event.calculateRotation().toDouble()
                            if (!latestSixView &&
                                vpId.isNotEmpty() &&
                                rotDelta.isFinite() &&
                                abs(rotDelta) > 1e-4
                            ) {
                                runCatching {
                                    MisaRinViewport3dBridge.nativeViewport3dRoll(
                                        vpId.toByteArray(Charsets.UTF_8),
                                        rotDelta,
                                    )
                                }
                            }
                            pressed.forEach { it.consume() }
                            continue
                        }

                        val p = pressed.first().position
                        if (!hasSinglePos) {
                            hasSinglePos = true
                            lastSinglePos = p
                            if (downTimeMs == 0L) {
                                downTimeMs = System.currentTimeMillis()
                                downPos = p
                                if (!wasMultiTouch && !latestSixView && vpId.isNotEmpty()) {
                                    val (u, v) = computeNormalizedUV(p, surfaceSize, frameW, frameH)
                                    val consumed = runCatching {
                                        MisaRinViewport3dBridge.nativeViewport3dPointer(
                                            vpId.toByteArray(Charsets.UTF_8),
                                            0,
                                            u,
                                            v,
                                            0,
                                            0,
                                        )
                                    }.getOrDefault(0) != 0
                                    if (consumed) {
                                        pointerCaptured = true
                                        lastPtrU = u
                                        lastPtrV = v
                                        reloadFrame(vpId)
                                    }
                                }
                            }
                            pressed.forEach { it.consume() }
                            continue
                        }

                        val delta = p - lastSinglePos
                        lastSinglePos = p
                        totalMovePx += delta.getDistance()

                        if (pointerCaptured) {
                            if (vpId.isNotEmpty()) {
                                val (u, v) = computeNormalizedUV(p, surfaceSize, frameW, frameH)
                                lastPtrU = u
                                lastPtrV = v
                                val handled = runCatching {
                                    MisaRinViewport3dBridge.nativeViewport3dPointer(
                                        vpId.toByteArray(Charsets.UTF_8),
                                        1,
                                        u,
                                        v,
                                        0,
                                        0,
                                    )
                                }.getOrDefault(0)
                                if (handled != 0) {
                                    reloadFrame(vpId)
                                }
                            }
                            pressed.forEach { it.consume() }
                            continue
                        }

                        if (!wasMultiTouch &&
                            !latestSixView &&
                            vpId.isNotEmpty() &&
                            totalMovePx > 2f * density &&
                            (abs(delta.x) > 1e-3f || abs(delta.y) > 1e-3f)
                        ) {
                            val dyaw = (delta.x / density).toDouble() * ORBIT_YAW_DEG_PER_DP
                            val dpitch = (delta.y / density).toDouble() * ORBIT_PITCH_DEG_PER_DP
                            runCatching {
                                MisaRinViewport3dBridge.nativeViewport3dOrbit(
                                    vpId.toByteArray(Charsets.UTF_8),
                                    dyaw,
                                    dpitch,
                                )
                            }
                        }
                        pressed.forEach { it.consume() }
                    }
                }
            },
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val bgColor = if (theme.dark) Color(0xFF1C1D22) else Color(0xFFE8EAEE)
            drawRect(color = bgColor, size = size)

            val img = cachedImage
            if (img != null && frameW > 0 && frameH > 0 && size.width > 1f && size.height > 1f) {
                val fw = frameW.toFloat()
                val fh = frameH.toFloat()
                val scale = min(size.width / fw, size.height / fh)
                val dw = fw * scale
                val dh = fh * scale
                val dx = (size.width - dw) * 0.5f
                val dy = (size.height - dh) * 0.5f

                val clipL = maxOf(0f, dx)
                val clipT = maxOf(0f, dy)
                val clipR = minOf(size.width, dx + dw)
                val clipB = minOf(size.height, dy + dh)

                if (clipR > clipL && clipB > clipT) {
                    clipRect(left = clipL, top = clipT, right = clipR, bottom = clipB) {
                        val tile = 8f * density
                        val cA = if (theme.dark) Color(0xFF2A2A2E) else Color(0xFFDADCE0)
                        val cB = if (theme.dark) Color(0xFF222226) else Color(0xFFECEEF2)
                        drawRect(
                            color = cB,
                            topLeft = Offset(clipL, clipT),
                            size = Size(clipR - clipL, clipB - clipT),
                        )
                        val col0 = floor(clipL / tile).toInt()
                        val col1 = ceil(clipR / tile).toInt()
                        val row0 = floor(clipT / tile).toInt()
                        val row1 = ceil(clipB / tile).toInt()
                        for (r in row0 until row1) {
                            for (c in col0 until col1) {
                                if (((r + c) and 1) == 0) {
                                    drawRect(
                                        color = cA,
                                        topLeft = Offset(c * tile, r * tile),
                                        size = Size(tile, tile),
                                    )
                                }
                            }
                        }

                        drawImage(
                            image = img,
                            dstOffset = IntOffset(dx.roundToInt(), dy.roundToInt()),
                            dstSize = IntSize(
                                dw.roundToInt().coerceAtLeast(1),
                                dh.roundToInt().coerceAtLeast(1),
                            ),
                            filterQuality = FilterQuality.None,
                        )
                    }
                }
            }
        }

        if (props.sixView) {
            Column(modifier = Modifier.fillMaxSize()) {
                for (rowLabels in SIX_VIEW_ROWS) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .weight(1f),
                    ) {
                        for (label in rowLabels) {
                            Box(
                                modifier = Modifier
                                    .fillMaxHeight()
                                    .weight(1f)
                                    .padding(6.dp),
                                contentAlignment = Alignment.TopStart,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .background(
                                            color = Color(0xA8101218),
                                            shape = RoundedCornerShape(4.dp),
                                        )
                                        .padding(horizontal = 6.dp, vertical = 2.dp),
                                ) {
                                    BasicText(
                                        text = label,
                                        style = TextStyle(
                                            color = Color(0xF0F5F7FC),
                                            fontSize = 10.sp,
                                            fontWeight = FontWeight.SemiBold,
                                        ),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
