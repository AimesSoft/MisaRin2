import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// In-process JNI bridge backed by `misa-rin-core` inside `libbern_app.so`.
internal object MisaRinPixelImageBridge {
    external fun nativePixelImageMeta(urlUtf8: ByteArray): LongArray
    external fun nativePixelImageRgba(urlUtf8: ByteArray): ByteArray
}

private const val MAX_PHYSICAL_DIM = 1024
private const val MAX_SOURCE_DIM = 16384

private class BoxSpans(dstLen: Int) {
    val start = IntArray(dstLen)
    val end = IntArray(dstLen)
    val wFirst = LongArray(dstLen)
    val wLast = LongArray(dstLen)
}

private fun buildBoxSpans(srcLen: Int, dstLen: Int): BoxSpans {
    val spans = BoxSpans(dstLen)
    val sw = srcLen.toLong()
    val dw = dstLen.toLong()
    for (d in 0 until dstLen) {
        val p0 = d.toLong() * sw
        val p1 = (d + 1).toLong() * sw
        val s = (p0 / dw).toInt()
        val e = ((p1 - 1L) / dw).toInt()
        spans.start[d] = s
        spans.end[d] = e
        if (s == e) {
            spans.wFirst[d] = p1 - p0
            spans.wLast[d] = 0L
        } else {
            spans.wFirst[d] = (s.toLong() + 1L) * dw - p0
            spans.wLast[d] = p1 - e.toLong() * dw
        }
    }
    return spans
}

private class PixelImageCache {
    var lastSrc: String = ""
    var srcW: Int = 0
    var srcH: Int = 0
    var srcRgba: ByteArray? = null
    var srcGen: Long = 0L

    var renderedW: Int = 0
    var renderedH: Int = 0
    var renderedScale: Float = 0f
    var renderedChecker: Boolean = false
    var renderedCheckerCell: Long = -1L
    var renderedGen: Long = 0L
    var cachedBitmap: ImageBitmap? = null

    fun loadSourceIfNeeded(nextSrc: String) {
        if (nextSrc == lastSrc) return
        lastSrc = nextSrc
        srcW = 0
        srcH = 0
        srcRgba = null
        cachedBitmap = null
        srcGen += 1L

        if (nextSrc.isEmpty()) return

        val urlBytes = nextSrc.toByteArray(Charsets.UTF_8)
        val meta = runCatching { MisaRinPixelImageBridge.nativePixelImageMeta(urlBytes) }.getOrNull()
        val w = meta?.getOrNull(0)?.toInt() ?: 0
        val h = meta?.getOrNull(1)?.toInt() ?: 0
        if (w <= 0 || h <= 0 || w > MAX_SOURCE_DIM || h > MAX_SOURCE_DIM) return

        val rgba = runCatching { MisaRinPixelImageBridge.nativePixelImageRgba(urlBytes) }.getOrNull()
        val expected = w.toLong() * h.toLong() * 4L
        if (rgba != null && rgba.size.toLong() >= expected) {
            srcW = w
            srcH = h
            srcRgba = rgba
        }
    }

    fun ensureBitmap(
        physW: Int,
        physH: Int,
        scale: Float,
        checker: Boolean,
        checkerCell: Long,
    ): ImageBitmap? {
        val rgba = srcRgba
        if (rgba == null || srcW <= 0 || srcH <= 0 || rgba.size < srcW * srcH * 4) {
            cachedBitmap = null
            return null
        }

        val existing = cachedBitmap
        if (existing != null &&
            renderedW == physW &&
            renderedH == physH &&
            renderedGen == srcGen &&
            abs(renderedScale - scale) <= 1e-4f &&
            renderedChecker == checker &&
            renderedCheckerCell == checkerCell
        ) {
            return existing
        }

        val fitScale = min(physW.toDouble() / srcW.toDouble(), physH.toDouble() / srcH.toDouble())
        val dstW = (srcW.toDouble() * fitScale).roundToInt().coerceIn(1, physW)
        val dstH = (srcH.toDouble() * fitScale).roundToInt().coerceIn(1, physH)
        val dstX = (physW - dstW) / 2
        val dstY = (physH - dstH) / 2

        val baseCell = max(2L, checkerCell)
        val cell = max(2, (baseCell.toDouble() * scale.toDouble()).roundToInt())
        val drawBorder = checker && dstW >= 4 && dstH >= 4

        val pixels = IntArray(physW * physH)
        val borderArgb = (0xFF shl 24) or (62 shl 16) or (62 shl 8) or 72
        val lightCheckerArgb = (0xFF shl 24) or (252 shl 16) or (252 shl 8) or 252
        val darkCheckerArgb = (0xFF shl 24) or (200 shl 16) or (200 shl 8) or 206

        val useBoxDownscale = srcW > dstW || srcH > dstH
        if (useBoxDownscale) {
            val xSpans = buildBoxSpans(srcW, dstW)
            val ySpans = buildBoxSpans(srcH, dstH)
            val dw64 = dstW.toLong()
            val dh64 = dstH.toLong()
            val totalW = srcW.toLong() * srcH.toLong()
            val halfTotalW = totalW / 2L

            val accR = LongArray(dstW)
            val accG = LongArray(dstW)
            val accB = LongArray(dstW)
            val accA = LongArray(dstW)

            for (ly in 0 until dstH) {
                val dstRowOff = (dstY + ly) * physW + dstX
                val rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1)
                if (rowIsBorder) {
                    for (lx in 0 until dstW) {
                        pixels[dstRowOff + lx] = borderArgb
                    }
                    continue
                }

                accR.fill(0L)
                accG.fill(0L)
                accB.fill(0L)
                accA.fill(0L)

                val ysStart = ySpans.start[ly]
                val ysEnd = ySpans.end[ly]
                val ysWFirst = ySpans.wFirst[ly]
                val ysWLast = ySpans.wLast[ly]

                for (sy in ysStart..ysEnd) {
                    val wy = when (sy) {
                        ysStart -> ysWFirst
                        ysEnd -> ysWLast
                        else -> dh64
                    }
                    val srcRowOff = sy * srcW * 4
                    for (lx in 0 until dstW) {
                        val xsStart = xSpans.start[lx]
                        val xsEnd = xSpans.end[lx]
                        var hr = 0L
                        var hg = 0L
                        var hb = 0L
                        var ha = 0L

                        val o0 = srcRowOff + xsStart * 4
                        val a0 = (rgba[o0 + 3].toInt() and 0xFF).toLong()
                        if (a0 != 0L) {
                            val wa = a0 * xSpans.wFirst[lx]
                            hr += (rgba[o0].toInt() and 0xFF).toLong() * wa
                            hg += (rgba[o0 + 1].toInt() and 0xFF).toLong() * wa
                            hb += (rgba[o0 + 2].toInt() and 0xFF).toLong() * wa
                            ha += wa
                        }

                        if (xsEnd > xsStart) {
                            if (xsEnd > xsStart + 1) {
                                var mr = 0L
                                var mg = 0L
                                var mb = 0L
                                var ma = 0L
                                for (sx in (xsStart + 1) until xsEnd) {
                                    val om = srcRowOff + sx * 4
                                    val am = (rgba[om + 3].toInt() and 0xFF).toLong()
                                    if (am != 0L) {
                                        mr += (rgba[om].toInt() and 0xFF).toLong() * am
                                        mg += (rgba[om + 1].toInt() and 0xFF).toLong() * am
                                        mb += (rgba[om + 2].toInt() and 0xFF).toLong() * am
                                        ma += am
                                    }
                                }
                                hr += mr * dw64
                                hg += mg * dw64
                                hb += mb * dw64
                                ha += ma * dw64
                            }
                            val o1 = srcRowOff + xsEnd * 4
                            val a1 = (rgba[o1 + 3].toInt() and 0xFF).toLong()
                            if (a1 != 0L) {
                                val wa = a1 * xSpans.wLast[lx]
                                hr += (rgba[o1].toInt() and 0xFF).toLong() * wa
                                hg += (rgba[o1 + 1].toInt() and 0xFF).toLong() * wa
                                hb += (rgba[o1 + 2].toInt() and 0xFF).toLong() * wa
                                ha += wa
                            }
                        }

                        accR[lx] += hr * wy
                        accG[lx] += hg * wy
                        accB[lx] += hb * wy
                        accA[lx] += ha * wy
                    }
                }

                val cy = ly / cell
                for (lx in 0 until dstW) {
                    if (drawBorder && (lx == 0 || lx == dstW - 1)) {
                        pixels[dstRowOff + lx] = borderArgb
                        continue
                    }

                    val sumA = accA[lx]
                    val a = min(255L, (sumA + halfTotalW) / totalW).toInt()
                    if (a == 0 || sumA == 0L) {
                        pixels[dstRowOff + lx] = if (checker) {
                            if ((((lx / cell) + cy) and 1) == 0) lightCheckerArgb else darkCheckerArgb
                        } else {
                            0
                        }
                    } else {
                        val halfA = sumA / 2L
                        val r = min(255L, (accR[lx] + halfA) / sumA).toInt()
                        val g = min(255L, (accG[lx] + halfA) / sumA).toInt()
                        val b = min(255L, (accB[lx] + halfA) / sumA).toInt()
                        pixels[dstRowOff + lx] = when {
                            a == 255 -> (0xFF shl 24) or (r shl 16) or (g shl 8) or b
                            checker -> {
                                val even = (((lx / cell) + cy) and 1) == 0
                                val bgR = if (even) 252 else 200
                                val bgG = if (even) 252 else 200
                                val bgB = if (even) 252 else 206
                                val invA = 255 - a
                                val outR = (r * a + bgR * invA + 127) / 255
                                val outG = (g * a + bgG * invA + 127) / 255
                                val outB = (b * a + bgB * invA + 127) / 255
                                (0xFF shl 24) or (outR shl 16) or (outG shl 8) or outB
                            }
                            else -> {
                                // Bitmap.setPixels expects non-premultiplied ARGB and premultiplies internally.
                                (a shl 24) or (r shl 16) or (g shl 8) or b
                            }
                        }
                    }
                }
            }
        } else {
            val sxTable = IntArray(dstW)
            val denomW = dstW.toLong() * 2L
            val lSrcW = srcW.toLong()
            for (lx in 0 until dstW) {
                val sx = min(lSrcW - 1L, ((lx.toLong() * 2L + 1L) * lSrcW) / denomW)
                sxTable[lx] = sx.toInt()
            }

            val denomH = dstH.toLong() * 2L
            val lSrcH = srcH.toLong()

            for (ly in 0 until dstH) {
                val sy = min(lSrcH - 1L, ((ly.toLong() * 2L + 1L) * lSrcH) / denomH).toInt()
                val srcRowOff = sy * srcW * 4
                val dstRowOff = (dstY + ly) * physW + dstX
                val rowIsBorder = drawBorder && (ly == 0 || ly == dstH - 1)
                val cy = ly / cell

                for (lx in 0 until dstW) {
                    if (rowIsBorder || (drawBorder && (lx == 0 || lx == dstW - 1))) {
                        pixels[dstRowOff + lx] = borderArgb
                        continue
                    }

                    val sOff = srcRowOff + sxTable[lx] * 4
                    val r = rgba[sOff].toInt() and 0xFF
                    val g = rgba[sOff + 1].toInt() and 0xFF
                    val b = rgba[sOff + 2].toInt() and 0xFF
                    val a = rgba[sOff + 3].toInt() and 0xFF

                    pixels[dstRowOff + lx] = when {
                        a == 255 -> (0xFF shl 24) or (r shl 16) or (g shl 8) or b
                        a == 0 -> {
                            if (checker) {
                                if ((((lx / cell) + cy) and 1) == 0) lightCheckerArgb else darkCheckerArgb
                            } else {
                                0
                            }
                        }
                        checker -> {
                            val even = (((lx / cell) + cy) and 1) == 0
                            val bgR = if (even) 252 else 200
                            val bgG = if (even) 252 else 200
                            val bgB = if (even) 252 else 206
                            val invA = 255 - a
                            val outR = (r * a + bgR * invA + 127) / 255
                            val outG = (g * a + bgG * invA + 127) / 255
                            val outB = (b * a + bgB * invA + 127) / 255
                            (0xFF shl 24) or (outR shl 16) or (outG shl 8) or outB
                        }
                        else -> {
                            // Bitmap.setPixels expects non-premultiplied ARGB and premultiplies internally.
                            (a shl 24) or (r shl 16) or (g shl 8) or b
                        }
                    }
                }
            }
        }

        val bmp = Bitmap.createBitmap(physW, physH, Bitmap.Config.ARGB_8888)
        bmp.setPixels(pixels, 0, physW, 0, 0, physW, physH)
        val img = bmp.asImageBitmap()

        cachedBitmap = img
        renderedW = physW
        renderedH = physH
        renderedScale = scale
        renderedChecker = checker
        renderedCheckerCell = checkerCell
        renderedGen = srcGen
        return img
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current.density.coerceAtLeast(1f)
    val cache = remember { PixelImageCache() }
    cache.loadSourceIfNeeded(props.src)

    val checker = props.checker
    val checkerCell = props.checkerCell
    val srcGen = cache.srcGen

    Canvas(
        modifier = Modifier
            .fillMaxSize()
            .clipToBounds(),
    ) {
        val rawW = size.width.roundToInt()
        val rawH = size.height.roundToInt()
        if (rawW <= 0 || rawH <= 0) return@Canvas

        // Read srcGen so Compose invalidates draw scope when source changes.
        @Suppress("UNUSED_VARIABLE")
        val rev = srcGen

        val physW = rawW.coerceIn(1, MAX_PHYSICAL_DIM)
        val physH = rawH.coerceIn(1, MAX_PHYSICAL_DIM)
        val img = cache.ensureBitmap(physW, physH, density, checker, checkerCell) ?: return@Canvas

        drawImage(
            image = img,
            dstOffset = IntOffset.Zero,
            dstSize = IntSize(rawW, rawH),
            filterQuality = FilterQuality.None,
        )
    }
}
