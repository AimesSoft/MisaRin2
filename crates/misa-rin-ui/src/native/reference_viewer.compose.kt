import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinReferenceViewerBridge {
    external fun nativeRefRevision(): Long
    external fun nativeRefMeta(cardIdUtf8: ByteArray): LongArray
    external fun nativeRefRgba(cardIdUtf8: ByteArray): ByteArray
    external fun nativeRefViewUpdate(cardIdUtf8: ByteArray, zoom: Double, panX: Double, panY: Double): Int
    external fun nativeRefEyedrop(cardIdUtf8: ByteArray, u: Double, v: Double, commit: Int): Int
}

private const val REF_MIN_ZOOM = 0.35
private const val REF_MAX_ZOOM = 8.0

private data class RefDrawRect(
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float,
    val effScale: Float,
)

private fun computeDrawRect(
    viewW: Float,
    viewH: Float,
    srcW: Int,
    srcH: Int,
    zoom: Double,
    panX: Double,
    panY: Double,
    density: Float,
): RefDrawRect? {
    if (srcW <= 0 || srcH <= 0 || viewW <= 1f || viewH <= 1f) return null
    val iw = srcW.toFloat()
    val ih = srcH.toFloat()
    val baseScale = min(viewW / iw, viewH / ih)
    val effScale = (baseScale * zoom).toFloat()
    val dw = iw * effScale
    val dh = ih * effScale
    if (dw <= 0.5f || dh <= 0.5f) return null
    val dx = (viewW - dw) * 0.5f + (panX * density).toFloat()
    val dy = (viewH - dh) * 0.5f + (panY * density).toFloat()
    return RefDrawRect(dx, dy, dw, dh, effScale)
}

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

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current.density.coerceAtLeast(1f)

    var cachedCardId by remember { mutableStateOf("") }
    var fetchedBridgeRev by remember { mutableLongStateOf(0L) }
    var lastPropRev by remember { mutableLongStateOf(-1L) }
    var srcW by remember { mutableIntStateOf(0) }
    var srcH by remember { mutableIntStateOf(0) }
    var srcRgba by remember { mutableStateOf(ByteArray(0)) }
    var cachedImage by remember { mutableStateOf<ImageBitmap?>(null) }

    var zoom by remember { mutableDoubleStateOf(1.0) }
    var panX by remember { mutableDoubleStateOf(0.0) }
    var panY by remember { mutableDoubleStateOf(0.0) }

    var interacting by remember { mutableStateOf(false) }
    var hoverActive by remember { mutableStateOf(false) }
    var hoverPos by remember { mutableStateOf(Offset.Zero) }
    var sampledArgb by remember { mutableIntStateOf(0) }
    var hasSampled by remember { mutableStateOf(false) }

    val latestEyedropper by rememberUpdatedState(props.eyedropperActive)
    val latestCardId by rememberUpdatedState(props.cardId)

    fun reloadFromBridge(cardId: String, curBridgeRev: Long) {
        val idBytes = cardId.toByteArray(Charsets.UTF_8)
        val meta = runCatching { MisaRinReferenceViewerBridge.nativeRefMeta(idBytes) }.getOrNull()
        val w = meta?.getOrNull(0)?.toInt() ?: 0
        val h = meta?.getOrNull(1)?.toInt() ?: 0
        val rev = meta?.getOrNull(2) ?: curBridgeRev
        if (w > 0 && h > 0) {
            val rgba = runCatching { MisaRinReferenceViewerBridge.nativeRefRgba(idBytes) }.getOrDefault(ByteArray(0))
            val img = decodeRgbaBitmap(rgba, w, h)
            srcW = w
            srcH = h
            srcRgba = rgba
            cachedImage = img
            fetchedBridgeRev = rev
        } else {
            srcW = 0
            srcH = 0
            srcRgba = ByteArray(0)
            cachedImage = null
            fetchedBridgeRev = rev
        }
        cachedCardId = cardId
    }

    LaunchedEffect(props.cardId, props.revision, props.zoom, props.panX, props.panY, props.imgWidth, props.imgHeight) {
        val cardChanged = props.cardId != cachedCardId
        val propRevChanged = props.revision != lastPropRev
        val curBridgeRev = runCatching { MisaRinReferenceViewerBridge.nativeRefRevision() }.getOrDefault(0L)

        if (cardChanged || curBridgeRev != fetchedBridgeRev || cachedImage == null) {
            reloadFromBridge(props.cardId, curBridgeRev)
        }

        if (!interacting && (cardChanged || propRevChanged)) {
            zoom = props.zoom.coerceIn(REF_MIN_ZOOM, REF_MAX_ZOOM)
            panX = props.panX
            panY = props.panY
            lastPropRev = props.revision
        } else if (propRevChanged) {
            lastPropRev = props.revision
        }
    }

    // Lightweight 30Hz bridge revision listener for live canvas-linked reference updates.
    LaunchedEffect(props.cardId) {
        if (props.cardId.isEmpty()) return@LaunchedEffect
        while (true) {
            delay(33L)
            val curBridgeRev = runCatching { MisaRinReferenceViewerBridge.nativeRefRevision() }.getOrDefault(0L)
            if (curBridgeRev != fetchedBridgeRev) {
                reloadFromBridge(latestCardId, curBridgeRev)
            }
        }
    }

    fun syncView() {
        val idBytes = latestCardId.toByteArray(Charsets.UTF_8)
        runCatching {
            MisaRinReferenceViewerBridge.nativeRefViewUpdate(idBytes, zoom, panX, panY)
        }
    }

    fun sampleAt(pos: Offset, viewW: Float, viewH: Float, commit: Boolean, clampToImg: Boolean): Boolean {
        val dr = computeDrawRect(viewW, viewH, srcW, srcH, zoom, panX, panY, density) ?: return false
        val u = ((pos.x - dr.x) / dr.w).toDouble()
        val v = ((pos.y - dr.y) / dr.h).toDouble()
        if (!clampToImg && (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0)) return false
        val cu = u.coerceIn(0.0, 1.0)
        val cv = v.coerceIn(0.0, 1.0)
        val idBytes = latestCardId.toByteArray(Charsets.UTF_8)
        val argb = runCatching {
            MisaRinReferenceViewerBridge.nativeRefEyedrop(idBytes, cu, cv, if (commit) 1 else 0)
        }.getOrDefault(0)
        if (argb != 0) {
            sampledArgb = argb
            hasSampled = true
            return true
        }
        return false
    }

    Canvas(
        modifier = Modifier
            .fillMaxSize()
            .clipToBounds()
            .pointerInput(Unit) {
                awaitEachGesture {
                    var inEyedrop = false
                    var lastPos = Offset.Zero
                    while (true) {
                        val event = awaitPointerEvent()
                        val pressed = event.changes.filter { it.pressed }
                        val viewW = size.width.toFloat()
                        val viewH = size.height.toFloat()

                        if (pressed.isEmpty()) {
                            if (inEyedrop) {
                                sampleAt(lastPos, viewW, viewH, commit = true, clampToImg = true)
                            } else if (interacting) {
                                syncView()
                            }
                            interacting = false
                            hoverActive = false
                            break
                        }

                        if (latestEyedropper || inEyedrop) {
                            val p = pressed.first().position
                            lastPos = p
                            hoverActive = true
                            hoverPos = p
                            if (!inEyedrop) {
                                if (sampleAt(p, viewW, viewH, commit = false, clampToImg = false)) {
                                    inEyedrop = true
                                    interacting = true
                                }
                            } else {
                                sampleAt(p, viewW, viewH, commit = false, clampToImg = true)
                            }
                            pressed.forEach { it.consume() }
                            continue
                        }

                        interacting = true
                        val zoomDelta = event.calculateZoom().toDouble()
                        val panDelta = event.calculatePan()
                        if (abs(zoomDelta - 1.0) > 1e-4) {
                            val centroid = event.calculateCentroid(useCurrent = true)
                            val oldZoom = zoom
                            val newZoom = (oldZoom * zoomDelta).coerceIn(REF_MIN_ZOOM, REF_MAX_ZOOM)
                            if (abs(newZoom - oldZoom) > 1e-6) {
                                val ratio = newZoom / oldZoom
                                val cx = (viewW * 0.5f) / density
                                val cy = (viewH * 0.5f) / density
                                val mx = centroid.x / density
                                val my = centroid.y / density
                                panX = (mx - cx) - ((mx - cx) - panX) * ratio
                                panY = (my - cy) - ((my - cy) - panY) * ratio
                                zoom = newZoom
                            }
                        }
                        if (panDelta != Offset.Zero) {
                            panX += (panDelta.x / density).toDouble()
                            panY += (panDelta.y / density).toDouble()
                        }
                        syncView()
                        pressed.forEach { it.consume() }
                    }
                }
            },
    ) {
        val db = if (props.darkBrightness.isFinite()) props.darkBrightness.coerceIn(0.0, 1.0) else 0.50
        val darkGray = (20.0 + db * 40.0).roundToInt().coerceIn(0, 255)
        val bgColor = if (theme.dark) Color(darkGray, darkGray, darkGray, 255) else Color(0xFFEAEAEA)
        drawRect(color = bgColor, size = size)

        val dr = computeDrawRect(size.width, size.height, srcW, srcH, zoom, panX, panY, density)
        val img = cachedImage
        if (dr != null && img != null) {
            val clipL = maxOf(0f, dr.x)
            val clipT = maxOf(0f, dr.y)
            val clipR = minOf(size.width, dr.x + dr.w)
            val clipB = minOf(size.height, dr.y + dr.h)
            if (clipR > clipL && clipB > clipT) {
                clipRect(
                    left = clipL,
                    top = clipT,
                    right = clipR,
                    bottom = clipB,
                ) {
                    val tile = 8f * density
                    val cA = if (theme.dark) Color(0xFF303030) else Color(0xFFD8D8D8)
                    val cB = if (theme.dark) Color(0xFF262626) else Color(0xFFECECEC)
                    drawRect(color = cB, topLeft = Offset(clipL, clipT), size = Size(clipR - clipL, clipB - clipT))
                    val col0 = floor(clipL / tile).toInt()
                    val col1 = ceil(clipR / tile).toInt()
                    val row0 = floor(clipT / tile).toInt()
                    val row1 = ceil(clipB / tile).toInt()
                    for (r in row0 until row1) {
                        for (c in col0 until col1) {
                            if (((r + c) and 1) == 0) {
                                drawRect(color = cA, topLeft = Offset(c * tile, r * tile), size = Size(tile, tile))
                            }
                        }
                    }

                    drawImage(
                        image = img,
                        dstOffset = IntOffset(dr.x.roundToInt(), dr.y.roundToInt()),
                        dstSize = IntSize(dr.w.roundToInt().coerceAtLeast(1), dr.h.roundToInt().coerceAtLeast(1)),
                        filterQuality = FilterQuality.None,
                    )
                }

                drawRect(
                    color = Color.White.copy(alpha = if (theme.dark) 0.10f else 0.18f),
                    topLeft = Offset(dr.x, dr.y),
                    size = Size(dr.w, dr.h),
                    style = Stroke(width = density),
                )
            }
        }

        if (hoverActive && latestEyedropper && srcW > 0 && srcH > 0) {
            val x = hoverPos.x
            val y = hoverPos.y
            val arm = 9f * density
            if (hasSampled && sampledArgb != 0) {
                val ringR = 17f * density
                drawCircle(
                    color = Color(0xE00A0A0F),
                    radius = ringR,
                    center = Offset(x, y),
                    style = Stroke(width = 8f * density),
                )
                drawCircle(
                    color = Color(sampledArgb),
                    radius = ringR,
                    center = Offset(x, y),
                    style = Stroke(width = 5f * density),
                )
                drawCircle(
                    color = Color(0xEBFFFFFF),
                    radius = 14.5f * density,
                    center = Offset(x, y),
                    style = Stroke(width = 1.2f * density),
                )
            }
            drawLine(Color(0xE00A0A0F), Offset(x - arm, y), Offset(x + arm, y), strokeWidth = 3f * density)
            drawLine(Color(0xE00A0A0F), Offset(x, y - arm), Offset(x, y + arm), strokeWidth = 3f * density)
            drawLine(Color(0xF5FFFFFF), Offset(x - arm, y), Offset(x + arm, y), strokeWidth = 1.2f * density)
            drawLine(Color(0xF5FFFFFF), Offset(x, y - arm), Offset(x, y + arm), strokeWidth = 1.2f * density)
        }
    }
}
