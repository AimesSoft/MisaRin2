// MisaRin2 Android Native H.264 MP4 Hardware Encoder via MediaCodec + MediaMuxer.
// Zero third-party dependencies.

package com.misarin.studio

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

object MisaRinTimelapseEncoder {
    private class Session(
        val codec: MediaCodec,
        val muxer: MediaMuxer,
        val width: Int,
        val height: Int,
        val fps: Int,
    ) {
        var trackIndex: Int = -1
        var muxerStarted: Boolean = false
        var frameIndex: Long = 0L
        val yuvScratch = ByteArray(width * height * 3 / 2)
    }

    private val nextHandle = AtomicLong(1L)
    private val sessions = ConcurrentHashMap<Long, Session>()

    @JvmStatic
    fun begin(outputPath: String, width: Int, height: Int, fps: Int, bitrate: Int): Long {
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        format.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible,
        )
        format.setInteger(MediaFormat.KEY_BIT_RATE, if (bitrate > 0) bitrate else width * height * 5)
        format.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)

        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        codec.start()

        val muxer = MediaMuxer(outputPath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        val handle = nextHandle.getAndIncrement()
        sessions[handle] = Session(codec, muxer, width, height, fps)
        return handle
    }

    @JvmStatic
    fun pushRgba(handle: Long, rgba: ByteArray): Boolean {
        val s = sessions[handle] ?: return false
        rgbaToNv12(rgba, s.width, s.height, s.yuvScratch)
        val inIdx = s.codec.dequeueInputBuffer(20_000L)
        if (inIdx >= 0) {
            val buf = s.codec.getInputBuffer(inIdx) ?: return false
            buf.clear()
            buf.put(s.yuvScratch)
            val ptsUs = (s.frameIndex * 1_000_000L) / s.fps.coerceAtLeast(1)
            s.codec.queueInputBuffer(inIdx, 0, s.yuvScratch.size, ptsUs, 0)
            s.frameIndex += 1
        }
        drain(s, false)
        return true
    }

    @JvmStatic
    fun finish(handle: Long): Boolean {
        val s = sessions.remove(handle) ?: return false
        return try {
            val inIdx = s.codec.dequeueInputBuffer(20_000L)
            if (inIdx >= 0) {
                val ptsUs = (s.frameIndex * 1_000_000L) / s.fps.coerceAtLeast(1)
                s.codec.queueInputBuffer(inIdx, 0, 0, ptsUs, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
            }
            drain(s, true)
            true
        } finally {
            runCatching { s.codec.stop() }
            runCatching { s.codec.release() }
            if (s.muxerStarted) {
                runCatching { s.muxer.stop() }
            }
            runCatching { s.muxer.release() }
        }
    }

    @JvmStatic
    fun abort(handle: Long) {
        val s = sessions.remove(handle) ?: return
        runCatching { s.codec.stop() }
        runCatching { s.codec.release() }
        if (s.muxerStarted) {
            runCatching { s.muxer.stop() }
        }
        runCatching { s.muxer.release() }
    }

    private fun drain(s: Session, eos: Boolean) {
        val info = MediaCodec.BufferInfo()
        while (true) {
            val outIdx = s.codec.dequeueOutputBuffer(info, if (eos) 10_000L else 0L)
            when {
                outIdx == MediaCodec.INFO_TRY_AGAIN_LATER -> if (!eos) return
                outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    if (!s.muxerStarted) {
                        s.trackIndex = s.muxer.addTrack(s.codec.outputFormat)
                        s.muxer.start()
                        s.muxerStarted = true
                    }
                }
                outIdx >= 0 -> {
                    val encoded: ByteBuffer? = s.codec.getOutputBuffer(outIdx)
                    if (encoded != null && info.size > 0 && (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0 && s.muxerStarted) {
                        encoded.position(info.offset)
                        encoded.limit(info.offset + info.size)
                        s.muxer.writeSampleData(s.trackIndex, encoded, info)
                    }
                    s.codec.releaseOutputBuffer(outIdx, false)
                    if ((info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) return
                }
            }
        }
    }

    private fun rgbaToNv12(rgba: ByteArray, w: Int, h: Int, out: ByteArray) {
        val frameSize = w * h
        var yIdx = 0
        var uvIdx = frameSize
        for (j in 0 until h) {
            for (i in 0 until w) {
                val p = (j * w + i) * 4
                val r = rgba[p].toInt() and 0xFF
                val g = rgba[p + 1].toInt() and 0xFF
                val b = rgba[p + 2].toInt() and 0xFF
                val y = ((66 * r + 129 * g + 25 * b + 128) shr 8) + 16
                out[yIdx++] = y.coerceIn(0, 255).toByte()
                if ((j and 1) == 0 && (i and 1) == 0) {
                    val u = ((-38 * r - 74 * g + 112 * b + 128) shr 8) + 128
                    val v = ((112 * r - 94 * g - 18 * b + 128) shr 8) + 128
                    out[uvIdx++] = u.coerceIn(0, 255).toByte()
                    out[uvIdx++] = v.coerceIn(0, 255).toByte()
                }
            }
        }
    }
}
