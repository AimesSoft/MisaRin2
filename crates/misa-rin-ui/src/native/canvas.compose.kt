import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Typeface
import android.os.SystemClock
import android.view.MotionEvent
import android.view.Window
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.utf16CodePoint
import androidx.compose.ui.input.pointer.isAltPressed
import androidx.compose.ui.input.pointer.isCtrlPressed
import androidx.compose.ui.input.pointer.isMetaPressed
import androidx.compose.ui.input.pointer.isShiftPressed
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinCanvasBridge {
    external fun nativeCanvasDimensions(): IntArray
    external fun nativeRenderCompositeRgba(buffer: ByteBuffer): LongArray
    external fun nativePointerEvent(
        kind: Int,
        x: Double,
        y: Double,
        pressure: Double,
        tiltX: Double,
        tiltY: Double,
        deviceType: Int,
        modifiers: Int,
        timestampMs: Double,
    ): Int
    external fun nativePointerEventExt(
        kind: Int,
        x: Double,
        y: Double,
        pressure: Double,
        tiltX: Double,
        tiltY: Double,
        barrelRotationDeg: Double,
        deviceType: Int,
        modifiers: Int,
        timestampMs: Double,
    ): Int
    external fun nativeGesture(
        kind: Int,
        scale: Double,
        rotationRad: Double,
        dx: Double,
        dy: Double,
    ): Int
    external fun nativeGestureAt(
        kind: Int,
        scale: Double,
        rotationRad: Double,
        dx: Double,
        dy: Double,
        focalDx: Double,
        focalDy: Double,
    ): Int
    external fun nativeSprayTick(timestampMs: Double): Int
    external fun nativeSetCanvasViewport(viewW: Double, viewH: Double, rulerPx: Double)
    external fun nativeOverlayJson(): ByteArray
    external fun nativeFrameTick(timestampMs: Double)
    external fun nativeResetFrameClock()
    external fun nativeSetRenderBackend(platform: String, backend: String)
    external fun nativeRevision(): Long
    external fun nativePixelRevision(): Long
    external fun nativeOverlayRevision(): Long
    external fun nativeLiveBrushCursorDiameter(): Float
    external fun nativeTextIsEditing(): Int
    external fun nativeTextInsert(utf8Bytes: ByteArray): Int
    external fun nativeTextSetPreedit(utf8Bytes: ByteArray, selStartUtf16: Int, selLenUtf16: Int): Int
    external fun nativeTextClearPreedit(): Int
    external fun nativeTextKeyAction(actionCode: Int, modifiers: Int): Int
    external fun nativeTextPointerClick(
        canvasX: Double,
        canvasY: Double,
        clickCount: Int,
        modifiers: Int,
    ): Int
    external fun nativeTextCopySelection(cut: Int): ByteArray
    external fun nativeTextGetContent(): ByteArray
    external fun nativeTextSetSelectionUtf16(loc: Int, len: Int): Int
    external fun nativeTextGetImeState(): DoubleArray

    @Volatile
    private var pointerEventExtLinked: Boolean = true

    @Volatile
    private var gestureAtLinked: Boolean = true

    @Volatile
    private var sprayTickLinked: Boolean = true

    @Volatile
    private var overlayRevisionLinked: Boolean = true

    @Volatile
    private var textBridgeLinked: Boolean = true

    @Volatile
    private var setCanvasViewportLinked: Boolean = true

    @Volatile
    private var resetFrameClockLinked: Boolean = true

    @Volatile
    private var setRenderBackendLinked: Boolean = true

    @Volatile
    private var liveBrushCursorDiameterLinked: Boolean = true

    fun liveBrushCursorDiameter(): Double {
        if (!liveBrushCursorDiameterLinked) return 0.0
        return try {
            val v = nativeLiveBrushCursorDiameter().toDouble()
            if (v.isFinite() && v > 0.0) v else 0.0
        } catch (_: UnsatisfiedLinkError) {
            liveBrushCursorDiameterLinked = false
            0.0
        }
    }

    fun resetFrameClock() {
        if (!resetFrameClockLinked) return
        try {
            nativeResetFrameClock()
        } catch (_: UnsatisfiedLinkError) {
            resetFrameClockLinked = false
        }
    }

    fun setRenderBackend(platform: String, backend: String) {
        if (!setRenderBackendLinked) return
        try {
            nativeSetRenderBackend(platform, backend)
        } catch (_: UnsatisfiedLinkError) {
            setRenderBackendLinked = false
        }
    }

    fun setCanvasViewport(viewW: Double, viewH: Double, rulerPx: Double) {
        if (!setCanvasViewportLinked) return
        try {
            nativeSetCanvasViewport(viewW, viewH, rulerPx)
        } catch (_: UnsatisfiedLinkError) {
            setCanvasViewportLinked = false
        }
    }

    /**
     * Dispatch a pointer event with barrel rotation via `nativePointerEventExt` when exported
     * by `native_bridge.rs`, or gracefully fall back to `nativePointerEvent`.
     */
    fun pointerEventExt(
        kind: Int,
        x: Double,
        y: Double,
        pressure: Double,
        tiltX: Double,
        tiltY: Double,
        barrelRotationDeg: Double,
        deviceType: Int,
        modifiers: Int,
        timestampMs: Double,
    ): Int {
        val safeRot = if (barrelRotationDeg.isFinite()) barrelRotationDeg else 0.0
        if (pointerEventExtLinked) {
            try {
                return nativePointerEventExt(
                    kind,
                    x,
                    y,
                    pressure,
                    tiltX,
                    tiltY,
                    safeRot,
                    deviceType,
                    modifiers,
                    timestampMs,
                )
            } catch (_: UnsatisfiedLinkError) {
                pointerEventExtLinked = false
            }
        }
        return nativePointerEvent(
            kind,
            x,
            y,
            pressure,
            tiltX,
            tiltY,
            deviceType,
            modifiers,
            timestampMs,
        )
    }

    /**
     * Dispatch a focal gesture via `nativeGestureAt` when exported by `native_bridge.rs`,
     * or seamlessly fall back to `nativeGesture` with exact focal `dx/dy` compensation.
     */
    fun gestureAt(
        kind: Int,
        scale: Double,
        rotationRad: Double,
        dx: Double,
        dy: Double,
        focalDx: Double,
        focalDy: Double,
        currentZoom: Double,
    ): Int {
        if (gestureAtLinked) {
            try {
                return nativeGestureAt(kind, scale, rotationRad, dx, dy, focalDx, focalDy)
            } catch (_: UnsatisfiedLinkError) {
                gestureAtLinked = false
            }
        }
        if (kind != GESTURE_PINCH_PAN_ROTATE) {
            return nativeGesture(kind, scale, rotationRad, dx, dy)
        }
        val safeOldZoom = max(0.05, currentZoom)
        val newZoom = if (scale.isFinite() && scale > 0.0) {
            (safeOldZoom * scale).coerceIn(0.05, 64.0)
        } else {
            safeOldZoom
        }
        val ratio = newZoom / safeOldZoom
        val fx = if (focalDx.isFinite()) focalDx else 0.0
        val fy = if (focalDy.isFinite()) focalDy else 0.0
        val rot = if (rotationRad.isFinite() && abs(rotationRad) > 1e-6) rotationRad else 0.0
        val cosR = cos(rot)
        val sinR = sin(rot)
        val safeDx = if (dx.isFinite()) dx else 0.0
        val safeDy = if (dy.isFinite()) dy else 0.0
        val compDx = safeDx + fx - (fx * cosR - fy * sinR) * ratio
        val compDy = safeDy + fy - (fx * sinR + fy * cosR) * ratio
        return nativeGesture(kind, scale, rotationRad, compDx, compDy)
    }

    /**
     * Invoke `nativeSprayTick` when exported by `native_bridge.rs`; returns `null` if the
     * JNI symbol is not yet linked so the caller can fall back to stationary `PTR_MOVE`.
     */
    fun sprayTick(timestampMs: Double): Int? {
        if (!sprayTickLinked) return null
        return try {
            nativeSprayTick(timestampMs)
        } catch (_: UnsatisfiedLinkError) {
            sprayTickLinked = false
            null
        }
    }

    fun gesture(
        kind: Int,
        scale: Double = 1.0,
        rotationRad: Double = 0.0,
        dx: Double = 0.0,
        dy: Double = 0.0,
    ): Int = runCatching {
        nativeGesture(kind, scale, rotationRad, dx, dy)
    }.getOrDefault(0)

    fun revision(): Long = runCatching {
        nativeRevision()
    }.getOrDefault(0L)

    fun pixelRevision(): Long = runCatching {
        nativePixelRevision()
    }.getOrElse {
        revision()
    }

    /**
     * Invoke `nativeOverlayRevision` when exported by `native_bridge.rs`; returns `null` if
     * not yet linked so the caller can fall back to fast byte-equality gating on `nativeOverlayJson`.
     */
    fun overlayRevision(): Long? {
        if (!overlayRevisionLinked) return null
        return try {
            nativeOverlayRevision()
        } catch (_: UnsatisfiedLinkError) {
            overlayRevisionLinked = false
            null
        }
    }

    fun textIsEditing(): Boolean {
        if (!textBridgeLinked) return false
        return runCatching { nativeTextIsEditing() != 0 }
            .onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textInsert(text: String): Boolean {
        if (!textBridgeLinked) return false
        return runCatching { nativeTextInsert(text.encodeToByteArray()) != 0 }
            .onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textSetPreedit(text: String, selStartUtf16: Int, selLenUtf16: Int): Boolean {
        if (!textBridgeLinked) return false
        return runCatching {
            nativeTextSetPreedit(
                text.encodeToByteArray(),
                selStartUtf16.coerceAtLeast(0),
                selLenUtf16.coerceAtLeast(0),
            ) != 0
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textClearPreedit(): Boolean {
        if (!textBridgeLinked) return false
        return runCatching { nativeTextClearPreedit() != 0 }
            .onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textKeyAction(actionCode: Int, modifiers: Int = 0): Boolean {
        if (!textBridgeLinked) return false
        return runCatching { nativeTextKeyAction(actionCode, modifiers) != 0 }
            .onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textPointerClick(
        canvasX: Double,
        canvasY: Double,
        clickCount: Int,
        modifiers: Int = 0,
    ): Boolean {
        if (!textBridgeLinked) return false
        return runCatching {
            nativeTextPointerClick(canvasX, canvasY, clickCount.coerceAtLeast(1), modifiers) != 0
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textCopySelection(cut: Boolean): String? {
        if (!textBridgeLinked) return null
        return runCatching {
            val bytes = nativeTextCopySelection(if (cut) 1 else 0)
            if (bytes.isEmpty()) null else bytes.decodeToString()
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrNull()
    }

    fun textGetContent(): String {
        if (!textBridgeLinked) return ""
        return runCatching {
            val bytes = nativeTextGetContent()
            if (bytes.isEmpty()) "" else bytes.decodeToString()
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault("")
    }

    fun textSetSelectionUtf16(loc: Int, len: Int): Boolean {
        if (!textBridgeLinked) return false
        return runCatching {
            nativeTextSetSelectionUtf16(loc.coerceAtLeast(0), len.coerceAtLeast(0)) != 0
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrDefault(false)
    }

    fun textGetImeState(): DoubleArray? {
        if (!textBridgeLinked) return null
        return runCatching {
            val state = nativeTextGetImeState()
            if (state.size >= 8) state else null
        }.onFailure { if (it is UnsatisfiedLinkError) textBridgeLinked = false }
            .getOrNull()
    }
}

private const val PTR_DOWN = 0
private const val PTR_MOVE = 1
private const val PTR_UP = 2
private const val PTR_CANCEL = 3
private const val PTR_HOVER = 4

private const val DEV_MOUSE = 0
private const val DEV_STYLUS = 1
private const val DEV_TOUCH = 2
private const val DEV_STYLUS_ERASER = 3

private const val GESTURE_PINCH_PAN_ROTATE = 0
private const val GESTURE_TWO_FINGER_TAP_UNDO = 1
private const val GESTURE_THREE_FINGER_TAP_REDO = 4

// Cross-platform text editor action codes & modifier masks (1:1 with `text_editor.rs`)
private const val TEXT_ACTION_LEFT = 1
private const val TEXT_ACTION_RIGHT = 2
private const val TEXT_ACTION_UP = 3
private const val TEXT_ACTION_DOWN = 4
private const val TEXT_ACTION_HOME = 5
private const val TEXT_ACTION_END = 6
private const val TEXT_ACTION_DOC_START = 7
private const val TEXT_ACTION_DOC_END = 8
private const val TEXT_ACTION_BACKSPACE = 9
private const val TEXT_ACTION_DELETE = 10
private const val TEXT_ACTION_NEWLINE = 11
private const val TEXT_ACTION_TAB = 12
private const val TEXT_ACTION_SELECT_ALL = 13
private const val TEXT_ACTION_UNDO = 14
private const val TEXT_ACTION_REDO = 15
private const val TEXT_ACTION_COMMIT = 16
private const val TEXT_ACTION_CANCEL = 17
private const val TEXT_ACTION_TOGGLE_BOLD = 18
private const val TEXT_ACTION_TOGGLE_ITALIC = 19
private const val TEXT_ACTION_TOGGLE_UNDERLINE = 20
private const val TEXT_ACTION_INCREASE_FONT_SIZE = 21
private const val TEXT_ACTION_DECREASE_FONT_SIZE = 22
private const val TEXT_ACTION_INCREASE_LETTER_SPACING = 23
private const val TEXT_ACTION_DECREASE_LETTER_SPACING = 24
private const val TEXT_ACTION_INCREASE_LINE_HEIGHT = 25
private const val TEXT_ACTION_DECREASE_LINE_HEIGHT = 26
private const val TEXT_ACTION_TOGGLE_STRIKETHROUGH = 27

private const val MOD_SHIFT = 1
private const val MOD_SECONDARY = 32
private const val MOD_ALT = 2
private const val MOD_CTRL = 4
private const val MOD_CMD = 8

private const val IME_SENTINEL = "\u200B"
private const val CARET_BLINK_INTERVAL_NS = 530_000_000L

private fun wrapAngleRad(rad: Double): Double {
    var a = rad
    while (a > PI) a -= 2.0 * PI
    while (a <= -PI) a += 2.0 * PI
    return a
}

private data class PerspectiveLineData(
    val x0: Double,
    val y0: Double,
    val x1: Double,
    val y1: Double,
    val isHorizon: Boolean,
)

private data class SymmetryLineData(
    val x0: Double,
    val y0: Double,
    val x1: Double,
    val y1: Double,
)

private data class StylusAxisSample(
    val tiltX: Double = 0.0,
    val tiltY: Double = 0.0,
    val barrelRotationDeg: Double = 0.0,
)

private object ComposeMotionEventAccessor {
    private val motionEventMethod by lazy {
        runCatching {
            PointerEvent::class.java.declaredMethods.firstOrNull { m ->
                m.parameterTypes.isEmpty() &&
                    MotionEvent::class.java.isAssignableFrom(m.returnType) &&
                    m.name.startsWith("getMotionEvent")
            }?.apply { isAccessible = true }
        }.getOrNull()
    }

    private val internalEventField by lazy {
        runCatching {
            PointerEvent::class.java.declaredFields.firstOrNull { f ->
                f.name.contains("internalPointerEvent", ignoreCase = true)
            }?.apply { isAccessible = true }
        }.getOrNull()
    }

    fun extract(event: PointerEvent): MotionEvent? {
        val direct = runCatching { motionEventMethod?.invoke(event) as? MotionEvent }.getOrNull()
        if (direct != null) return direct
        return runCatching {
            val internal = internalEventField?.get(event) ?: return null
            val getter = internal.javaClass.methods.firstOrNull { m ->
                m.parameterTypes.isEmpty() && MotionEvent::class.java.isAssignableFrom(m.returnType)
            } ?: internal.javaClass.declaredMethods.firstOrNull { m ->
                m.parameterTypes.isEmpty() && MotionEvent::class.java.isAssignableFrom(m.returnType)
            }?.apply { isAccessible = true }
            getter?.invoke(internal) as? MotionEvent
        }.getOrNull()
    }

    fun sampleAxes(event: PointerEvent, pointerId: Long, isStylus: Boolean): StylusAxisSample {
        if (!isStylus) return StylusAxisSample()
        val me = extract(event) ?: return StylusAxisSample()
        if (me.pointerCount <= 0) return StylusAxisSample()
        val idx = me.findPointerIndex(pointerId.toInt()).let { if (it in 0 until me.pointerCount) it else 0 }
        val rawOrient = me.getAxisValue(MotionEvent.AXIS_ORIENTATION, idx).toDouble()
        val rawTilt = me.getAxisValue(MotionEvent.AXIS_TILT, idx).toDouble()
        val barrelDeg = if (rawOrient.isFinite()) Math.toDegrees(rawOrient) else 0.0
        val sinTilt = if (rawTilt.isFinite()) sin(rawTilt) else 0.0
        val tiltX = if (rawOrient.isFinite()) (sinTilt * sin(rawOrient)).coerceIn(-1.0, 1.0) else 0.0
        val tiltY = if (rawOrient.isFinite()) (-sinTilt * cos(rawOrient)).coerceIn(-1.0, 1.0) else 0.0
        return StylusAxisSample(tiltX = tiltX, tiltY = tiltY, barrelRotationDeg = barrelDeg)
    }

    fun sampleHistoricalAxes(
        event: PointerEvent,
        pointerId: Long,
        histIndex: Int,
        isStylus: Boolean,
        fallback: StylusAxisSample,
    ): StylusAxisSample {
        if (!isStylus) return StylusAxisSample()
        val me = extract(event) ?: return fallback
        if (me.pointerCount <= 0 || histIndex !in 0 until me.historySize) return fallback
        val idx = me.findPointerIndex(pointerId.toInt()).let { if (it in 0 until me.pointerCount) it else 0 }
        val rawOrient = me.getHistoricalAxisValue(MotionEvent.AXIS_ORIENTATION, idx, histIndex).toDouble()
        val rawTilt = me.getHistoricalAxisValue(MotionEvent.AXIS_TILT, idx, histIndex).toDouble()
        val barrelDeg = if (rawOrient.isFinite()) Math.toDegrees(rawOrient) else fallback.barrelRotationDeg
        val sinTilt = if (rawTilt.isFinite()) sin(rawTilt) else 0.0
        val tiltX = if (rawOrient.isFinite()) (sinTilt * sin(rawOrient)).coerceIn(-1.0, 1.0) else fallback.tiltX
        val tiltY = if (rawOrient.isFinite()) (-sinTilt * cos(rawOrient)).coerceIn(-1.0, 1.0) else fallback.tiltY
        return StylusAxisSample(tiltX = tiltX, tiltY = tiltY, barrelRotationDeg = barrelDeg)
    }
}

private data class SelectionPreviewData(
    val shape: String,
    val additive: Boolean,
    val subtract: Boolean,
    val fill: Boolean,
    val closed: Boolean,
    val bounds: DoubleArray,
    val points: List<Pair<Double, Double>>,
    val hover: Pair<Double, Double>?,
)

private data class ShapePreviewData(
    val variant: String,
    val filled: Boolean,
    val strokeWidth: Double,
    val colorArgb: Int,
    val start: Pair<Double, Double>,
    val end: Pair<Double, Double>,
    val points: List<Pair<Double, Double>>,
)

private data class PerspectivePenPreviewData(
    val anchor: Pair<Double, Double>,
    val target: Pair<Double, Double>,
    val snapped: Pair<Double, Double>,
    val valid: Boolean,
)

private data class BucketPlaidDragPreviewData(
    val origin: Pair<Double, Double>,
    val current: Pair<Double, Double>,
    val angleDeg: Double,
    val tileSize: Double,
    val dragged: Boolean,
    val scaleUnlocked: Boolean,
)

private data class CurvePenData(
    val active: Boolean = false,
    val placing: Boolean = false,
    val anchor: Pair<Double, Double>? = null,
    val end: Pair<Double, Double>? = null,
    val control: Pair<Double, Double>? = null,
    val previewPoints: List<Pair<Double, Double>> = emptyList(),
)

private data class VectorPenAnchorData(
    val pos: Pair<Double, Double>,
    val handleIn: Pair<Double, Double>? = null,
    val handleOut: Pair<Double, Double>? = null,
    val selected: Boolean = false,
)

private data class VectorPenData(
    val active: Boolean = false,
    val closed: Boolean = false,
    val selected: Int? = null,
    val anchors: List<VectorPenAnchorData> = emptyList(),
    val curvePoints: List<Pair<Double, Double>> = emptyList(),
    val rubberPoints: List<Pair<Double, Double>> = emptyList(),
    val hoverKind: String = "none",
    val hoverPoint: Pair<Double, Double>? = null,
)

private data class TextHandleData(
    val kind: String,
    val pos: Pair<Double, Double>,
)

private data class TextHoverData(
    val bounds: DoubleArray,
    val corners: List<Pair<Double, Double>>,
)

private data class TextPreviewData(
    val active: Boolean,
    val sessionSeq: Long,
    val origin: Pair<Double, Double>,
    val bounds: DoubleArray,
    val corners: List<Pair<Double, Double>>,
    val caret: Pair<Pair<Double, Double>, Pair<Double, Double>>?,
    val selectionQuads: List<List<Pair<Double, Double>>>,
    val preeditUnderlines: List<Pair<Pair<Double, Double>, Pair<Double, Double>>>,
    val handles: List<TextHandleData>,
    val hoverCursor: String,
    val isBoxMode: Boolean,
    val rotationDeg: Double,
    val hasPreedit: Boolean,
    val hasSelection: Boolean,
    val creatingBox: DoubleArray?,
    val caretRev: Long,
    val vertical: Boolean,
)

private data class OverlayState(
    val activeTool: String = "pen",
    val cursorKind: String = "brush",
    val zoom: Double = 1.0,
    val panX: Double = 0.0,
    val panY: Double = 0.0,
    val rotationDeg: Double = 0.0,
    val pixelGridVisible: Boolean = false,
    val mirrorPreview: Boolean = false,
    val cursorVisible: Boolean = false,
    val cursorResizing: Boolean = false,
    val cursorX: Double = 0.0,
    val cursorY: Double = 0.0,
    val cursorDiameter: Double = 8.0,
    val selectionPolygons: List<List<Pair<Double, Double>>> = emptyList(),
    val selectionFillAlpha: Float = 0f,
    val selectionPreview: SelectionPreviewData? = null,
    val shapePreview: ShapePreviewData? = null,
    val perspectiveVisible: Boolean = false,
    val perspectiveLines: List<PerspectiveLineData> = emptyList(),
    val perspectiveHandles: List<Pair<Double, Double>> = emptyList(),
    val symmetryVisible: Boolean = false,
    val symmetryAxisX: Double = 0.0,
    val symmetryAxisY: Double = 0.0,
    val symmetryHasAxis: Boolean = false,
    val symmetryLines: List<SymmetryLineData> = emptyList(),
    val perspectivePenPreview: PerspectivePenPreviewData? = null,
    val bucketPlaidDragPreview: BucketPlaidDragPreviewData? = null,
    val crop: List<DoubleArray> = emptyList(),
    val freeTransformCorners: List<Pair<Double, Double>> = emptyList(),
    val freeTransformHandles: List<Triple<Double, Double, Boolean>> = emptyList(),
    val curvePoints: List<Pair<Double, Double>> = emptyList(),
    val curvePen: CurvePenData = CurvePenData(),
    val vectorPen: VectorPenData = VectorPenData(),
    val textHover: TextHoverData? = null,
    val textPreview: TextPreviewData? = null,
)

private class SprayTickState {
    var active: Boolean = false
    var canvasX: Double = 0.0
    var canvasY: Double = 0.0
    var pressure: Double = 1.0
    var deviceType: Int = DEV_TOUCH
    var lastFallbackMs: Double = 0.0
}

private const val SINGLE_TAP_MAX_DURATION_MS = 260.0
private const val SINGLE_TAP_MAX_MOVE_DP = 20f
private const val DOUBLE_TAP_MAX_GAP_MS = 320.0
private const val DOUBLE_TAP_MAX_DIST_DP = 44f
private const val MULTI_TAP_MAX_DURATION_MS = 260.0
private const val MULTI_TAP_MAX_STAGGER_MS = 140.0
private const val MULTI_TAP_MAX_FINGER_TRAVEL_DP = 14f
private const val MULTI_TAP_MAX_CENTROID_TRAVEL_DP = 12f
private const val MULTI_TAP_MAX_SPAN_DELTA_DP = 10f
private const val MULTI_TAP_MAX_SCALE_DELTA = 0.06
private const val MULTI_TAP_MIN_SCALE_SPAN_DP = 20f
private const val MULTI_TAP_MAX_ROTATION_RAD = 0.087266 // ~5 deg
private const val POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS = 180.0

private class SingleFingerDoubleTapState {
    var hasLastTap: Boolean = false
    var lastTapUpMs: Double = 0.0
    var lastTapDownPos: Offset = Offset.Zero
    var tap1CommittedUndo: Boolean = false
    var lastMultiTouchTransformEndMs: Double = -1e9

    fun reset() {
        hasLastTap = false
        lastTapUpMs = 0.0
        lastTapDownPos = Offset.Zero
        tap1CommittedUndo = false
    }
}

private fun isSingleFingerDoubleTapBlocked(
    activeTool: String,
    touchDrawingEnabled: Boolean,
    isTextEditing: Boolean,
): Boolean {
    if (isTextEditing) return true
    if (touchDrawingEnabled) {
        return activeTool == "text" ||
            activeTool == "curve_pen" ||
            activeTool == "vector_pen" ||
            activeTool == "perspective_pen" ||
            activeTool == "selection"
    }
    return false
}

private fun didSingleTapCommitUndo(
    tool: String,
    touchDrawingEnabled: Boolean,
    startPixelRev: Long,
    startOverlayRev: Long,
    endPixelRev: Long,
    endOverlayRev: Long,
): Boolean {
    if (!touchDrawingEnabled) return false
    return when (tool) {
        "selection_pen", "magic_wand" -> endOverlayRev != startOverlayRev
        "pen", "eraser", "intersect_eraser", "spray", "scatter", "smudge", "grab", "liquify", "bucket", "enclose_fill", "shape", "layer_adjust" ->
            endPixelRev != startPixelRev
        else -> false
    }
}

private fun didInstantToolCommitOnDown(
    tool: String,
    touchDrawingEnabled: Boolean,
    beforePixelRev: Long,
    beforeOverlayRev: Long,
    afterPixelRev: Long,
    afterOverlayRev: Long,
): Boolean {
    if (!touchDrawingEnabled) return false
    return when (tool) {
        "bucket" -> afterPixelRev != beforePixelRev
        "magic_wand" -> afterOverlayRev != beforeOverlayRev
        else -> false
    }
}

private const val UI_TOUCH_GUARD_COOLDOWN_MS = 220L

private class UiTouchGuardState {
    @Volatile
    var blockUiTouchWhileDrawing: Boolean = true

    @Volatile
    var drawingActive: Boolean = false

    @Volatile
    var penHoverActive: Boolean = false

    @Volatile
    var guardCooldownUntilMs: Long = 0L

    @Volatile
    var hasCanvasBounds: Boolean = false

    @Volatile
    var canvasScreenLeft: Float = 0f

    @Volatile
    var canvasScreenTop: Float = 0f

    @Volatile
    var canvasScreenRight: Float = 0f

    @Volatile
    var canvasScreenBottom: Float = 0f

    fun armCooldown() {
        val until = SystemClock.uptimeMillis() + UI_TOUCH_GUARD_COOLDOWN_MS
        if (until > guardCooldownUntilMs) {
            guardCooldownUntilMs = until
        }
    }

    fun isGuardActiveNow(): Boolean {
        return blockUiTouchWhileDrawing && (
            drawingActive ||
                penHoverActive ||
                SystemClock.uptimeMillis() < guardCooldownUntilMs
            )
    }

    fun isPointInsideCanvas(rawX: Float, rawY: Float): Boolean {
        if (!hasCanvasBounds) return true
        return rawX >= canvasScreenLeft &&
            rawX <= canvasScreenRight &&
            rawY >= canvasScreenTop &&
            rawY <= canvasScreenBottom
    }
}

private tailrec fun Context.findHostActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext?.findHostActivity()
    else -> null
}

private fun parsePt2(arr: JSONArray?): Pair<Double, Double>? {
    if (arr == null || arr.length() < 2) return null
    val x = arr.optDouble(0, Double.NaN)
    val y = arr.optDouble(1, Double.NaN)
    if (!x.isFinite() || !y.isFinite()) return null
    return Pair(x, y)
}

private fun parsePt2List(arr: JSONArray?): List<Pair<Double, Double>> {
    if (arr == null) return emptyList()
    val out = ArrayList<Pair<Double, Double>>(arr.length())
    for (i in 0 until arr.length()) {
        val pt = parsePt2(arr.optJSONArray(i))
        if (pt != null) out.add(pt)
    }
    return out
}

private fun parseSeg2(arr: JSONArray?): Pair<Pair<Double, Double>, Pair<Double, Double>>? {
    if (arr == null || arr.length() < 2) return null
    val p0 = parsePt2(arr.optJSONArray(0)) ?: return null
    val p1 = parsePt2(arr.optJSONArray(1)) ?: return null
    return Pair(p0, p1)
}

private fun parseRect4(arr: JSONArray?): DoubleArray? {
    if (arr == null || arr.length() < 4) return null
    val l = arr.optDouble(0, Double.NaN)
    val t = arr.optDouble(1, Double.NaN)
    val r = arr.optDouble(2, Double.NaN)
    val b = arr.optDouble(3, Double.NaN)
    if (!l.isFinite() || !t.isFinite() || !r.isFinite() || !b.isFinite()) return null
    return doubleArrayOf(l, t, r, b)
}

private class CanvasSurfaceHolder {
    var directBuffer: ByteBuffer = ByteBuffer.allocateDirect(4)
    var bitmap: Bitmap? = null
    var imageBitmap: ImageBitmap? = null
    var canvasWidth: Int = 1024
    var canvasHeight: Int = 1024
    var lastBridgeRevision: Long = -1L
    var lastPixelRevision: Long = -1L
    var lastOverlayRevision: Long = -1L
    var hasOverlay: Boolean = false
    var lastOverlayJsonBytes: ByteArray? = null
    var overlay: OverlayState = OverlayState()
    private var lastReportedViewportW: Double = -1.0
    private var lastReportedViewportH: Double = -1.0
    private var lastReportedViewportR: Double = -1.0

    fun reportViewportSizeIfNeeded(viewW: Double, viewH: Double, rulerDp: Double) {
        if (!viewW.isFinite() || !viewH.isFinite() || viewW < 1.0 || viewH < 1.0) return
        if (abs(viewW - lastReportedViewportW) > 1e-3 ||
            abs(viewH - lastReportedViewportH) > 1e-3 ||
            abs(rulerDp - lastReportedViewportR) > 1e-3
        ) {
            lastReportedViewportW = viewW
            lastReportedViewportH = viewH
            lastReportedViewportR = rulerDp
            MisaRinCanvasBridge.setCanvasViewport(viewW, viewH, rulerDp)
        }
    }

    fun syncIfNeeded(force: Boolean): Boolean {
        val rev = runCatching { MisaRinCanvasBridge.nativeRevision() }.getOrElse { return false }
        val pixRev = runCatching { MisaRinCanvasBridge.nativePixelRevision() }.getOrElse { rev }
        val ovRev = MisaRinCanvasBridge.overlayRevision()
        val overlayStale = !hasOverlay || (ovRev != null && ovRev != lastOverlayRevision)
        val pixelsStale = imageBitmap == null || pixRev != lastPixelRevision
        if (!force && rev == lastBridgeRevision && !pixelsStale && !overlayStale) {
            return false
        }

        var changed = false
        if (pixelsStale) {
            var meta = runCatching { MisaRinCanvasBridge.nativeRenderCompositeRgba(directBuffer) }
                .getOrElse { return false }
            if (meta.size < 4) return false
            var status = meta[0]
            if (status < 0L) {
                val required = (-status).toInt()
                if (required > 0) {
                    directBuffer = ByteBuffer.allocateDirect(required)
                    meta = runCatching { MisaRinCanvasBridge.nativeRenderCompositeRgba(directBuffer) }
                        .getOrElse { return false }
                    if (meta.size < 4) return false
                    status = meta[0]
                }
            }
            val w = meta[1].toInt()
            val h = meta[2].toInt()
            if (status > 0L && w > 0 && h > 0) {
                canvasWidth = w
                canvasHeight = h
                val existing = bitmap
                val bmp = if (existing != null && existing.width == w && existing.height == h) {
                    existing
                } else {
                    Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also {
                        bitmap = it
                        imageBitmap = it.asImageBitmap()
                    }
                }
                directBuffer.rewind()
                bmp.copyPixelsFromBuffer(directBuffer)
                if (imageBitmap == null) {
                    imageBitmap = bmp.asImageBitmap()
                }
                lastPixelRevision = pixRev
                changed = true
            }
        }

        if (syncOverlayIfNeeded(force = force, preloadedOvRev = ovRev)) {
            changed = true
        }
        lastBridgeRevision = rev
        return changed || force
    }

    fun syncOverlayIfNeeded(force: Boolean, preloadedOvRev: Long? = MisaRinCanvasBridge.overlayRevision()): Boolean {
        if (preloadedOvRev != null && !force && hasOverlay && preloadedOvRev == lastOverlayRevision) {
            return false
        }
        val bytes = runCatching { MisaRinCanvasBridge.nativeOverlayJson() }.getOrNull() ?: return false
        if (bytes.isEmpty()) return false
        // Skip UTF-8 decoding and JSONObject tree construction when payload bytes are unchanged.
        if (!force && hasOverlay && preloadedOvRev == null) {
            val prev = lastOverlayJsonBytes
            if (prev != null && prev.size == bytes.size && prev.contentEquals(bytes)) {
                return false
            }
        }
        lastOverlayJsonBytes = bytes
        val parsed = parseOverlayJson(bytes)
        if (parsed) {
            hasOverlay = true
            if (preloadedOvRev != null) {
                lastOverlayRevision = preloadedOvRev
            }
        }
        return parsed
    }

    private fun parseOverlayJson(bytes: ByteArray): Boolean {
        val json = runCatching { JSONObject(bytes.decodeToString()) }.getOrNull() ?: return false
        val view = json.optJSONObject("view")
        val cursor = json.optJSONObject("cursor")
        val persp = json.optJSONObject("perspective")

        val activeTool = if (!json.isNull("active_tool")) {
            json.optString("active_tool", "pen").ifEmpty { "pen" }
        } else {
            "pen"
        }
        val cursorKind = when {
            !json.isNull("cursor_kind") -> json.optString("cursor_kind", "brush").ifEmpty { "brush" }
            cursor != null && !cursor.isNull("kind") -> cursor.optString("kind", "brush").ifEmpty { "brush" }
            else -> "brush"
        }

        val polys = mutableListOf<List<Pair<Double, Double>>>()
        val rawPolys = json.optJSONArray("selection_polygons")
        if (rawPolys != null) {
            for (i in 0 until rawPolys.length()) {
                val pts = parsePt2List(rawPolys.optJSONArray(i))
                if (pts.size >= 2) polys.add(pts)
            }
        }

        val rawSelFillAlpha = json.optDouble("selection_fill_alpha", 0.0)
        val selectionFillAlpha = if (rawSelFillAlpha.isFinite() && rawSelFillAlpha > 0.0) {
            rawSelFillAlpha.toFloat().coerceIn(0f, 1f)
        } else {
            0f
        }

        val selPreviewObj = json.optJSONObject("selection_preview")
        val selectionPreview = selPreviewObj?.let { sp ->
            SelectionPreviewData(
                shape = sp.optString("shape", "rectangle"),
                additive = sp.optBoolean("additive", false),
                subtract = sp.optBoolean("subtract", false),
                fill = sp.optBoolean("fill", true),
                closed = sp.optBoolean("closed", true),
                bounds = parseRect4(sp.optJSONArray("bounds")) ?: doubleArrayOf(0.0, 0.0, 0.0, 0.0),
                points = parsePt2List(sp.optJSONArray("points")),
                hover = parsePt2(sp.optJSONArray("hover")),
            )
        }

        val shapePreviewObj = json.optJSONObject("shape_preview")
        val shapePreview = shapePreviewObj?.let { sp ->
            ShapePreviewData(
                variant = sp.optString("variant", "rectangle"),
                filled = sp.optBoolean("filled", false),
                strokeWidth = sp.optDouble("stroke_width", 2.0),
                colorArgb = sp.optLong("color_argb", 0xFF000000L).toInt(),
                start = parsePt2(sp.optJSONArray("start")) ?: Pair(0.0, 0.0),
                end = parsePt2(sp.optJSONArray("end")) ?: Pair(0.0, 0.0),
                points = parsePt2List(sp.optJSONArray("points")),
            )
        }

        val pLines = mutableListOf<PerspectiveLineData>()
        val pHandles = mutableListOf<Pair<Double, Double>>()
        val pVisible = persp?.optBoolean("visible", false) ?: false
        if (pVisible && persp != null) {
            val lArr = persp.optJSONArray("lines")
            if (lArr != null) {
                for (i in 0 until lArr.length()) {
                    val l = lArr.optJSONObject(i) ?: continue
                    pLines.add(
                        PerspectiveLineData(
                            x0 = l.optDouble("x0"),
                            y0 = l.optDouble("y0"),
                            x1 = l.optDouble("x1"),
                            y1 = l.optDouble("y1"),
                            isHorizon = l.optBoolean("is_horizon", false),
                        ),
                    )
                }
            }
            val hArr = persp.optJSONArray("handles")
            if (hArr != null) {
                for (i in 0 until hArr.length()) {
                    val hObj = hArr.optJSONObject(i) ?: continue
                    pHandles.add(Pair(hObj.optDouble("x"), hObj.optDouble("y")))
                }
            }
        }

        val symObj = json.optJSONObject("symmetry")
        val symVisible = symObj?.optBoolean("visible", false) ?: false
        val symLines = mutableListOf<SymmetryLineData>()
        var symAxisX = 0.0
        var symAxisY = 0.0
        var symHasAxis = false
        if (symVisible && symObj != null) {
            if (symObj.has("axisX") && symObj.has("axisY")) {
                val ax = symObj.optDouble("axisX", Double.NaN)
                val ay = symObj.optDouble("axisY", Double.NaN)
                if (ax.isFinite() && ay.isFinite()) {
                    symAxisX = ax
                    symAxisY = ay
                    symHasAxis = true
                }
            }
            val sArr = symObj.optJSONArray("lines")
            if (sArr != null) {
                for (i in 0 until sArr.length()) {
                    val l = sArr.optJSONObject(i) ?: continue
                    symLines.add(
                        SymmetryLineData(
                            x0 = l.optDouble("x0"),
                            y0 = l.optDouble("y0"),
                            x1 = l.optDouble("x1"),
                            y1 = l.optDouble("y1"),
                        ),
                    )
                }
            }
        }

        val perspPenObj = json.optJSONObject("perspective_pen_preview")
        val perspectivePenPreview = perspPenObj?.let { pp ->
            val anchor = parsePt2(pp.optJSONArray("anchor"))
            val target = parsePt2(pp.optJSONArray("target"))
            val snapped = parsePt2(pp.optJSONArray("snapped"))
            if (anchor != null && target != null && snapped != null) {
                PerspectivePenPreviewData(
                    anchor = anchor,
                    target = target,
                    snapped = snapped,
                    valid = pp.optBoolean("valid", false),
                )
            } else {
                null
            }
        }

        val bucketPlaidObj = json.optJSONObject("bucket_plaid_drag_preview")
        val bucketPlaidDragPreview = bucketPlaidObj?.let { bp ->
            if (!bp.isNull("origin_x") && !bp.isNull("origin_y")) {
                val ox = bp.optDouble("origin_x", Double.NaN)
                val oy = bp.optDouble("origin_y", Double.NaN)
                if (ox.isFinite() && oy.isFinite()) {
                    val rawCx = bp.optDouble("current_x", ox)
                    val rawCy = bp.optDouble("current_y", oy)
                    val rawAngle = bp.optDouble("angle_deg", 0.0)
                    val rawTile = bp.optDouble("tile_size", 64.0)
                    BucketPlaidDragPreviewData(
                        origin = ox to oy,
                        current = (if (rawCx.isFinite()) rawCx else ox) to (if (rawCy.isFinite()) rawCy else oy),
                        angleDeg = if (rawAngle.isFinite()) rawAngle else 0.0,
                        tileSize = max(1.0, if (rawTile.isFinite()) rawTile else 64.0),
                        dragged = bp.optBoolean("dragged", false),
                        scaleUnlocked = bp.optBoolean("scale_unlocked", false),
                    )
                } else {
                    null
                }
            } else {
                null
            }
        }

        val ftCorners = mutableListOf<Pair<Double, Double>>()
        val ftHandles = mutableListOf<Triple<Double, Double, Boolean>>()
        val crop = mutableListOf<DoubleArray>()
        json.optJSONArray("crop")?.let { rows ->
            for (i in 0 until rows.length()) {
                val item = rows.optJSONArray(i) ?: continue
                if (item.length() == 6) crop.add(DoubleArray(6) { item.optDouble(it) })
            }
        }

        val ft = json.optJSONObject("free_transform")
        if (ft != null && ft.optBoolean("active", false)) {
            ftCorners.addAll(parsePt2List(ft.optJSONArray("corners")))
            val hArr = ft.optJSONArray("handles")
            if (hArr != null) {
                for (i in 0 until hArr.length()) {
                    val hObj = hArr.optJSONObject(i) ?: continue
                    ftHandles.add(
                        Triple(
                            hObj.optDouble("x"),
                            hObj.optDouble("y"),
                            hObj.optString("kind") == "Rotation",
                        ),
                    )
                }
            }
        }

        val cPts = mutableListOf<Pair<Double, Double>>()
        val rawCurve = json.optJSONArray("curve_points")
        if (rawCurve != null) {
            for (i in 0 until rawCurve.length()) {
                val pt = rawCurve.optJSONObject(i) ?: continue
                cPts.add(Pair(pt.optDouble("x"), pt.optDouble("y")))
            }
        }

        val curvePenObj = json.optJSONObject("curve_pen")
        val curvePen = if (curvePenObj != null) {
            CurvePenData(
                active = curvePenObj.optBoolean("active", false),
                placing = curvePenObj.optBoolean("placing", false),
                anchor = parsePt2(curvePenObj.optJSONArray("anchor")),
                end = parsePt2(curvePenObj.optJSONArray("end")),
                control = parsePt2(curvePenObj.optJSONArray("control")),
                previewPoints = parsePt2List(curvePenObj.optJSONArray("preview_points")),
            )
        } else {
            CurvePenData()
        }

        val vectorPenObj = json.optJSONObject("vector_pen")
        val vectorPen = if (vectorPenObj != null) {
            val vpAnchors = mutableListOf<VectorPenAnchorData>()
            val rawAnchors = vectorPenObj.optJSONArray("anchors")
            if (rawAnchors != null) {
                for (i in 0 until rawAnchors.length()) {
                    val aObj = rawAnchors.optJSONObject(i) ?: continue
                    val pos = parsePt2(aObj.optJSONArray("pos")) ?: continue
                    vpAnchors.add(
                        VectorPenAnchorData(
                            pos = pos,
                            handleIn = if (!aObj.isNull("in")) parsePt2(aObj.optJSONArray("in")) else null,
                            handleOut = if (!aObj.isNull("out")) parsePt2(aObj.optJSONArray("out")) else null,
                            selected = aObj.optBoolean("selected", false),
                        )
                    )
                }
            }
            val hoverKind = if (!vectorPenObj.isNull("hover_kind")) {
                vectorPenObj.optString("hover_kind", "none").ifEmpty { "none" }
            } else {
                "none"
            }
            val selectedIdx = if (!vectorPenObj.isNull("selected")) {
                vectorPenObj.optInt("selected", -1).takeIf { it >= 0 }
            } else {
                null
            }
            VectorPenData(
                active = vectorPenObj.optBoolean("active", false),
                closed = vectorPenObj.optBoolean("closed", false),
                selected = selectedIdx,
                anchors = vpAnchors,
                curvePoints = parsePt2List(vectorPenObj.optJSONArray("curve_points")),
                rubberPoints = parsePt2List(vectorPenObj.optJSONArray("rubber_points")),
                hoverKind = hoverKind,
                hoverPoint = if (!vectorPenObj.isNull("hover_point")) {
                    parsePt2(vectorPenObj.optJSONArray("hover_point"))
                } else {
                    null
                },
            )
        } else {
            VectorPenData()
        }

        val textHover = json.optJSONObject("text_hover")?.let { th ->
            val bounds = parseRect4(th.optJSONArray("bounds"))
            val corners = parsePt2List(th.optJSONArray("corners")).takeIf { it.size == 4 } ?: emptyList()
            if (bounds == null && corners.isEmpty()) {
                null
            } else {
                val safeBounds = bounds ?: doubleArrayOf(
                    corners.minOf { it.first },
                    corners.minOf { it.second },
                    corners.maxOf { it.first },
                    corners.maxOf { it.second },
                )
                TextHoverData(bounds = safeBounds, corners = corners)
            }
        }

        val textPreviewObj = json.optJSONObject("text_preview")
        val textPreview = textPreviewObj?.takeIf { it.optBoolean("active", false) }?.let { tp ->
            val origin = parsePt2(tp.optJSONArray("origin")) ?: Pair(0.0, 0.0)
            val bounds = parseRect4(tp.optJSONArray("bounds"))
                ?: doubleArrayOf(origin.first, origin.second, origin.first + 48.0, origin.second + 24.0)
            val corners = parsePt2List(tp.optJSONArray("corners")).takeIf { it.size == 4 } ?: emptyList()
            val caret = parseSeg2(tp.optJSONArray("caret"))
            val selQuads = mutableListOf<List<Pair<Double, Double>>>()
            val rawSelQuads = tp.optJSONArray("selection_quads")
            if (rawSelQuads != null) {
                for (i in 0 until rawSelQuads.length()) {
                    val q = parsePt2List(rawSelQuads.optJSONArray(i))
                    if (q.size == 4) selQuads.add(q)
                }
            }
            val preeditUnderlines = mutableListOf<Pair<Pair<Double, Double>, Pair<Double, Double>>>()
            val rawUnderlines = tp.optJSONArray("preedit_underlines")
            if (rawUnderlines != null) {
                for (i in 0 until rawUnderlines.length()) {
                    val seg = parseSeg2(rawUnderlines.optJSONArray(i))
                    if (seg != null) preeditUnderlines.add(seg)
                }
            }
            val textHandles = mutableListOf<TextHandleData>()
            val rawHandles = tp.optJSONArray("handles")
            if (rawHandles != null) {
                for (i in 0 until rawHandles.length()) {
                    val hObj = rawHandles.optJSONObject(i) ?: continue
                    val kind = hObj.optString("kind", "")
                    val pos = parsePt2(hObj.optJSONArray("pos"))
                    if (kind.isNotEmpty() && pos != null) {
                        textHandles.add(TextHandleData(kind = kind, pos = pos))
                    }
                }
            }
            val hoverCursor = if (!tp.isNull("hover_cursor")) {
                tp.optString("hover_cursor", "ibeam").ifEmpty { "ibeam" }
            } else {
                "ibeam"
            }
            TextPreviewData(
                active = true,
                sessionSeq = tp.optLong("session_seq", 0L),
                origin = origin,
                bounds = bounds,
                corners = corners,
                caret = caret,
                selectionQuads = selQuads,
                preeditUnderlines = preeditUnderlines,
                handles = textHandles,
                hoverCursor = hoverCursor,
                isBoxMode = tp.optBoolean("is_box_mode", false),
                rotationDeg = tp.optDouble("rotation_deg", 0.0),
                hasPreedit = tp.optBoolean("has_preedit", false),
                hasSelection = tp.optBoolean("has_selection", false),
                creatingBox = if (tp.isNull("creating_box")) null else parseRect4(tp.optJSONArray("creating_box")),
                caretRev = tp.optLong("caret_rev", 0L),
                vertical = tp.optBoolean("vertical", false),
            )
        }

        val ovW = json.optInt("canvas_width", 0)
        val ovH = json.optInt("canvas_height", 0)
        if (ovW > 0 && ovH > 0) {
            canvasWidth = ovW
            canvasHeight = ovH
        }

        overlay = OverlayState(
            activeTool = activeTool,
            cursorKind = cursorKind,
            zoom = max(0.05, view?.optDouble("zoom", overlay.zoom) ?: overlay.zoom),
            panX = view?.optDouble("pan_x", overlay.panX) ?: overlay.panX,
            panY = view?.optDouble("pan_y", overlay.panY) ?: overlay.panY,
            rotationDeg = view?.optDouble("rotation_deg", overlay.rotationDeg) ?: overlay.rotationDeg,
            pixelGridVisible = view?.optBoolean("pixel_grid_visible", false) ?: false,
            mirrorPreview = view?.optBoolean("mirror_preview", false) ?: false,
            cursorResizing = cursor?.optBoolean("resizing", false) ?: false,
            cursorVisible = cursor?.optBoolean("visible", false) ?: false,
            cursorX = cursor?.optDouble("x", 0.0) ?: 0.0,
            cursorY = cursor?.optDouble("y", 0.0) ?: 0.0,
            cursorDiameter = cursor?.optDouble("diameter", 8.0) ?: 8.0,
            selectionPolygons = polys,
            selectionFillAlpha = selectionFillAlpha,
            selectionPreview = selectionPreview,
            shapePreview = shapePreview,
            perspectiveVisible = pVisible,
            perspectiveLines = pLines,
            perspectiveHandles = pHandles,
            symmetryVisible = symVisible,
            symmetryAxisX = symAxisX,
            symmetryAxisY = symAxisY,
            symmetryHasAxis = symHasAxis,
            symmetryLines = symLines,
            perspectivePenPreview = perspectivePenPreview,
            bucketPlaidDragPreview = bucketPlaidDragPreview,
            crop = crop,
            freeTransformCorners = ftCorners,
            freeTransformHandles = ftHandles,
            curvePoints = cPts,
            curvePen = curvePen,
            vectorPen = vectorPen,
            textHover = textHover,
            textPreview = textPreview,
        )
        return true
    }

    fun viewToCanvas(pos: Offset, viewSize: IntSize, rulerPx: Float): Pair<Double, Double> {
        val ov = overlay
        val r = rulerPx.toDouble()
        val paintW = max(1.0, viewSize.width - r)
        val paintH = max(1.0, viewSize.height - r)
        val cx = r + paintW * 0.5 + ov.panX
        val cy = r + paintH * 0.5 + ov.panY
        val dx = pos.x - cx
        val dy = pos.y - cy
        val rad = -ov.rotationDeg * PI / 180.0
        val cosR = cos(rad)
        val sinR = sin(rad)
        val invZ = 1.0 / max(0.05, ov.zoom)
        val rx = (dx * cosR - dy * sinR) * invZ
        val ry = (dx * sinR + dy * cosR) * invZ
        var x = rx + canvasWidth * 0.5
        val y = ry + canvasHeight * 0.5
        if (ov.mirrorPreview) {
            x = canvasWidth - x
        }
        return Pair(x, y)
    }

    fun canvasToView(px: Double, py: Double, viewSize: Size, rulerPx: Float): Offset {
        val ov = overlay
        val r = rulerPx.toDouble()
        val paintW = max(1.0, viewSize.width - r)
        val paintH = max(1.0, viewSize.height - r)
        val lx = if (ov.mirrorPreview) (canvasWidth - px) else px
        val ox = (lx - canvasWidth * 0.5) * ov.zoom
        val oy = (py - canvasHeight * 0.5) * ov.zoom
        val rad = ov.rotationDeg * PI / 180.0
        val cosR = cos(rad)
        val sinR = sin(rad)
        val vx = r + paintW * 0.5 + ov.panX + (ox * cosR - oy * sinR)
        val vy = r + paintH * 0.5 + ov.panY + (ox * sinR + oy * cosR)
        return Offset(vx.toFloat(), vy.toFloat())
    }
}

private const val FILTER_TIER_NEAREST = 0
private const val FILTER_TIER_BILINEAR = 1
private const val FILTER_TIER_TRILINEAR_MIPMAP = 2

private fun resolveCanvasFilterTier(
    mode: Int,
    effectiveScale: Double,
    cw: Int,
    ch: Int,
    rotationDeg: Double,
): Int {
    if (mode == 2) return FILTER_TIER_NEAREST
    val rot = if (rotationDeg.isFinite()) rotationDeg else 0.0
    val rotRem = ((rot % 90.0) + 90.0) % 90.0
    val isOrthogonal = rotRem < 0.05 || rotRem > 89.95
    val isExactOneToOne = isOrthogonal && abs(effectiveScale - 1.0) < 0.01
    if (mode == 0 && max(cw, ch) <= 512) return FILTER_TIER_NEAREST
    if (effectiveScale >= 2.0) return FILTER_TIER_NEAREST
    if (isExactOneToOne) return FILTER_TIER_NEAREST
    if (effectiveScale < 1.0) return FILTER_TIER_TRILINEAR_MIPMAP
    return FILTER_TIER_BILINEAR
}

private fun selectRulerStep(zoom: Double, density: Float): Double {
    val steps = doubleArrayOf(
        1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 400.0, 500.0, 800.0, 1000.0, 2000.0,
        4000.0, 8000.0,
    )
    val minSpacingPx = 72.0 * density.coerceAtLeast(1f)
    val safeZ = max(0.05, zoom)
    for (s in steps) {
        if (s * safeZ >= minSpacingPx) return s
    }
    return 8000.0
}

private fun interpolateNeutralGray(brightness: Double, anchors: IntArray): Int {
    val b = if (brightness.isFinite()) brightness.coerceIn(0.0, 1.0) else 0.50
    val knots = doubleArrayOf(0.0, 0.25, 0.50, 0.80, 1.0)
    val i0 = when {
        b <= knots[1] -> 0
        b <= knots[2] -> 1
        b <= knots[3] -> 2
        else -> 3
    }
    val i1 = i0 + 1
    val span = knots[i1] - knots[i0]
    val t = if (span <= 0.0) 0.0 else ((b - knots[i0]) / span).coerceIn(0.0, 1.0)
    return (anchors[i0] + (anchors[i1] - anchors[i0]) * t).roundToInt().coerceIn(0, 255)
}

private fun neutralGrayColor(v: Int): Color {
    val c = v.coerceIn(0, 255)
    return Color((0xFF shl 24) or (c shl 16) or (c shl 8) or c)
}

private fun neutralGrayArgb(v: Int): Int {
    val c = v.coerceIn(0, 255)
    return (0xFF shl 24) or (c shl 16) or (c shl 8) or c
}

private data class CanvasChrome(
    val backdrop: Int,
    val paperBorder: Int,
    val rulerBg: Int,
    val rulerBorder: Int,
    val rulerMajor: Int,
    val rulerMinor: Int,
    val rulerText: Int,
) {
    companion object {
        private fun gray(v: Int): Int = neutralGrayArgb(v)

        private fun mix(a: Int, b: Int, t: Double): Int {
            val clampedT = t.coerceIn(0.0, 1.0)
            fun channel(shift: Int): Int {
                val x = (a ushr shift) and 0xFF
                val y = (b ushr shift) and 0xFF
                return (x + (y - x) * clampedT).roundToInt().coerceIn(0, 255)
            }
            return (0xFF shl 24) or (channel(16) shl 16) or (channel(8) shl 8) or channel(0)
        }

        private fun over(fg: Color, bg: Int): Int =
            mix(bg, fg.toArgb(), fg.alpha.toDouble().coerceIn(0.0, 1.0))

        fun neutral(dark: Boolean, canvasGray: Int, rulerGray: Int): CanvasChrome = if (dark) {
            CanvasChrome(
                backdrop = gray(canvasGray),
                paperBorder = gray(canvasGray + 46),
                rulerBg = gray(rulerGray),
                rulerBorder = gray(rulerGray + 36),
                rulerMajor = gray(rulerGray + 64),
                rulerMinor = gray(rulerGray + 30),
                rulerText = gray(rulerGray + 128),
            )
        } else {
            CanvasChrome(
                backdrop = 0xFFECECEF.toInt(),
                paperBorder = 0xFFBCBCC6.toInt(),
                rulerBg = 0xFFE5E5E9.toInt(),
                rulerBorder = 0xFFBCBCC6.toInt(),
                rulerMajor = 0xFF8E8E98.toInt(),
                rulerMinor = 0xFFB8B8C2.toInt(),
                rulerText = 0xFF52525C.toInt(),
            )
        }

        fun fromTheme(theme: Theme): CanvasChrome {
            val dark = theme.dark
            val baseBg = if (dark) 0xFF1E1F25.toInt() else 0xFFF7F7FA.toInt()
            val canvasSurface = over(theme.role("surface.canvas"), baseBg)
            val panel = over(theme.role("surface.panel"), canvasSurface)
            val accent = over(theme.role("accent"), panel)
            val border = over(theme.role("control.border"), panel)
            val textPrimary = over(theme.role("text.primary"), panel)
            val backdrop = mix(panel, accent, if (dark) 0.06 else 0.05)
            val rulerBg = mix(panel, textPrimary, if (dark) 0.12 else 0.07)
            val text = over(theme.role("text.secondary"), rulerBg)
            val paperBorder = mix(border, text, 0.15)
            return CanvasChrome(
                backdrop = backdrop,
                paperBorder = paperBorder,
                rulerBg = rulerBg,
                rulerBorder = paperBorder,
                rulerMajor = mix(rulerBg, text, 0.55),
                rulerMinor = mix(rulerBg, paperBorder, 0.82),
                rulerText = text,
            )
        }
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    androidx.compose.runtime.SideEffect {
        setBernTooltipsEnabled(props.showTooltips)
    }
    val holder = remember { CanvasSurfaceHolder() }
    val sprayState = remember { SprayTickState() }
    val uiTouchGuard = remember { UiTouchGuardState() }
    val singleFingerDoubleTap = remember { SingleFingerDoubleTapState() }
    uiTouchGuard.blockUiTouchWhileDrawing = props.blockUiTouchWhileDrawing
    val screenLoc = remember { IntArray(2) }
    val windowLoc = remember { IntArray(2) }
    val density = LocalDensity.current
    val context = LocalContext.current
    val view = LocalView.current
    val clipboard = remember(context) {
        runCatching { context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager }.getOrNull()
    }
    val focusManager = LocalFocusManager.current
    val keyboardController = LocalSoftwareKeyboardController.current
    val imeFocusRequester = remember { FocusRequester() }
    val rulerPx = with(density) { 18.dp.toPx() }
    val rulerFontPx = with(density) { 8.5.dp.toPx() }
    val cornerFontPx = with(density) { 8.dp.toPx() }
    val darkCanvasGray = interpolateNeutralGray(props.darkBrightness, intArrayOf(0x14, 0x1E, 0x28, 0x34, 0x3C))
    val darkRulerGray = interpolateNeutralGray(props.darkBrightness, intArrayOf(0x1C, 0x27, 0x32, 0x3F, 0x48))
    val chrome = if (props.systemDynamicColor) {
        CanvasChrome.fromTheme(theme)
    } else {
        CanvasChrome.neutral(theme.dark, darkCanvasGray, darkRulerGray)
    }
    val rulerTextArgb = chrome.rulerText
    val rulerPaint = remember(rulerFontPx, rulerTextArgb) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            typeface = Typeface.MONOSPACE
            textSize = rulerFontPx
            color = rulerTextArgb
        }
    }
    val cornerPaint = remember(cornerFontPx, rulerTextArgb) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            typeface = Typeface.MONOSPACE
            textSize = cornerFontPx
            color = rulerTextArgb
        }
    }
    var frameCounter by remember { mutableLongStateOf(0L) }
    var marchingPhase by remember { mutableFloatStateOf(0f) }
    var viewSize by remember { mutableStateOf(IntSize(1, 1)) }
    var hoverViewPos by remember { mutableStateOf<Offset?>(null) }
    var liveBrushCursorDiam by remember { mutableStateOf(0.0) }
    var spacePressed by remember { mutableStateOf(false) }

    // Direct canvas text editing, 0.53s caret blink & transparent IME proxy state
    var caretVisible by remember { mutableStateOf(true) }
    var lastCaretBlinkNanos by remember { mutableLongStateOf(System.nanoTime()) }
    var textEditingActive by remember { mutableStateOf(false) }
    var activeTextSessionSeq by remember { mutableLongStateOf(0L) }
    var lastTextCaretRev by remember { mutableLongStateOf(-1L) }
    var imeFieldValue by remember {
        mutableStateOf(TextFieldValue(text = IME_SENTINEL, selection = TextRange(IME_SENTINEL.length)))
    }
    var imeHasPreedit by remember { mutableStateOf(false) }
    var imeCommittedPrefixLen by remember { mutableStateOf(0) }
    var lastTextTapMs by remember { mutableStateOf(0.0) }
    var lastTextTapPos by remember { mutableStateOf(Offset.Zero) }
    var textTapCount by remember { mutableStateOf(0) }

    val latestProps by rememberUpdatedState(props)
    val latestActions by rememberUpdatedState(actions)

    fun syncAfterTextMutation(changed: Boolean) {
        caretVisible = true
        lastCaretBlinkNanos = System.nanoTime()
        if (changed) {
            holder.syncIfNeeded(force = false)
            val tp = holder.overlay.textPreview
            val editing = tp?.active == true && MisaRinCanvasBridge.textIsEditing()
            textEditingActive = editing
            if (editing && tp != null) {
                activeTextSessionSeq = tp.sessionSeq
                lastTextCaretRev = tp.caretRev
            }
        }
        frameCounter++
    }

    // Automatically focus the transparent IME proxy and open the soft keyboard when text editing
    // starts, and clear focus / dismiss the keyboard when text editing ends.
    LaunchedEffect(textEditingActive, activeTextSessionSeq) {
        if (textEditingActive) {
            spacePressed = false
            imeHasPreedit = false
            imeCommittedPrefixLen = 0
            imeFieldValue = TextFieldValue(
                text = IME_SENTINEL,
                selection = TextRange(IME_SENTINEL.length),
            )
            runCatching { imeFocusRequester.requestFocus() }
            keyboardController?.show()
        } else {
            if (imeHasPreedit) {
                imeHasPreedit = false
                MisaRinCanvasBridge.textClearPreedit()
            }
            imeCommittedPrefixLen = 0
            imeFieldValue = TextFieldValue(
                text = IME_SENTINEL,
                selection = TextRange(IME_SENTINEL.length),
            )
            keyboardController?.hide()
            runCatching { focusManager.clearFocus(force = false) }
        }
    }

    // Sync on Bern prop revision changes (never overwrite authoritative overlay zoom/rotation).
    LaunchedEffect(
        props.revision,
        props.canvasWidth,
        props.canvasHeight,
        props.zoom,
        props.rotationDeg,
        props.mirrorPreview,
        props.monochromePreview,
        props.darkBrightness,
        props.showPixelGrid,
        props.canvasFilterMode,
    ) {
        if (props.canvasWidth > 0) holder.canvasWidth = props.canvasWidth.toInt()
        if (props.canvasHeight > 0) holder.canvasHeight = props.canvasHeight.toInt()
        if (holder.syncIfNeeded(force = true)) {
            val tp = holder.overlay.textPreview
            val editing = tp?.active == true && MisaRinCanvasBridge.textIsEditing()
            textEditingActive = editing
            if (editing && tp != null) {
                activeTextSessionSeq = tp.sessionSeq
                lastTextCaretRev = tp.caretRev
            }
            frameCounter++
        }
    }

    // Reset frame clock on lifecycle pause/stop/resume/dispose so background gaps never skew FPS.
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    var lifecycleResumed by remember {
        mutableStateOf(lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED))
    }
    DisposableEffect(lifecycle) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            when (event) {
                androidx.lifecycle.Lifecycle.Event.ON_RESUME -> {
                    lifecycleResumed = true
                    MisaRinCanvasBridge.resetFrameClock()
                }
                androidx.lifecycle.Lifecycle.Event.ON_PAUSE,
                androidx.lifecycle.Lifecycle.Event.ON_STOP -> {
                    lifecycleResumed = false
                    uiTouchGuard.drawingActive = false
                    uiTouchGuard.penHoverActive = false
                    singleFingerDoubleTap.reset()
                    MisaRinCanvasBridge.resetFrameClock()
                }
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            MisaRinCanvasBridge.resetFrameClock()
        }
    }

    // Intercept finger/palm touches landing on non-canvas UI while drawing, hovering a stylus
    // over the canvas, or during the post-stroke cooldown window. Stylus, eraser, and mouse
    // inputs are always forwarded untouched to the original Window.Callback.
    DisposableEffect(view, context) {
        val activity = view.context.findHostActivity() ?: context.findHostActivity()
        val window = activity?.window
        val delegate = window?.callback
        if (window == null || delegate == null) {
            onDispose { }
        } else {
            val wrapper = object : Window.Callback by delegate {
                private var blockedGestureActive = false

                override fun dispatchTouchEvent(event: MotionEvent?): Boolean {
                    if (event == null) {
                        return delegate.dispatchTouchEvent(null)
                    }
                    val action = event.actionMasked
                    val idx = event.actionIndex.coerceIn(0, (event.pointerCount - 1).coerceAtLeast(0))
                    val tool = if (event.pointerCount > 0) {
                        event.getToolType(idx)
                    } else {
                        MotionEvent.TOOL_TYPE_UNKNOWN
                    }
                    val isFinger = tool == MotionEvent.TOOL_TYPE_FINGER ||
                        tool == MotionEvent.TOOL_TYPE_UNKNOWN

                    if (!isFinger) {
                        if (action == MotionEvent.ACTION_DOWN) {
                            blockedGestureActive = false
                        }
                        return delegate.dispatchTouchEvent(event)
                    }

                    if (action == MotionEvent.ACTION_DOWN) {
                        blockedGestureActive = false
                        if (uiTouchGuard.isGuardActiveNow() &&
                            !uiTouchGuard.isPointInsideCanvas(event.rawX, event.rawY)
                        ) {
                            blockedGestureActive = true
                            return true
                        }
                        return delegate.dispatchTouchEvent(event)
                    }

                    if (blockedGestureActive) {
                        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                            blockedGestureActive = false
                        }
                        return true
                    }

                    return delegate.dispatchTouchEvent(event)
                }
            }
            window.callback = wrapper
            onDispose {
                if (window.callback === wrapper) {
                    window.callback = delegate
                }
            }
        }
    }

    // 60-120Hz Choreographer dirty-frame, 0.53s caret blink & continuous spray tick polling loop.
    LaunchedEffect(Unit) {
        MisaRinCanvasBridge.setRenderBackend("Android", "Compose Canvas (ImageBitmap)")
        while (true) {
            withFrameNanos { frameTimeNanos ->
                if (lifecycleResumed) {
                    MisaRinCanvasBridge.nativeFrameTick(frameTimeNanos / 1_000_000.0)
                }
                var sprayDirty = false
                if (sprayState.active && (holder.overlay.activeTool == "spray" || holder.overlay.activeTool == "scatter")) {
                    val nowMs = System.nanoTime() / 1_000_000.0
                    val tickRes = MisaRinCanvasBridge.sprayTick(nowMs)
                    if (tickRes != null) {
                        if (tickRes != 0) sprayDirty = true
                    } else if (nowMs - sprayState.lastFallbackMs >= 45.0) {
                        // Compatible stationary-hold fallback when `nativeSprayTick` JNI is absent.
                        sprayState.lastFallbackMs = nowMs
                        val fallbackRes = runCatching {
                            MisaRinCanvasBridge.nativePointerEvent(
                                PTR_MOVE,
                                sprayState.canvasX,
                                sprayState.canvasY,
                                sprayState.pressure,
                                0.0,
                                0.0,
                                sprayState.deviceType,
                                0,
                                nowMs,
                            )
                        }.getOrDefault(0)
                        if (fallbackRes != 0) sprayDirty = true
                    }
                }
                val dirty = holder.syncIfNeeded(force = false) || sprayDirty
                val hasAnts = holder.overlay.selectionPolygons.isNotEmpty() ||
                    holder.overlay.selectionPreview != null
                if (hasAnts) {
                    marchingPhase = (marchingPhase + 0.5f) % 12f
                }

                var caretDirty = false
                val tp = holder.overlay.textPreview
                val editing = tp?.active == true && MisaRinCanvasBridge.textIsEditing()
                if (editing != textEditingActive) {
                    textEditingActive = editing
                    if (editing && tp != null) {
                        spacePressed = false
                        activeTextSessionSeq = tp.sessionSeq
                        lastTextCaretRev = tp.caretRev
                        caretVisible = true
                        lastCaretBlinkNanos = frameTimeNanos
                        caretDirty = true
                    } else {
                        if (!caretVisible) {
                            caretVisible = true
                            caretDirty = true
                        }
                    }
                } else if (editing && tp != null) {
                    if (tp.sessionSeq != activeTextSessionSeq || tp.caretRev != lastTextCaretRev) {
                        activeTextSessionSeq = tp.sessionSeq
                        lastTextCaretRev = tp.caretRev
                        if (!caretVisible) caretDirty = true
                        caretVisible = true
                        lastCaretBlinkNanos = frameTimeNanos
                    } else if (tp.hasSelection && !tp.hasPreedit) {
                        if (!caretVisible) {
                            caretVisible = true
                            caretDirty = true
                        }
                        lastCaretBlinkNanos = frameTimeNanos
                    } else if (frameTimeNanos - lastCaretBlinkNanos >= CARET_BLINK_INTERVAL_NS) {
                        caretVisible = !caretVisible
                        lastCaretBlinkNanos = frameTimeNanos
                        caretDirty = true
                    }
                } else if (!caretVisible) {
                    caretVisible = true
                    caretDirty = true
                }

                if (dirty || hasAnts || caretDirty) {
                    frameCounter++
                }
            }
        }
    }

    fun handleCanvasKeyEvent(ev: KeyEvent, fromImeProxy: Boolean): Boolean {
        val editing = MisaRinCanvasBridge.textIsEditing()
        if (editing) {
            if (ev.type != KeyEventType.KeyDown) {
                if (ev.key == Key.Spacebar && spacePressed) {
                    spacePressed = false
                }
                return false
            }
            val shift = ev.isShiftPressed
            val alt = ev.isAltPressed
            val ctrl = ev.isCtrlPressed
            val meta = ev.isMetaPressed
            val primaryMod = ctrl || meta
            var mods = 0
            if (shift) mods = mods or MOD_SHIFT
            if (alt) mods = mods or MOD_ALT
            if (ctrl) mods = mods or MOD_CTRL
            if (meta) mods = mods or MOD_CMD

            val preeditActive = imeHasPreedit || (holder.overlay.textPreview?.hasPreedit == true)
            // During active IME composition, let the IME consume navigation / Space / Enter / Backspace / Esc.
            if (preeditActive && !primaryMod) {
                return false
            }

            // Spacebar: never hijack for Hand pan while editing text.
            if (ev.key == Key.Spacebar && !primaryMod && !alt) {
                if (fromImeProxy) {
                    return false
                }
                syncAfterTextMutation(MisaRinCanvasBridge.textInsert(" "))
                return true
            }

            // Keypad Enter commits text session
            if (ev.key == Key.NumPadEnter && !shift && !alt) {
                syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_COMMIT, mods))
                return true
            }

            // Ctrl/Meta + Alt + Arrow -> letter spacing / line height
            if (primaryMod && alt) {
                val spacingAction = when (ev.key) {
                    Key.DirectionLeft -> TEXT_ACTION_DECREASE_LETTER_SPACING
                    Key.DirectionRight -> TEXT_ACTION_INCREASE_LETTER_SPACING
                    Key.DirectionUp -> TEXT_ACTION_DECREASE_LINE_HEIGHT
                    Key.DirectionDown -> TEXT_ACTION_INCREASE_LINE_HEIGHT
                    else -> 0
                }
                if (spacingAction != 0) {
                    syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(spacingAction, mods))
                    return true
                }
            }

            // Ctrl / Meta editing, clipboard & style shortcuts
            if (primaryMod && !alt) {
                if (ev.key == Key.Enter || ev.key == Key.NumPadEnter) {
                    syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_COMMIT, mods))
                    return true
                }
                if (shift) {
                    val shiftAction = when (ev.key) {
                        Key.Z -> TEXT_ACTION_REDO
                        Key.Comma -> TEXT_ACTION_DECREASE_FONT_SIZE
                        Key.Period -> TEXT_ACTION_INCREASE_FONT_SIZE
                        else -> 0
                    }
                    if (shiftAction != 0) {
                        syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(shiftAction, mods))
                        return true
                    }
                } else {
                    when (ev.key) {
                        Key.A -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_SELECT_ALL, mods))
                            return true
                        }
                        Key.Z -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_UNDO, mods))
                            return true
                        }
                        Key.Y -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_REDO, mods))
                            return true
                        }
                        Key.B -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_TOGGLE_BOLD, mods))
                            return true
                        }
                        Key.I -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_TOGGLE_ITALIC, mods))
                            return true
                        }
                        Key.U -> {
                            syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_TOGGLE_UNDERLINE, mods))
                            return true
                        }
                        Key.C -> {
                            val copied = MisaRinCanvasBridge.textCopySelection(cut = false)
                            if (!copied.isNullOrEmpty()) {
                                runCatching {
                                    clipboard?.setPrimaryClip(ClipData.newPlainText(null, copied))
                                }
                            }
                            syncAfterTextMutation(false)
                            return true
                        }
                        Key.X -> {
                            val cutText = MisaRinCanvasBridge.textCopySelection(cut = true)
                            if (!cutText.isNullOrEmpty()) {
                                runCatching {
                                    clipboard?.setPrimaryClip(ClipData.newPlainText(null, cutText))
                                }
                            }
                            syncAfterTextMutation(cutText != null)
                            return true
                        }
                        Key.V -> {
                            val pasted = runCatching {
                                val clip = clipboard?.primaryClip
                                if (clip != null && clip.itemCount > 0) {
                                    clip.getItemAt(0)?.coerceToText(context)?.toString()
                                } else {
                                    null
                                }
                            }.getOrNull()
                            if (!pasted.isNullOrEmpty()) {
                                val normalized = pasted.replace("\r\n", "\n").replace("\r", "\n")
                                syncAfterTextMutation(MisaRinCanvasBridge.textInsert(normalized))
                            }
                            return true
                        }
                    }
                }
            }

            // Navigation & editing keys
            val navAction = when (ev.key) {
                Key.DirectionLeft -> TEXT_ACTION_LEFT
                Key.DirectionRight -> TEXT_ACTION_RIGHT
                Key.DirectionUp -> TEXT_ACTION_UP
                Key.DirectionDown -> TEXT_ACTION_DOWN
                Key.MoveHome -> if (primaryMod) TEXT_ACTION_DOC_START else TEXT_ACTION_HOME
                Key.MoveEnd -> if (primaryMod) TEXT_ACTION_DOC_END else TEXT_ACTION_END
                Key.Backspace -> TEXT_ACTION_BACKSPACE
                Key.Delete -> TEXT_ACTION_DELETE
                Key.Enter -> if (primaryMod) TEXT_ACTION_COMMIT else TEXT_ACTION_NEWLINE
                Key.Tab -> TEXT_ACTION_TAB
                Key.Escape -> TEXT_ACTION_CANCEL
                else -> 0
            }
            if (navAction != 0) {
                syncAfterTextMutation(MisaRinCanvasBridge.textKeyAction(navAction, mods))
                return true
            }

            // Hardware keyboard printable character fallback when Canvas itself holds focus
            if (!fromImeProxy && !primaryMod && !alt) {
                val cp = ev.utf16CodePoint
                if (cp >= 0x20 && cp != 0x7F) {
                    val str = String(Character.toChars(cp))
                    syncAfterTextMutation(MisaRinCanvasBridge.textInsert(str))
                    return true
                }
            }
            return false
        }

        if (ev.key == Key.Spacebar && !ev.isCtrlPressed && !ev.isAltPressed && !ev.isMetaPressed) {
            return when (ev.type) {
                KeyEventType.KeyDown -> {
                    spacePressed = true
                    true
                }
                KeyEventType.KeyUp -> {
                    if (spacePressed) {
                        spacePressed = false
                        runCatching {
                            MisaRinCanvasBridge.gestureAt(
                                GESTURE_PINCH_PAN_ROTATE,
                                1.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                0.0,
                                holder.overlay.zoom,
                            )
                        }
                        true
                    } else {
                        false
                    }
                }
                else -> false
            }
        }
        return false
    }

    Box(modifier = Modifier.fillMaxSize()) {
        // Transparent zero-interference BasicTextField focus proxy mounted ONLY while canvas text
        // editing is active so Android soft keyboard & CJK IME work seamlessly on top of Canvas.
        if (textEditingActive) {
            BasicTextField(
                value = imeFieldValue,
                onValueChange = { next ->
                    if (!MisaRinCanvasBridge.textIsEditing()) {
                        imeFieldValue = TextFieldValue(
                            text = IME_SENTINEL,
                            selection = TextRange(IME_SENTINEL.length),
                        )
                        imeHasPreedit = false
                        imeCommittedPrefixLen = 0
                        return@BasicTextField
                    }
                    val comp = next.composition
                    if (comp != null && !comp.collapsed) {
                        val safeStart = comp.start.coerceIn(0, next.text.length)
                        val safeEnd = comp.end.coerceIn(safeStart, next.text.length)
                        // Forward any newly committed prefix before the active composition range.
                        val rawPrefix = next.text.substring(0, safeStart).replace(IME_SENTINEL, "")
                        var mutated = false
                        if (rawPrefix.length > imeCommittedPrefixLen) {
                            val delta = rawPrefix.substring(imeCommittedPrefixLen)
                                .replace("\r\n", "\n")
                                .replace("\r", "\n")
                            if (delta.isNotEmpty()) {
                                mutated = MisaRinCanvasBridge.textInsert(delta) || mutated
                            }
                            imeCommittedPrefixLen = rawPrefix.length
                        }
                        val preeditRaw = next.text.substring(safeStart, safeEnd)
                        val preedit = preeditRaw.replace(IME_SENTINEL, "")
                        val relStart = (next.selection.min - safeStart).coerceIn(0, preedit.length)
                        val relEnd = (next.selection.max - safeStart).coerceIn(relStart, preedit.length)
                        imeFieldValue = next
                        if (preedit.isNotEmpty()) {
                            imeHasPreedit = true
                            mutated = MisaRinCanvasBridge.textSetPreedit(
                                preedit,
                                relStart,
                                relEnd - relStart,
                            ) || mutated
                        } else if (imeHasPreedit) {
                            imeHasPreedit = false
                            mutated = MisaRinCanvasBridge.textClearPreedit() || mutated
                        }
                        syncAfterTextMutation(mutated)
                    } else {
                        val wasPreedit = imeHasPreedit
                        imeHasPreedit = false
                        var mutated = false
                        if (next.text.isEmpty()) {
                            // Sentinel character was deleted -> soft keyboard Backspace
                            mutated = MisaRinCanvasBridge.textKeyAction(TEXT_ACTION_BACKSPACE, 0)
                        } else {
                            val cleaned = next.text.replace(IME_SENTINEL, "")
                            val remaining = if (cleaned.length > imeCommittedPrefixLen) {
                                cleaned.substring(imeCommittedPrefixLen)
                            } else {
                                ""
                            }
                            if (remaining.isNotEmpty()) {
                                val normalized = remaining.replace("\r\n", "\n").replace("\r", "\n")
                                mutated = MisaRinCanvasBridge.textInsert(normalized)
                            } else if (wasPreedit) {
                                mutated = MisaRinCanvasBridge.textClearPreedit()
                            }
                        }
                        imeCommittedPrefixLen = 0
                        imeFieldValue = TextFieldValue(
                            text = IME_SENTINEL,
                            selection = TextRange(IME_SENTINEL.length),
                        )
                        syncAfterTextMutation(mutated)
                    }
                },
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Text,
                    autoCorrectEnabled = false,
                    imeAction = ImeAction.Default,
                ),
                singleLine = false,
                modifier = Modifier
                    .size(1.dp)
                    .alpha(0f)
                    .focusRequester(imeFocusRequester)
                    .onPreviewKeyEvent { ev -> handleCanvasKeyEvent(ev, fromImeProxy = true) },
            )
        }

        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .onGloballyPositioned { coords ->
                    val sz = coords.size
                    if (sz.width > 0 && sz.height > 0) {
                        val posInWin = coords.positionInWindow()
                        view.getLocationOnScreen(screenLoc)
                        view.getLocationInWindow(windowLoc)
                        val winOriginX = (screenLoc[0] - windowLoc[0]).toFloat()
                        val winOriginY = (screenLoc[1] - windowLoc[1]).toFloat()
                        val left = winOriginX + posInWin.x
                        val top = winOriginY + posInWin.y
                        uiTouchGuard.canvasScreenLeft = left
                        uiTouchGuard.canvasScreenTop = top
                        uiTouchGuard.canvasScreenRight = left + sz.width.toFloat()
                        uiTouchGuard.canvasScreenBottom = top + sz.height.toFloat()
                        uiTouchGuard.hasCanvasBounds = true
                    }
                }
                .focusable()
                .onPreviewKeyEvent { ev -> handleCanvasKeyEvent(ev, fromImeProxy = false) }
                .pointerInput(Unit) {
                awaitEachGesture {
                    var activeStrokeId: Long? = null
                    var activeStrokeDev = DEV_TOUCH
                    var viewPanning = false
                    var viewRotating = false
                    var multiClickHold = false
                    var lastPanPos = Offset.Zero
                    var lastRotateAngle: Double? = null
                    var multiActive = false
                    var multiMaxCount = 0
                    var multiFirstDownMs = 0.0
                    var multiMaxFingerTravelPx = 0f
                    var multiTapEligible = false
                    var multiTransformLocked = false
                    var multiEverReleasedFinger = false
                    var multiCanceled = false
                    var multiPrevPressedCount = 0
                    var multiInitialCentroid = Offset.Zero
                    var multiInitialSpan = 0f
                    var multiInitialAngle = 0f
                    var prevCentroid = Offset.Zero
                    var prevSpan = 0f
                    var prevAngle = 0f
                    val touchStartPositions = HashMap<Long, Offset>()
                    val touchDownTimesMs = HashMap<Long, Double>()

                    // Single-finger double-tap undo & multi-touch tap/transform mutual-exclusion thresholds.
                    val densityScale = density.density.coerceAtLeast(1f)
                    val singleTapMaxMovePx = SINGLE_TAP_MAX_MOVE_DP * densityScale
                    val doubleTapMaxDistPx = DOUBLE_TAP_MAX_DIST_DP * densityScale
                    val multiTapMaxFingerTravelPx = MULTI_TAP_MAX_FINGER_TRAVEL_DP * densityScale
                    val multiTapMaxCentroidTravelPx = MULTI_TAP_MAX_CENTROID_TRAVEL_DP * densityScale
                    val multiTapMaxSpanDeltaPx = MULTI_TAP_MAX_SPAN_DELTA_DP * densityScale
                    val multiTapMinScaleSpanPx = MULTI_TAP_MIN_SCALE_SPAN_DP * densityScale
                    var singleTapTrackId: Long? = null
                    var singleTapDownMs = 0.0
                    var singleTapDownPos = Offset.Zero
                    var singleTapMaxDistPx = 0f
                    var singleTapMaxTouchCount = 0
                    var singleTapStartPixelRev = 0L
                    var singleTapStartOverlayRev = 0L
                    var singleTapTool = "pen"
                    var singleTapTouchDrawing = true
                    var pendingSingleFingerDoubleTap = false
                    var tap2DownPixelRev = 0L
                    var tap2DownOverlayRev = 0L
                    var gestureEndedNormally = false

                    fun clearSingleTapTracking(clearHistory: Boolean) {
                        singleTapTrackId = null
                        singleTapDownMs = 0.0
                        singleTapDownPos = Offset.Zero
                        singleTapMaxDistPx = 0f
                        singleTapMaxTouchCount = 0
                        singleTapStartPixelRev = 0L
                        singleTapStartOverlayRev = 0L
                        pendingSingleFingerDoubleTap = false
                        tap2DownPixelRev = 0L
                        tap2DownOverlayRev = 0L
                        if (clearHistory) {
                            singleFingerDoubleTap.reset()
                        }
                    }

                    fun readOverlayOrRevision(): Long =
                        MisaRinCanvasBridge.overlayRevision() ?: MisaRinCanvasBridge.revision()

                    try {
                        while (true) {
                            val event = awaitPointerEvent()
                            val changes = event.changes
                            val pressed = changes.filter { it.pressed }
                            val nowMs = System.nanoTime() / 1_000_000.0
                            val isSystemCancel =
                                ComposeMotionEventAccessor.extract(event)?.actionMasked == MotionEvent.ACTION_CANCEL
                            if (isSystemCancel) {
                                clearSingleTapTracking(clearHistory = true)
                                if (multiActive) {
                                    multiCanceled = true
                                    multiTapEligible = false
                                }
                            }
                            for (ch in pressed) {
                                val idVal = ch.id.value
                                if (!touchStartPositions.containsKey(idVal)) {
                                    touchStartPositions[idVal] = ch.position
                                    touchDownTimesMs[idVal] = nowMs
                                }
                            }
                            val paintW = max(1.0, viewSize.width - rulerPx.toDouble())
                            val paintH = max(1.0, viewSize.height - rulerPx.toDouble())
                            val centerX = rulerPx.toDouble() + paintW * 0.5
                            val centerY = rulerPx.toDouble() + paintH * 0.5

                            // Mouse wheel focal zoom anchored at pointer relative to viewport center.
                            if (event.type == PointerEventType.Scroll) {
                                clearSingleTapTracking(clearHistory = true)
                                val first = changes.firstOrNull()
                                val scrollY = first?.scrollDelta?.y?.toDouble() ?: 0.0
                                if (first != null && abs(scrollY) > 1e-4) {
                                    val factor = 1.12.pow(-scrollY.coerceIn(-3.0, 3.0))
                                    val focalDx = first.position.x.toDouble() - centerX
                                    val focalDy = first.position.y.toDouble() - centerY
                                    runCatching {
                                        if (MisaRinCanvasBridge.gestureAt(
                                                GESTURE_PINCH_PAN_ROTATE,
                                                factor,
                                                0.0,
                                                0.0,
                                                0.0,
                                                focalDx,
                                                focalDy,
                                                holder.overlay.zoom,
                                            ) != 0
                                        ) {
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        }
                                    }
                                    first.consume()
                                }
                                if (pressed.isEmpty()) {
                                    gestureEndedNormally = true
                                    break
                                }
                                continue
                            }

                            if (pressed.size >= 2) {
                                clearSingleTapTracking(clearHistory = true)
                                // Ignore accidental multi-point palm touches on canvas while stylus is hovering.
                                if (latestProps.blockUiTouchWhileDrawing &&
                                    uiTouchGuard.penHoverActive &&
                                    !multiActive &&
                                    pressed.all { it.type != PointerType.Stylus && it.type != PointerType.Eraser }
                                ) {
                                    continue
                                }
                                // Cancel any active finger stroke and switch to focal pinch/rotate/pan.
                                sprayState.active = false
                                if (activeStrokeId != null && activeStrokeDev == DEV_TOUCH && !viewPanning && !viewRotating) {
                                    runCatching {
                                        MisaRinCanvasBridge.nativePointerEvent(
                                            PTR_CANCEL, 0.0, 0.0, 0.0, 0.0, 0.0, DEV_TOUCH, 0, nowMs,
                                        )
                                    }
                                    activeStrokeId = null
                                }
                                if (uiTouchGuard.drawingActive) {
                                    uiTouchGuard.drawingActive = false
                                    uiTouchGuard.armCooldown()
                                }
                                if (viewPanning || viewRotating) {
                                    activeStrokeId = null
                                }
                                viewPanning = false
                                viewRotating = false
                                lastRotateAngle = null

                                for (ch in pressed) {
                                    val start = touchStartPositions[ch.id.value]
                                    if (start != null) {
                                        val travel = hypot(ch.position.x - start.x, ch.position.y - start.y)
                                        if (travel > multiMaxFingerTravelPx) {
                                            multiMaxFingerTravelPx = travel
                                        }
                                    }
                                }
                                if (multiMaxFingerTravelPx > multiTapMaxFingerTravelPx) {
                                    multiTapEligible = false
                                }

                                val p0 = pressed[0].position
                                val p1 = pressed[1].position
                                val centroid = Offset((p0.x + p1.x) * 0.5f, (p0.y + p1.y) * 0.5f)
                                val dx = p1.x - p0.x
                                val dy = p1.y - p0.y
                                val span = max(1f, hypot(dx, dy))
                                val angle = atan2(dy, dx)

                                if (!multiActive) {
                                    multiActive = true
                                    val earliestDown = pressed.mapNotNull { touchDownTimesMs[it.id.value] }.minOrNull()
                                        ?: nowMs
                                    multiFirstDownMs = earliestDown
                                    multiMaxCount = pressed.size
                                    multiEverReleasedFinger = false
                                    multiCanceled = isSystemCancel
                                    val staggerMs = nowMs - earliestDown
                                    multiTapEligible = !multiCanceled &&
                                        staggerMs >= 0.0 &&
                                        staggerMs <= MULTI_TAP_MAX_STAGGER_MS &&
                                        multiMaxFingerTravelPx <= multiTapMaxFingerTravelPx
                                    multiTransformLocked = !multiTapEligible
                                    multiInitialCentroid = centroid
                                    multiInitialSpan = span
                                    multiInitialAngle = angle
                                    prevCentroid = centroid
                                    prevSpan = span
                                    prevAngle = angle
                                } else {
                                    if (pressed.size > multiPrevPressedCount) {
                                        if (multiEverReleasedFinger) {
                                            multiTapEligible = false
                                            multiTransformLocked = true
                                        } else if ((nowMs - multiFirstDownMs) > MULTI_TAP_MAX_STAGGER_MS) {
                                            multiTapEligible = false
                                        }
                                        // Re-anchor incremental deltas when active touch count changes.
                                        prevCentroid = centroid
                                        prevSpan = span
                                        prevAngle = angle
                                    } else if (pressed.size < multiPrevPressedCount) {
                                        multiEverReleasedFinger = true
                                        prevCentroid = centroid
                                        prevSpan = span
                                        prevAngle = angle
                                    }
                                    if (!multiTransformLocked) {
                                        val centroidDist = hypot(
                                            centroid.x - multiInitialCentroid.x,
                                            centroid.y - multiInitialCentroid.y,
                                        )
                                        val spanDelta = abs(span - multiInitialSpan)
                                        val scaleRatio = if (multiInitialSpan >= multiTapMinScaleSpanPx) {
                                            max(
                                                (span / multiInitialSpan).toDouble(),
                                                (multiInitialSpan / max(1f, span)).toDouble(),
                                            )
                                        } else {
                                            1.0
                                        }
                                        val rotDelta = abs(wrapAngleRad((angle - multiInitialAngle).toDouble()))
                                        val elapsedMs = nowMs - multiFirstDownMs
                                        if (!multiTapEligible ||
                                            multiMaxFingerTravelPx > multiTapMaxFingerTravelPx ||
                                            centroidDist > multiTapMaxCentroidTravelPx ||
                                            spanDelta > multiTapMaxSpanDeltaPx ||
                                            scaleRatio > (1.0 + MULTI_TAP_MAX_SCALE_DELTA) ||
                                            rotDelta > MULTI_TAP_MAX_ROTATION_RAD ||
                                            elapsedMs > MULTI_TAP_MAX_DURATION_MS
                                        ) {
                                            multiTransformLocked = true
                                            multiTapEligible = false
                                        }
                                    }
                                    if (multiTransformLocked) {
                                        val panDx = (centroid.x - prevCentroid.x).toDouble()
                                        val panDy = (centroid.y - prevCentroid.y).toDouble()
                                        val scale = if (prevSpan > 1f) (span / prevSpan).toDouble() else 1.0
                                        val dAngle = wrapAngleRad((angle - prevAngle).toDouble())
                                        val focalDx = prevCentroid.x.toDouble() - centerX
                                        val focalDy = prevCentroid.y.toDouble() - centerY
                                        prevCentroid = centroid
                                        prevSpan = span
                                        prevAngle = angle
                                        if (abs(scale - 1.0) > 1e-4 ||
                                            abs(dAngle) > 1e-4 ||
                                            abs(panDx) > 1e-4 ||
                                            abs(panDy) > 1e-4
                                        ) {
                                            runCatching {
                                                if (MisaRinCanvasBridge.gestureAt(
                                                        GESTURE_PINCH_PAN_ROTATE,
                                                        scale,
                                                        dAngle,
                                                        panDx,
                                                        panDy,
                                                        focalDx,
                                                        focalDy,
                                                        holder.overlay.zoom,
                                                    ) != 0
                                                ) {
                                                    if (holder.syncIfNeeded(force = false)) frameCounter++
                                                }
                                            }
                                        }
                                    }
                                }
                                multiPrevPressedCount = pressed.size
                                multiMaxCount = max(multiMaxCount, pressed.size)
                                pressed.forEach { it.consume() }
                                continue
                            }

                            if (multiActive) {
                                for (ch in changes) {
                                    val start = touchStartPositions[ch.id.value]
                                    if (start != null) {
                                        val travel = hypot(ch.position.x - start.x, ch.position.y - start.y)
                                        if (travel > multiMaxFingerTravelPx) {
                                            multiMaxFingerTravelPx = travel
                                        }
                                    }
                                }
                                if (multiMaxFingerTravelPx > multiTapMaxFingerTravelPx) {
                                    multiTapEligible = false
                                }
                                if (pressed.isEmpty()) {
                                    val elapsed = nowMs - multiFirstDownMs
                                    val canTriggerTap = !multiCanceled &&
                                        !multiTransformLocked &&
                                        multiTapEligible &&
                                        elapsed >= 0.0 &&
                                        elapsed <= MULTI_TAP_MAX_DURATION_MS &&
                                        multiMaxFingerTravelPx <= multiTapMaxFingerTravelPx
                                    if (canTriggerTap) {
                                        if (multiMaxCount == 2) {
                                            // Route strictly through Bern's unified undo action (CoreState::perform_undo
                                            // + Bern UI state sync) so a two-finger tap executes exactly once.
                                            latestActions.undo()
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        } else if (multiMaxCount >= 3) {
                                            // Route strictly through Bern's unified redo action so a three-finger tap
                                            // executes exactly once.
                                            latestActions.redo()
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        }
                                    } else {
                                        if (multiTransformLocked) {
                                            singleFingerDoubleTap.lastMultiTouchTransformEndMs = nowMs
                                        }
                                        runCatching {
                                            MisaRinCanvasBridge.gestureAt(
                                                GESTURE_PINCH_PAN_ROTATE,
                                                1.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                holder.overlay.zoom,
                                            )
                                        }
                                        if (holder.syncIfNeeded(force = false)) frameCounter++
                                    }
                                    gestureEndedNormally = true
                                    break
                                } else {
                                    multiEverReleasedFinger = true
                                    multiPrevPressedCount = pressed.size
                                }
                                continue
                            }

                            val primary = changes.firstOrNull() ?: break
                            val isPureFingerTouch = primary.type == PointerType.Touch
                            val dev = when (primary.type) {
                                PointerType.Stylus -> DEV_STYLUS
                                PointerType.Eraser -> DEV_STYLUS_ERASER
                                PointerType.Mouse -> DEV_MOUSE
                                else -> DEV_TOUCH
                            }
                            val held = event.keyboardModifiers
                            var pointerMods = 0
                            if (held.isAltPressed) pointerMods = pointerMods or MOD_ALT
                            if (held.isCtrlPressed) pointerMods = pointerMods or MOD_CTRL
                            if (held.isMetaPressed) pointerMods = pointerMods or MOD_CMD
                            if (held.isShiftPressed) pointerMods = pointerMods or MOD_SHIFT
                            if (event.buttons.isSecondaryPressed) pointerMods = pointerMods or MOD_ALT or MOD_SECONDARY
                            val activeTool = holder.overlay.activeTool
                            val isTextEditing = MisaRinCanvasBridge.textIsEditing()
                            val touchDrawingEnabled = latestProps.touchDrawingEnabled
                            val effectiveSpace = spacePressed && !isTextEditing
                            val isHandTool = effectiveSpace || activeTool == "hand"
                            val isRotateTool = !effectiveSpace && activeTool == "rotate"

                            if (!isPureFingerTouch && primary.pressed) {
                                clearSingleTapTracking(clearHistory = true)
                            }

                            // Reject accidental finger/palm touch on the canvas while a stylus is hovering above it.
                            if (dev == DEV_TOUCH &&
                                latestProps.blockUiTouchWhileDrawing &&
                                uiTouchGuard.penHoverActive &&
                                activeStrokeId == null
                            ) {
                                clearSingleTapTracking(clearHistory = true)
                                if (pressed.isEmpty()) {
                                    gestureEndedNormally = true
                                    break
                                }
                                continue
                            }

                            // Respect touchDrawingEnabled palm/finger rejection toggle (except Hand/Rotate pan/rotate),
                            // while still allowing pure single-finger double-tap undo when not editing text.
                            if (dev == DEV_TOUCH && !touchDrawingEnabled && !isHandTool && !isRotateTool) {
                                if (isPureFingerTouch && !isSystemCancel) {
                                    if (primary.pressed) {
                                        if (singleTapTrackId == null) {
                                            val inPostTransformCooldown =
                                                (nowMs - singleFingerDoubleTap.lastMultiTouchTransformEndMs) <
                                                    POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS
                                            if (inPostTransformCooldown ||
                                                primary.position.x < rulerPx ||
                                                primary.position.y < rulerPx ||
                                                isSingleFingerDoubleTapBlocked(
                                                    activeTool = activeTool,
                                                    touchDrawingEnabled = false,
                                                    isTextEditing = isTextEditing,
                                                )
                                            ) {
                                                clearSingleTapTracking(clearHistory = true)
                                            } else {
                                                val dt = nowMs - singleFingerDoubleTap.lastTapUpMs
                                                val dPos = hypot(
                                                    primary.position.x - singleFingerDoubleTap.lastTapDownPos.x,
                                                    primary.position.y - singleFingerDoubleTap.lastTapDownPos.y,
                                                )
                                                val matchesTap1 = singleFingerDoubleTap.hasLastTap &&
                                                    dt >= 0.0 &&
                                                    dt <= DOUBLE_TAP_MAX_GAP_MS &&
                                                    dPos <= doubleTapMaxDistPx
                                                if (!matchesTap1) {
                                                    singleFingerDoubleTap.reset()
                                                }
                                                singleTapTrackId = primary.id.value
                                                singleTapDownMs = nowMs
                                                singleTapDownPos = primary.position
                                                singleTapMaxDistPx = 0f
                                                singleTapMaxTouchCount = 1
                                                singleTapStartPixelRev = 0L
                                                singleTapStartOverlayRev = 0L
                                                singleTapTool = activeTool
                                                singleTapTouchDrawing = false
                                                pendingSingleFingerDoubleTap = matchesTap1
                                                tap2DownPixelRev = 0L
                                                tap2DownOverlayRev = 0L
                                            }
                                        } else if (singleTapTrackId == primary.id.value) {
                                            for (hist in primary.historical) {
                                                val hd = hypot(
                                                    hist.position.x - singleTapDownPos.x,
                                                    hist.position.y - singleTapDownPos.y,
                                                )
                                                if (hd > singleTapMaxDistPx) singleTapMaxDistPx = hd
                                            }
                                            val curDist = hypot(
                                                primary.position.x - singleTapDownPos.x,
                                                primary.position.y - singleTapDownPos.y,
                                            )
                                            if (curDist > singleTapMaxDistPx) singleTapMaxDistPx = curDist
                                            if (singleTapMaxDistPx > singleTapMaxMovePx ||
                                                (nowMs - singleTapDownMs) > SINGLE_TAP_MAX_DURATION_MS
                                            ) {
                                                clearSingleTapTracking(clearHistory = true)
                                            }
                                        }
                                    } else if (singleTapTrackId == primary.id.value) {
                                        val endDist = hypot(
                                            primary.position.x - singleTapDownPos.x,
                                            primary.position.y - singleTapDownPos.y,
                                        )
                                        val maxDist = max(singleTapMaxDistPx, endDist)
                                        val duration = nowMs - singleTapDownMs
                                        val isValidSingleTap = !multiActive &&
                                            singleTapMaxTouchCount == 1 &&
                                            duration >= 0.0 &&
                                            duration <= SINGLE_TAP_MAX_DURATION_MS &&
                                            maxDist <= singleTapMaxMovePx &&
                                            !isSingleFingerDoubleTapBlocked(
                                                activeTool = singleTapTool,
                                                touchDrawingEnabled = false,
                                                isTextEditing = MisaRinCanvasBridge.textIsEditing(),
                                            )
                                        if (isValidSingleTap && pendingSingleFingerDoubleTap) {
                                            val hadTap1Undo = singleFingerDoubleTap.tap1CommittedUndo
                                            clearSingleTapTracking(clearHistory = true)
                                            if (hadTap1Undo) {
                                                MisaRinCanvasBridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0)
                                            }
                                            latestActions.undo()
                                            holder.syncIfNeeded(force = false)
                                            frameCounter++
                                        } else if (isValidSingleTap) {
                                            singleFingerDoubleTap.hasLastTap = true
                                            singleFingerDoubleTap.lastTapUpMs = nowMs
                                            singleFingerDoubleTap.lastTapDownPos = singleTapDownPos
                                            singleFingerDoubleTap.tap1CommittedUndo = false
                                            clearSingleTapTracking(clearHistory = false)
                                        } else {
                                            clearSingleTapTracking(clearHistory = true)
                                        }
                                    }
                                } else {
                                    clearSingleTapTracking(clearHistory = true)
                                }
                                if (pressed.isEmpty()) {
                                    gestureEndedNormally = true
                                    break
                                }
                                continue
                            }

                            val isStylusPointer = primary.type == PointerType.Stylus ||
                                primary.type == PointerType.Eraser
                            val stylusAxes = ComposeMotionEventAccessor.sampleAxes(
                                event = event,
                                pointerId = primary.id.value,
                                isStylus = isStylusPointer,
                            )
                            val pressure = if ((dev == DEV_STYLUS || dev == DEV_STYLUS_ERASER) &&
                                latestProps.stylusPressureEnabled
                            ) {
                                primary.pressure.toDouble().coerceIn(0.0, 1.0)
                            } else {
                                1.0
                            }

                            if (activeStrokeId == null && primary.pressed) {
                                if (primary.position.x < rulerPx || primary.position.y < rulerPx) {
                                    clearSingleTapTracking(clearHistory = true)
                                    gestureEndedNormally = true
                                    break
                                }
                                val effectiveTapTool = when {
                                    isHandTool -> "hand"
                                    isRotateTool -> "rotate"
                                    else -> activeTool
                                }
                                if (isPureFingerTouch) {
                                    val inPostTransformCooldown =
                                        (nowMs - singleFingerDoubleTap.lastMultiTouchTransformEndMs) <
                                            POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS
                                    if (inPostTransformCooldown ||
                                        isSingleFingerDoubleTapBlocked(
                                            activeTool = effectiveTapTool,
                                            touchDrawingEnabled = touchDrawingEnabled,
                                            isTextEditing = isTextEditing,
                                        )
                                    ) {
                                        clearSingleTapTracking(clearHistory = true)
                                    } else {
                                        val pixRevBefore = MisaRinCanvasBridge.pixelRevision()
                                        val ovRevBefore = readOverlayOrRevision()
                                        val dt = nowMs - singleFingerDoubleTap.lastTapUpMs
                                        val dPos = hypot(
                                            primary.position.x - singleFingerDoubleTap.lastTapDownPos.x,
                                            primary.position.y - singleFingerDoubleTap.lastTapDownPos.y,
                                        )
                                        val matchesTap1 = singleFingerDoubleTap.hasLastTap &&
                                            dt >= 0.0 &&
                                            dt <= DOUBLE_TAP_MAX_GAP_MS &&
                                            dPos <= doubleTapMaxDistPx
                                        if (!matchesTap1) {
                                            singleFingerDoubleTap.reset()
                                        }
                                        singleTapTrackId = primary.id.value
                                        singleTapDownMs = nowMs
                                        singleTapDownPos = primary.position
                                        singleTapMaxDistPx = 0f
                                        singleTapMaxTouchCount = 1
                                        singleTapStartPixelRev = pixRevBefore
                                        singleTapStartOverlayRev = ovRevBefore
                                        singleTapTool = effectiveTapTool
                                        singleTapTouchDrawing = touchDrawingEnabled
                                        pendingSingleFingerDoubleTap = matchesTap1
                                        tap2DownPixelRev = if (matchesTap1) pixRevBefore else 0L
                                        tap2DownOverlayRev = if (matchesTap1) ovRevBefore else 0L
                                    }
                                } else {
                                    clearSingleTapTracking(clearHistory = true)
                                }
                                if (dev != DEV_STYLUS_ERASER && isHandTool) {
                                    activeStrokeId = primary.id.value
                                    activeStrokeDev = dev
                                    viewPanning = true
                                    uiTouchGuard.drawingActive = true
                                    lastPanPos = primary.position
                                    hoverViewPos = primary.position
                                    primary.consume()
                                    continue
                                }
                                if (dev != DEV_STYLUS_ERASER && isRotateTool) {
                                    activeStrokeId = primary.id.value
                                    activeStrokeDev = dev
                                    viewRotating = true
                                    uiTouchGuard.drawingActive = true
                                    lastRotateAngle = atan2(
                                        primary.position.y.toDouble() - centerY,
                                        primary.position.x.toDouble() - centerX,
                                    )
                                    hoverViewPos = primary.position
                                    primary.consume()
                                    continue
                                }
                                activeStrokeId = primary.id.value
                                activeStrokeDev = dev
                                uiTouchGuard.drawingActive = true
                                hoverViewPos = primary.position
                                val (cx, cy) = holder.viewToCanvas(primary.position, viewSize, rulerPx)

                                // Multi-click selection in active text session (2=word, 3=line/column, 4=select all)
                                if (activeTool == "text" && isTextEditing) {
                                    val tapDist = hypot(
                                        primary.position.x - lastTextTapPos.x,
                                        primary.position.y - lastTextTapPos.y,
                                    )
                                    val tapDt = nowMs - lastTextTapMs
                                    val maxTapSlop = 28f * density.density.coerceAtLeast(1f)
                                    textTapCount = if (tapDt in 0.0..380.0 && tapDist <= maxTapSlop) {
                                        (textTapCount + 1).coerceAtMost(4)
                                    } else {
                                        1
                                    }
                                    lastTextTapMs = nowMs
                                    lastTextTapPos = primary.position
                                    if (textTapCount >= 2) {
                                        if (MisaRinCanvasBridge.textPointerClick(cx, cy, textTapCount, 0)) {
                                            multiClickHold = true
                                            syncAfterTextMutation(true)
                                            primary.consume()
                                            continue
                                        }
                                    }
                                } else {
                                    textTapCount = 0
                                }

                                sprayState.active = (activeTool == "spray" || activeTool == "scatter")
                                sprayState.canvasX = cx
                                sprayState.canvasY = cy
                                sprayState.pressure = pressure
                                sprayState.deviceType = dev
                                sprayState.lastFallbackMs = nowMs
                                runCatching {
                                    MisaRinCanvasBridge.pointerEventExt(
                                        PTR_DOWN,
                                        cx,
                                        cy,
                                        pressure,
                                        stylusAxes.tiltX,
                                        stylusAxes.tiltY,
                                        stylusAxes.barrelRotationDeg,
                                        dev,
                                        pointerMods,
                                        nowMs,
                                    )
                                }
                                liveBrushCursorDiam = MisaRinCanvasBridge.liveBrushCursorDiameter()
                                if (holder.syncIfNeeded(force = false)) frameCounter++
                                if (activeTool == "text") {
                                    val tp = holder.overlay.textPreview
                                    val nowEditing = tp?.active == true && MisaRinCanvasBridge.textIsEditing()
                                    textEditingActive = nowEditing
                                    if (nowEditing) {
                                        runCatching { imeFocusRequester.requestFocus() }
                                        keyboardController?.show()
                                    }
                                }
                                primary.consume()
                            } else if (activeStrokeId == primary.id.value) {
                                if (multiClickHold) {
                                    primary.consume()
                                    if (!primary.pressed) {
                                        multiClickHold = false
                                        activeStrokeId = null
                                        uiTouchGuard.drawingActive = false
                                        uiTouchGuard.armCooldown()
                                        gestureEndedNormally = true
                                        break
                                    }
                                    continue
                                }

                                var triggerDoubleTapUndo = false
                                var dtTool = "pen"
                                var dtTouchDrawing = false
                                var dtTap1CommittedUndo = false
                                var dtTap2BeforePixelRev = 0L
                                var dtTap2BeforeOverlayRev = 0L

                                var recordAsTap1 = false
                                var tap1DownPos = Offset.Zero
                                var tap1UpMs = 0.0
                                var tap1Tool = "pen"
                                var tap1TouchDrawing = false
                                var tap1StartPixelRev = 0L
                                var tap1StartOverlayRev = 0L

                                if (primary.pressed) {
                                    if (singleTapTrackId == primary.id.value) {
                                        for (hist in primary.historical) {
                                            val hd = hypot(
                                                hist.position.x - singleTapDownPos.x,
                                                hist.position.y - singleTapDownPos.y,
                                            )
                                            if (hd > singleTapMaxDistPx) singleTapMaxDistPx = hd
                                        }
                                        val curDist = hypot(
                                            primary.position.x - singleTapDownPos.x,
                                            primary.position.y - singleTapDownPos.y,
                                        )
                                        if (curDist > singleTapMaxDistPx) singleTapMaxDistPx = curDist
                                        if (singleTapMaxDistPx > singleTapMaxMovePx ||
                                            (nowMs - singleTapDownMs) > SINGLE_TAP_MAX_DURATION_MS
                                        ) {
                                            clearSingleTapTracking(clearHistory = true)
                                        }
                                    }
                                } else {
                                    if (!isSystemCancel && singleTapTrackId == primary.id.value) {
                                        val endDist = hypot(
                                            primary.position.x - singleTapDownPos.x,
                                            primary.position.y - singleTapDownPos.y,
                                        )
                                        val maxDist = max(singleTapMaxDistPx, endDist)
                                        val duration = nowMs - singleTapDownMs
                                        val isValidSingleTap = !multiActive &&
                                            singleTapMaxTouchCount == 1 &&
                                            duration >= 0.0 &&
                                            duration <= SINGLE_TAP_MAX_DURATION_MS &&
                                            maxDist <= singleTapMaxMovePx &&
                                            !isSingleFingerDoubleTapBlocked(
                                                activeTool = singleTapTool,
                                                touchDrawingEnabled = singleTapTouchDrawing,
                                                isTextEditing = MisaRinCanvasBridge.textIsEditing(),
                                            )
                                        if (isValidSingleTap && pendingSingleFingerDoubleTap) {
                                            triggerDoubleTapUndo = true
                                            dtTool = singleTapTool
                                            dtTouchDrawing = singleTapTouchDrawing
                                            dtTap1CommittedUndo = singleFingerDoubleTap.tap1CommittedUndo
                                            dtTap2BeforePixelRev = tap2DownPixelRev
                                            dtTap2BeforeOverlayRev = tap2DownOverlayRev
                                            clearSingleTapTracking(clearHistory = true)
                                        } else if (isValidSingleTap) {
                                            recordAsTap1 = true
                                            tap1DownPos = singleTapDownPos
                                            tap1UpMs = nowMs
                                            tap1Tool = singleTapTool
                                            tap1TouchDrawing = singleTapTouchDrawing
                                            tap1StartPixelRev = singleTapStartPixelRev
                                            tap1StartOverlayRev = singleTapStartOverlayRev
                                            clearSingleTapTracking(clearHistory = false)
                                        } else {
                                            clearSingleTapTracking(clearHistory = true)
                                        }
                                    } else {
                                        clearSingleTapTracking(clearHistory = true)
                                    }
                                }

                                if (viewPanning) {
                                    if (primary.pressed) {
                                        val dx = (primary.position.x - lastPanPos.x).toDouble()
                                        val dy = (primary.position.y - lastPanPos.y).toDouble()
                                        lastPanPos = primary.position
                                        hoverViewPos = primary.position
                                        runCatching {
                                            if (MisaRinCanvasBridge.gestureAt(
                                                    GESTURE_PINCH_PAN_ROTATE,
                                                    1.0,
                                                    0.0,
                                                    dx,
                                                    dy,
                                                    0.0,
                                                    0.0,
                                                    holder.overlay.zoom,
                                                ) != 0
                                            ) {
                                                if (holder.syncIfNeeded(force = false)) frameCounter++
                                            }
                                        }
                                        primary.consume()
                                    } else {
                                        viewPanning = false
                                        activeStrokeId = null
                                        uiTouchGuard.drawingActive = false
                                        if (activeStrokeDev == DEV_STYLUS || activeStrokeDev == DEV_STYLUS_ERASER) {
                                            uiTouchGuard.penHoverActive = false
                                        }
                                        uiTouchGuard.armCooldown()
                                        runCatching {
                                            MisaRinCanvasBridge.gestureAt(
                                                GESTURE_PINCH_PAN_ROTATE,
                                                1.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                holder.overlay.zoom,
                                            )
                                        }
                                        if (triggerDoubleTapUndo) {
                                            if (dtTap1CommittedUndo) {
                                                MisaRinCanvasBridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0)
                                            }
                                            latestActions.undo()
                                            holder.syncIfNeeded(force = false)
                                            frameCounter++
                                        } else if (recordAsTap1) {
                                            singleFingerDoubleTap.hasLastTap = true
                                            singleFingerDoubleTap.lastTapUpMs = tap1UpMs
                                            singleFingerDoubleTap.lastTapDownPos = tap1DownPos
                                            singleFingerDoubleTap.tap1CommittedUndo = false
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        } else {
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        }
                                        gestureEndedNormally = true
                                        primary.consume()
                                        break
                                    }
                                    continue
                                }
                                if (viewRotating) {
                                    if (primary.pressed) {
                                        hoverViewPos = primary.position
                                        val rx = primary.position.x.toDouble() - centerX
                                        val ry = primary.position.y.toDouble() - centerY
                                        if (hypot(rx, ry) >= 4.0) {
                                            val angle = atan2(ry, rx)
                                            val prev = lastRotateAngle
                                            if (prev != null) {
                                                val dAngle = wrapAngleRad(angle - prev)
                                                if (abs(dAngle) > 1e-6) {
                                                    runCatching {
                                                        if (MisaRinCanvasBridge.gestureAt(
                                                                GESTURE_PINCH_PAN_ROTATE,
                                                                1.0,
                                                                dAngle,
                                                                0.0,
                                                                0.0,
                                                                0.0,
                                                                0.0,
                                                                holder.overlay.zoom,
                                                            ) != 0
                                                        ) {
                                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                                        }
                                                    }
                                                }
                                            }
                                            lastRotateAngle = angle
                                        }
                                        primary.consume()
                                    } else {
                                        viewRotating = false
                                        lastRotateAngle = null
                                        activeStrokeId = null
                                        uiTouchGuard.drawingActive = false
                                        if (activeStrokeDev == DEV_STYLUS || activeStrokeDev == DEV_STYLUS_ERASER) {
                                            uiTouchGuard.penHoverActive = false
                                        }
                                        uiTouchGuard.armCooldown()
                                        runCatching {
                                            MisaRinCanvasBridge.gestureAt(
                                                GESTURE_PINCH_PAN_ROTATE,
                                                1.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                0.0,
                                                holder.overlay.zoom,
                                            )
                                        }
                                        if (triggerDoubleTapUndo) {
                                            if (dtTap1CommittedUndo) {
                                                MisaRinCanvasBridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0)
                                            }
                                            latestActions.undo()
                                            holder.syncIfNeeded(force = false)
                                            frameCounter++
                                        } else if (recordAsTap1) {
                                            singleFingerDoubleTap.hasLastTap = true
                                            singleFingerDoubleTap.lastTapUpMs = tap1UpMs
                                            singleFingerDoubleTap.lastTapDownPos = tap1DownPos
                                            singleFingerDoubleTap.tap1CommittedUndo = false
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        } else {
                                            if (holder.syncIfNeeded(force = false)) frameCounter++
                                        }
                                        gestureEndedNormally = true
                                        primary.consume()
                                        break
                                    }
                                    continue
                                }
                                if (!primary.pressed && triggerDoubleTapUndo) {
                                    // Roll back Tap 2's in-progress stroke via PTR_CANCEL without pushing an undo snapshot.
                                    sprayState.active = false
                                    hoverViewPos = null
                                    runCatching {
                                        MisaRinCanvasBridge.pointerEventExt(
                                            PTR_CANCEL,
                                            0.0,
                                            0.0,
                                            0.0,
                                            0.0,
                                            0.0,
                                            0.0,
                                            activeStrokeDev,
                                            0,
                                            nowMs,
                                        )
                                    }
                                    liveBrushCursorDiam = MisaRinCanvasBridge.liveBrushCursorDiameter()
                                    val afterTap2PixelRev = MisaRinCanvasBridge.pixelRevision()
                                    val afterTap2OverlayRev = readOverlayOrRevision()
                                    if (didInstantToolCommitOnDown(
                                            tool = dtTool,
                                            touchDrawingEnabled = dtTouchDrawing,
                                            beforePixelRev = dtTap2BeforePixelRev,
                                            beforeOverlayRev = dtTap2BeforeOverlayRev,
                                            afterPixelRev = afterTap2PixelRev,
                                            afterOverlayRev = afterTap2OverlayRev,
                                        )
                                    ) {
                                        MisaRinCanvasBridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0)
                                    }
                                    if (dtTap1CommittedUndo) {
                                        MisaRinCanvasBridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1.0, 0.0, 0.0, 0.0)
                                    }
                                    latestActions.undo()
                                    holder.syncIfNeeded(force = false)
                                    frameCounter++
                                    activeStrokeId = null
                                    uiTouchGuard.drawingActive = false
                                    uiTouchGuard.armCooldown()
                                    gestureEndedNormally = true
                                    primary.consume()
                                    break
                                }
                                // Drain high-rate historical coalesced stylus samples.
                                val histList = primary.historical
                                for (histIdx in histList.indices) {
                                    val hist = histList[histIdx]
                                    val (hx, hy) = holder.viewToCanvas(hist.position, viewSize, rulerPx)
                                    val hAxes = ComposeMotionEventAccessor.sampleHistoricalAxes(
                                        event = event,
                                        pointerId = primary.id.value,
                                        histIndex = histIdx,
                                        isStylus = isStylusPointer,
                                        fallback = stylusAxes,
                                    )
                                    runCatching {
                                        MisaRinCanvasBridge.pointerEventExt(
                                            PTR_MOVE,
                                            hx,
                                            hy,
                                            pressure,
                                            hAxes.tiltX,
                                            hAxes.tiltY,
                                            hAxes.barrelRotationDeg,
                                            activeStrokeDev,
                                            pointerMods,
                                            hist.uptimeMillis.toDouble(),
                                        )
                                    }
                                }
                                val (cx, cy) = holder.viewToCanvas(primary.position, viewSize, rulerPx)
                                val kind = if (primary.pressed) PTR_MOVE else PTR_UP
                                hoverViewPos = if (primary.pressed) primary.position else null
                                if (primary.pressed) {
                                    sprayState.canvasX = cx
                                    sprayState.canvasY = cy
                                    sprayState.pressure = pressure
                                } else {
                                    sprayState.active = false
                                }
                                runCatching {
                                    MisaRinCanvasBridge.pointerEventExt(
                                        kind,
                                        cx,
                                        cy,
                                        if (primary.pressed) pressure else 0.0,
                                        stylusAxes.tiltX,
                                        stylusAxes.tiltY,
                                        stylusAxes.barrelRotationDeg,
                                        activeStrokeDev,
                                        pointerMods,
                                        nowMs,
                                    )
                                }
                                liveBrushCursorDiam = MisaRinCanvasBridge.liveBrushCursorDiameter()
                                if (holder.syncIfNeeded(force = false)) frameCounter++
                                primary.consume()
                                if (!primary.pressed) {
                                    if (recordAsTap1) {
                                        if (MisaRinCanvasBridge.textIsEditing()) {
                                            singleFingerDoubleTap.reset()
                                        } else {
                                            val endPixelRev = MisaRinCanvasBridge.pixelRevision()
                                            val endOverlayRev = readOverlayOrRevision()
                                            singleFingerDoubleTap.hasLastTap = true
                                            singleFingerDoubleTap.lastTapUpMs = tap1UpMs
                                            singleFingerDoubleTap.lastTapDownPos = tap1DownPos
                                            singleFingerDoubleTap.tap1CommittedUndo = didSingleTapCommitUndo(
                                                tool = tap1Tool,
                                                touchDrawingEnabled = tap1TouchDrawing,
                                                startPixelRev = tap1StartPixelRev,
                                                startOverlayRev = tap1StartOverlayRev,
                                                endPixelRev = endPixelRev,
                                                endOverlayRev = endOverlayRev,
                                            )
                                        }
                                    }
                                    activeStrokeId = null
                                    uiTouchGuard.drawingActive = false
                                    if (activeStrokeDev == DEV_STYLUS || activeStrokeDev == DEV_STYLUS_ERASER) {
                                        uiTouchGuard.penHoverActive = false
                                    }
                                    uiTouchGuard.armCooldown()
                                    gestureEndedNormally = true
                                    break
                                }
                            } else if (!primary.pressed) {
                                // Hover stylus/mouse position update.
                                val isHoverExit = event.type == PointerEventType.Exit
                                if (dev == DEV_STYLUS || dev == DEV_STYLUS_ERASER) {
                                    if (isHoverExit) {
                                        if (uiTouchGuard.penHoverActive) {
                                            uiTouchGuard.penHoverActive = false
                                            uiTouchGuard.armCooldown()
                                        }
                                    } else {
                                        uiTouchGuard.penHoverActive = true
                                    }
                                }
                                hoverViewPos = if (!isHoverExit && primary.position.x >= rulerPx && primary.position.y >= rulerPx) {
                                    primary.position
                                } else {
                                    null
                                }
                                if (!isHoverExit) {
                                    val (cx, cy) = holder.viewToCanvas(primary.position, viewSize, rulerPx)
                                    runCatching {
                                        MisaRinCanvasBridge.pointerEventExt(
                                            PTR_HOVER,
                                            cx,
                                            cy,
                                            0.0,
                                            stylusAxes.tiltX,
                                            stylusAxes.tiltY,
                                            stylusAxes.barrelRotationDeg,
                                            dev,
                                            pointerMods,
                                            nowMs,
                                        )
                                    }
                                    holder.syncOverlayIfNeeded(force = false)
                                }
                                frameCounter++
                                gestureEndedNormally = true
                                break
                            }
                        }
                    } finally {
                        if (!gestureEndedNormally && (activeStrokeId != null || singleTapTrackId != null)) {
                            singleFingerDoubleTap.reset()
                        }
                        if (activeStrokeId != null && !viewPanning && !viewRotating && !multiClickHold) {
                            MisaRinCanvasBridge.nativePointerEvent(PTR_CANCEL, 0.0, 0.0, 0.0, 0.0, 0.0,
                                activeStrokeDev, 0, System.nanoTime() / 1_000_000.0)
                        }
                        if (uiTouchGuard.drawingActive) {
                            uiTouchGuard.drawingActive = false
                            if (activeStrokeDev == DEV_STYLUS || activeStrokeDev == DEV_STYLUS_ERASER) {
                                uiTouchGuard.penHoverActive = false
                            }
                            uiTouchGuard.armCooldown()
                        }
                        sprayState.active = false
                    }
                }
            },
    ) {
        // Read frameCounter so Compose redraws whenever revision or marching ants update.
        val _tick = frameCounter
        viewSize = IntSize(size.width.toInt().coerceAtLeast(1), size.height.toInt().coerceAtLeast(1))

        val backdrop = Color(chrome.backdrop)
        drawRect(color = backdrop, size = size)

        val ov = holder.overlay
        val d = density.density.coerceAtLeast(1f)
        if (size.width >= 1f && size.height >= 1f) {
            holder.reportViewportSizeIfNeeded(
                viewW = (size.width / d).toDouble(),
                viewH = (size.height / d).toDouble(),
                rulerDp = 18.0,
            )
        }
        val paintW = max(1f, size.width - rulerPx)
        val paintH = max(1f, size.height - rulerPx)
        val cw = holder.canvasWidth.coerceAtLeast(1).toFloat()
        val ch = holder.canvasHeight.coerceAtLeast(1).toFloat()
        val z = max(0.05, ov.zoom).toFloat()

        clipRect(rulerPx, rulerPx, size.width, size.height) {
            withTransform({
                translate(
                    left = rulerPx + paintW * 0.5f + ov.panX.toFloat(),
                    top = rulerPx + paintH * 0.5f + ov.panY.toFloat(),
                )
                rotate(degrees = ov.rotationDeg.toFloat(), pivot = Offset.Zero)
                scale(scaleX = z, scaleY = z, pivot = Offset.Zero)
                translate(left = -cw * 0.5f, top = -ch * 0.5f)
            }) {
                clipRect(0f, 0f, cw, ch) {
                    // Transparent checkerboard
                    drawRect(color = Color(0xFFF2F2F5), size = Size(cw, ch))
                    val tile = max(4f, ceil(12f / z))
                    var y = 0f
                    var row = 0
                    while (y < ch) {
                        var x = if (row % 2 == 0) 0f else tile
                        while (x < cw) {
                            drawRect(
                                color = Color(0xFFD1D1D9),
                                topLeft = Offset(x, y),
                                size = Size(tile, tile),
                            )
                            x += tile * 2f
                        }
                        y += tile
                        row++
                    }

                    // Composited RGBA8 canvas bitmap
                    holder.imageBitmap?.let { bmp ->
                        val filterTier = resolveCanvasFilterTier(
                            mode = props.canvasFilterMode.toInt(),
                            effectiveScale = z.toDouble() * d.toDouble(),
                            cw = holder.canvasWidth.coerceAtLeast(1),
                            ch = holder.canvasHeight.coerceAtLeast(1),
                            rotationDeg = ov.rotationDeg,
                        )
                        val filterQuality = when (filterTier) {
                            FILTER_TIER_TRILINEAR_MIPMAP -> FilterQuality.Medium
                            FILTER_TIER_BILINEAR -> FilterQuality.Low
                            else -> FilterQuality.None
                        }
                        drawImage(
                            image = bmp,
                            srcOffset = IntOffset.Zero,
                            srcSize = IntSize(bmp.width, bmp.height),
                            dstOffset = IntOffset.Zero,
                            dstSize = IntSize(cw.toInt(), ch.toInt()),
                            filterQuality = filterQuality,
                        )
                    }

                    // Pixel grid when zoomed >= 4x
                    if ((props.showPixelGrid || ov.pixelGridVisible) && z >= 4f) {
                        val gridColor = Color(0x5580808C)
                        val strokeW = 1f / z
                        for (gx in 1 until holder.canvasWidth) {
                            val fx = gx.toFloat()
                            drawLine(gridColor, Offset(fx, 0f), Offset(fx, ch), strokeWidth = strokeW)
                        }
                        for (gy in 1 until holder.canvasHeight) {
                            val fy = gy.toFloat()
                            drawLine(gridColor, Offset(0f, fy), Offset(cw, fy), strokeWidth = strokeW)
                        }
                    }
                }
                drawRect(
                    color = Color(chrome.paperBorder),
                    topLeft = Offset.Zero,
                    size = Size(cw, ch),
                    style = Stroke(width = 1f / z),
                )
            }

            // Crisp screen-space vector overlays
            // 1. Perspective guide lines & VP handles
            if (ov.perspectiveVisible) {
                for (line in ov.perspectiveLines) {
                    val p0 = holder.canvasToView(line.x0, line.y0, size, rulerPx)
                    val p1 = holder.canvasToView(line.x1, line.y1, size, rulerPx)
                    drawLine(
                        color = if (line.isHorizon) Color(0xD9FFAE38) else Color(0x7342C7FF),
                        start = p0,
                        end = p1,
                        strokeWidth = if (line.isHorizon) 2f else 1.25f,
                    )
                }
                for ((hx, hy) in ov.perspectiveHandles) {
                    val p = holder.canvasToView(hx, hy, size, rulerPx)
                    drawCircle(color = Color(0xEB24A8FF), radius = 10f, center = p)
                    drawCircle(color = Color.White, radius = 10f, center = p, style = Stroke(width = 2f))
                }
            }

            // 1b. Symmetry axis guide lines & center reticle
            if (ov.symmetryVisible && ov.symmetryLines.isNotEmpty()) {
                val symDash = PathEffect.dashPathEffect(floatArrayOf(6f * d, 4f * d), 0f)
                for (line in ov.symmetryLines) {
                    val p0 = holder.canvasToView(line.x0, line.y0, size, rulerPx)
                    val p1 = holder.canvasToView(line.x1, line.y1, size, rulerPx)
                    drawLine(
                        color = Color(0x400A0F18),
                        start = p0,
                        end = p1,
                        strokeWidth = 2.4f * d,
                        pathEffect = symDash,
                    )
                    drawLine(
                        color = Color(0xC738BDF8),
                        start = p0,
                        end = p1,
                        strokeWidth = 1.4f * d,
                        pathEffect = symDash,
                    )
                }
                if (ov.symmetryHasAxis) {
                    val c = holder.canvasToView(ov.symmetryAxisX, ov.symmetryAxisY, size, rulerPx)
                    val ringR = 5f * d
                    drawCircle(
                        color = Color(0x590A0F18),
                        radius = ringR,
                        center = c,
                        style = Stroke(width = 2.6f * d),
                    )
                    drawCircle(
                        color = Color(0xEB38BDF8),
                        radius = ringR,
                        center = c,
                        style = Stroke(width = 1.5f * d),
                    )
                    val arm = 3f * d
                    drawLine(
                        color = Color(0xEB38BDF8),
                        start = Offset(c.x - arm, c.y),
                        end = Offset(c.x + arm, c.y),
                        strokeWidth = 1.25f * d,
                    )
                    drawLine(
                        color = Color(0xEB38BDF8),
                        start = Offset(c.x, c.y - arm),
                        end = Offset(c.x, c.y + arm),
                        strokeWidth = 1.25f * d,
                    )
                }
            }

            // 2. Animated marching ants selection polygons
            if (ov.selectionPolygons.isNotEmpty()) {
                val path = Path().apply {
                    fillType = PathFillType.EvenOdd
                }
                for (poly in ov.selectionPolygons) {
                    if (poly.size < 2) continue
                    val first = holder.canvasToView(poly[0].first, poly[0].second, size, rulerPx)
                    path.moveTo(first.x, first.y)
                    for (idx in 1 until poly.size) {
                        val pt = holder.canvasToView(poly[idx].first, poly[idx].second, size, rulerPx)
                        path.lineTo(pt.x, pt.y)
                    }
                    path.close()
                }
                if (ov.selectionFillAlpha > 0f) {
                    drawPath(
                        path,
                        color = Color(
                            red = 138f / 255f,
                            green = 43f / 255f,
                            blue = 226f / 255f,
                            alpha = ov.selectionFillAlpha,
                        ),
                    )
                }
                drawPath(path, color = Color(0xF2FFFFFF), style = Stroke(width = 2f))
                drawPath(
                    path,
                    color = Color(0xF20D0D14),
                    style = Stroke(
                        width = 2f,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 10f), marchingPhase * 2f),
                    ),
                )
            }

            // 3. Live selection preview (rectangle / ellipse / polygon / freehand lasso)
            ov.selectionPreview?.let { sp ->
                val canvasPts = if (sp.points.size >= 2) {
                    sp.points
                } else if (sp.shape == "lasso") {
                    emptyList()
                } else {
                    val minX = sp.bounds[0]
                    val minY = sp.bounds[1]
                    val maxX = sp.bounds[2]
                    val maxY = sp.bounds[3]
                    if (abs(maxX - minX) > 0.01 || abs(maxY - minY) > 0.01) {
                        if (sp.shape == "ellipse") {
                            val ecx = (minX + maxX) * 0.5
                            val ecy = (minY + maxY) * 0.5
                            val rx = abs(maxX - minX) * 0.5
                            val ry = abs(maxY - minY) * 0.5
                            List(48) { idx ->
                                val a = (idx / 48.0) * 2.0 * PI
                                Pair(ecx + rx * cos(a), ecy + ry * sin(a))
                            }
                        } else {
                            listOf(
                                Pair(minX, minY),
                                Pair(maxX, minY),
                                Pair(maxX, maxY),
                                Pair(minX, maxY),
                            )
                        }
                    } else {
                        emptyList()
                    }
                }
                if (canvasPts.size >= 2) {
                    val viewPts = canvasPts.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                    if (sp.fill && viewPts.size >= 3) {
                        val fillPath = Path().apply {
                            moveTo(viewPts[0].x, viewPts[0].y)
                            for (idx in 1 until viewPts.size) {
                                lineTo(viewPts[idx].x, viewPts[idx].y)
                            }
                            close()
                        }
                        drawPath(
                            fillPath,
                            color = if (sp.subtract) Color(0x48EB445A) else Color(0x558A2BE2),
                        )
                    }
                    val path = Path().apply {
                        moveTo(viewPts[0].x, viewPts[0].y)
                        for (idx in 1 until viewPts.size) {
                            lineTo(viewPts[idx].x, viewPts[idx].y)
                        }
                        if (sp.closed) close()
                    }
                    val isLasso = sp.shape == "lasso" || !sp.fill
                    if (sp.subtract) {
                        drawPath(path, color = Color(0xF2FFFFFF), style = Stroke(width = 2.2f))
                        drawPath(
                            path,
                            color = Color(0xFAEB445A),
                            style = Stroke(
                                width = 2.2f,
                                pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 10f), marchingPhase * 2f),
                            ),
                        )
                    } else if (isLasso) {
                        drawPath(path, color = Color(0xF2FFFFFF), style = Stroke(width = 2.0f))
                        drawPath(
                            path,
                            color = Color(0xF20D0D14),
                            style = Stroke(
                                width = 2.0f,
                                pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 10f), marchingPhase * 2f),
                            ),
                        )
                    } else {
                        val accent = Color(0xFA8A2BE2)
                        drawPath(path, color = Color(0xEBFFFFFF), style = Stroke(width = 2.2f))
                        drawPath(
                            path,
                            color = accent,
                            style = Stroke(
                                width = 2.0f,
                                pathEffect = PathEffect.dashPathEffect(floatArrayOf(9f, 9f), marchingPhase * 1.8f),
                            ),
                        )
                    }
                    if (sp.shape == "polygon" && !sp.closed) {
                        val vertexCount = if (sp.hover != null) max(0, viewPts.size - 1) else viewPts.size
                        for (i in 0 until vertexCount) {
                            val r = if (i == 0) 6.5f else 4.5f
                            drawCircle(color = Color.White, radius = r, center = viewPts[i])
                            drawCircle(
                                color = Color(0xFF8A2BE2),
                                radius = r,
                                center = viewPts[i],
                                style = Stroke(width = 2f),
                            )
                        }
                    }
                }
            }

            // 4. Live shape tool preview (rectangle / ellipse / triangle / line)
            ov.shapePreview?.let { shp ->
                val canvasPts = if (shp.points.size >= 2) shp.points else listOf(shp.start, shp.end)
                val viewPts = canvasPts.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                if (viewPts.size >= 2) {
                    val argb = shp.colorArgb
                    val rawAlpha = ((argb ushr 24) and 0xFF) / 255f
                    val alpha = max(0.45f, rawAlpha)
                    val baseColor = Color(
                        red = ((argb ushr 16) and 0xFF) / 255f,
                        green = ((argb ushr 8) and 0xFF) / 255f,
                        blue = (argb and 0xFF) / 255f,
                        alpha = alpha,
                    )
                    val isLine = shp.variant == "line"
                    val path = Path().apply {
                        moveTo(viewPts[0].x, viewPts[0].y)
                        for (idx in 1 until viewPts.size) {
                            lineTo(viewPts[idx].x, viewPts[idx].y)
                        }
                        if (!isLine) close()
                    }
                    if (!isLine && shp.filled) {
                        drawPath(path, color = baseColor.copy(alpha = (alpha * 0.72f).coerceIn(0.18f, 0.85f)))
                    }
                    val strokeW = (shp.strokeWidth * z).toFloat().coerceIn(1.5f, 256f)
                    drawPath(
                        path,
                        color = baseColor.copy(alpha = alpha * 0.85f),
                        style = Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                    drawPath(
                        path,
                        color = Color(0xE63DADFF),
                        style = Stroke(
                            width = 1.4f,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(7f, 7f), 0f),
                        ),
                    )
                }
            }

            // 5. Perspective pen live alignment preview (green valid / red invalid)
            ov.perspectivePenPreview?.let { pp ->
                val a = holder.canvasToView(pp.anchor.first, pp.anchor.second, size, rulerPx)
                val t = holder.canvasToView(pp.target.first, pp.target.second, size, rulerPx)
                val s = holder.canvasToView(pp.snapped.first, pp.snapped.second, size, rulerPx)
                val lineColor = if (pp.valid) Color(0xF52ED66B) else Color(0xF5F54747)
                if (hypot(t.x - s.x, t.y - s.y) > 2f) {
                    drawLine(
                        color = lineColor.copy(alpha = 0.42f),
                        start = a,
                        end = t,
                        strokeWidth = 1.5f,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(7f, 7f), 0f),
                    )
                }
                drawLine(
                    color = Color(0x8C000000),
                    start = a,
                    end = s,
                    strokeWidth = 4.5f,
                    cap = StrokeCap.Round,
                )
                drawLine(
                    color = lineColor,
                    start = a,
                    end = s,
                    strokeWidth = 2.5f,
                    cap = StrokeCap.Round,
                )
                drawCircle(color = Color.White, radius = 6.5f, center = a)
                drawCircle(color = lineColor, radius = 6.5f, center = a, style = Stroke(width = 2.2f))
                drawCircle(color = lineColor, radius = 5.5f, center = s)
                drawCircle(color = Color.White, radius = 5.5f, center = s, style = Stroke(width = 1.8f))
            }

            // 5b. Bucket Plaid interactive drag preview guide (Plan B)
            ov.bucketPlaidDragPreview?.let { bp ->
                val oPt = holder.canvasToView(bp.origin.first, bp.origin.second, size, rulerPx)
                val cPt = holder.canvasToView(bp.current.first, bp.current.second, size, rulerPx)
                val darkHalo = Color(0.04f, 0.04f, 0.06f, 0.78f)
                val accent = Color(0.24f, 0.68f, 1.0f, 0.96f)
                val crispWhite = Color(1.0f, 1.0f, 1.0f, 0.96f)

                if (bp.dragged) {
                    val rad = bp.angleDeg * PI / 180.0
                    val ux = cos(rad)
                    val uy = sin(rad)
                    val vx = -uy
                    val vy = ux
                    val tile = max(4.0, bp.tileSize)
                    val uEnd = holder.canvasToView(
                        bp.origin.first + ux * tile,
                        bp.origin.second + uy * tile,
                        size,
                        rulerPx,
                    )
                    val vEnd = holder.canvasToView(
                        bp.origin.first + vx * tile,
                        bp.origin.second + vy * tile,
                        size,
                        rulerPx,
                    )
                    val uvEnd = holder.canvasToView(
                        bp.origin.first + (ux + vx) * tile,
                        bp.origin.second + (uy + vy) * tile,
                        size,
                        rulerPx,
                    )

                    // Subtle dashed opposite edges to frame one exact repeat cell.
                    val dashEffect = PathEffect.dashPathEffect(floatArrayOf(4f * d, 4f * d), 0f)
                    val cellPath = Path().apply {
                        moveTo(uEnd.x, uEnd.y)
                        lineTo(uvEnd.x, uvEnd.y)
                        lineTo(vEnd.x, vEnd.y)
                    }
                    drawPath(
                        path = cellPath,
                        color = Color(0.04f, 0.04f, 0.06f, 0.42f),
                        style = Stroke(width = 2.0f * d, cap = StrokeCap.Butt, pathEffect = dashEffect),
                    )
                    drawPath(
                        path = cellPath,
                        color = Color(1.0f, 1.0f, 1.0f, 0.62f),
                        style = Stroke(width = 1.0f * d, cap = StrokeCap.Butt, pathEffect = dashEffect),
                    )

                    // Primary warp/weft unit period bars from origin.
                    for (endPt in listOf(uEnd, vEnd)) {
                        drawLine(
                            color = Color(0.04f, 0.04f, 0.06f, 0.62f),
                            start = oPt,
                            end = endPt,
                            strokeWidth = 2.6f * d,
                            cap = StrokeCap.Round,
                        )
                        drawLine(
                            color = Color(1.0f, 1.0f, 1.0f, 0.88f),
                            start = oPt,
                            end = endPt,
                            strokeWidth = 1.3f * d,
                            cap = StrokeCap.Round,
                        )
                    }

                    // Direction guide line from origin to current cursor.
                    drawLine(
                        color = Color(0.04f, 0.04f, 0.06f, 0.68f),
                        start = oPt,
                        end = cPt,
                        strokeWidth = 3.0f * d,
                        cap = StrokeCap.Round,
                    )
                    drawLine(
                        color = accent,
                        start = oPt,
                        end = cPt,
                        strokeWidth = 1.6f * d,
                        cap = StrokeCap.Round,
                    )

                    // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
                    if (bp.scaleUnlocked) {
                        drawCircle(
                            color = darkHalo,
                            radius = 6.2f * d,
                            center = cPt,
                            style = Stroke(width = 2.0f * d),
                        )
                        drawCircle(
                            color = accent,
                            radius = 5.0f * d,
                            center = cPt,
                        )
                        drawCircle(
                            color = crispWhite,
                            radius = 5.0f * d,
                            center = cPt,
                            style = Stroke(width = 1.4f * d),
                        )
                    } else {
                        drawCircle(
                            color = darkHalo,
                            radius = 5.2f * d,
                            center = cPt,
                            style = Stroke(width = 2.6f * d),
                        )
                        drawCircle(
                            color = crispWhite,
                            radius = 5.2f * d,
                            center = cPt,
                            style = Stroke(width = 1.5f * d),
                        )
                    }
                }

                // Origin dual-contrast anchor ring (visible on both dark and light artwork).
                drawCircle(
                    color = darkHalo,
                    radius = 6.0f * d,
                    center = oPt,
                    style = Stroke(width = 2.8f * d),
                )
                drawCircle(
                    color = crispWhite,
                    radius = 6.0f * d,
                    center = oPt,
                    style = Stroke(width = 1.5f * d),
                )
                drawCircle(
                    color = accent,
                    radius = 2.0f * d,
                    center = oPt,
                )
            }

            for (item in ov.crop) {
                val a = holder.canvasToView(item[0], item[1], size, rulerPx)
                val b = holder.canvasToView(item[2], item[3], size, rulerPx)
                val color = (if (item[5] < 0.0) Color.Black else Color.White)
                    .copy(alpha = abs(item[5]).toFloat())
                if (item[4] == 0.0) {
                    drawRect(color, topLeft = a, size = Size(b.x - a.x, b.y - a.y))
                } else {
                    drawLine(color, a, b, strokeWidth = item[4].toFloat())
                }
            }

            // 6. Free transform quad & handles
            if (ov.freeTransformCorners.size == 4) {
                val pts = ov.freeTransformCorners.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                val box = Path().apply {
                    moveTo(pts[0].x, pts[0].y)
                    lineTo(pts[1].x, pts[1].y)
                    lineTo(pts[2].x, pts[2].y)
                    lineTo(pts[3].x, pts[3].y)
                    close()
                }
                drawPath(box, color = Color(0xF2409EFF), style = Stroke(width = 2.5f))
                for ((hx, hy, isRot) in ov.freeTransformHandles) {
                    val p = holder.canvasToView(hx, hy, size, rulerPx)
                    if (isRot) {
                        drawCircle(color = Color.White, radius = 8f, center = p)
                        drawCircle(
                            color = Color(0xFF2A86FA),
                            radius = 8f,
                            center = p,
                            style = Stroke(width = 2f),
                        )
                    } else {
                        drawRect(
                            color = Color.White,
                            topLeft = Offset(p.x - 6f, p.y - 6f),
                            size = Size(12f, 12f),
                        )
                        drawRect(
                            color = Color(0xFF2A86FA),
                            topLeft = Offset(p.x - 6f, p.y - 6f),
                            size = Size(12f, 12f),
                            style = Stroke(width = 2f),
                        )
                    }
                }
            }

            // 7. Curve pen committed nodes & interactive smooth curve preview
            if (ov.curvePoints.isNotEmpty()) {
                val pts = ov.curvePoints.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                if (pts.size >= 2) {
                    val path = Path().apply {
                        moveTo(pts[0].x, pts[0].y)
                        for (pt in pts.drop(1)) lineTo(pt.x, pt.y)
                    }
                    drawPath(path, color = Color(0xB8FA7A2E), style = Stroke(width = 2.0f))
                }
                for (pt in pts) {
                    drawCircle(color = Color.White, radius = 5.5f, center = pt)
                    drawCircle(
                        color = Color(0xFFFA7A2E),
                        radius = 5.5f,
                        center = pt,
                        style = Stroke(width = 2f),
                    )
                }
            }
            val cp = ov.curvePen
            if (cp.active || cp.previewPoints.isNotEmpty()) {
                val smoothPts = cp.previewPoints.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                if (smoothPts.size >= 2) {
                    val path = Path().apply {
                        moveTo(smoothPts[0].x, smoothPts[0].y)
                        for (pt in smoothPts.drop(1)) lineTo(pt.x, pt.y)
                    }
                    drawPath(
                        path,
                        color = Color(0x73000000),
                        style = Stroke(width = 4.2f, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                    drawPath(
                        path,
                        color = Color(0xF5FA7A2E),
                        style = Stroke(width = 2.5f, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                }
                val anchorV = cp.anchor?.let { holder.canvasToView(it.first, it.second, size, rulerPx) }
                val endV = cp.end?.let { holder.canvasToView(it.first, it.second, size, rulerPx) }
                val ctrlV = cp.control?.let { holder.canvasToView(it.first, it.second, size, rulerPx) }
                if (ctrlV != null) {
                    val dashEffect = PathEffect.dashPathEffect(floatArrayOf(7f, 7f), 0f)
                    if (anchorV != null) {
                        drawLine(
                            color = Color(0xD947BDFF),
                            start = anchorV,
                            end = ctrlV,
                            strokeWidth = 1.6f,
                            pathEffect = dashEffect,
                        )
                    }
                    if (endV != null) {
                        drawLine(
                            color = Color(0xD947BDFF),
                            start = endV,
                            end = ctrlV,
                            strokeWidth = 1.6f,
                            pathEffect = dashEffect,
                        )
                    }
                    drawCircle(color = Color(0xF23DB8FF), radius = 6f, center = ctrlV)
                    drawCircle(
                        color = Color.White,
                        radius = 6f,
                        center = ctrlV,
                        style = Stroke(width = 2f),
                    )
                }
                anchorV?.let {
                    drawCircle(color = Color.White, radius = 6.5f, center = it)
                    drawCircle(
                        color = Color(0xFFFA7A2E),
                        radius = 6.5f,
                        center = it,
                        style = Stroke(width = 2.2f),
                    )
                }
                endV?.let {
                    drawCircle(color = Color.White, radius = 6.5f, center = it)
                    drawCircle(
                        color = Color(0xFFFA7A2E),
                        radius = 6.5f,
                        center = it,
                        style = Stroke(width = 2.2f),
                    )
                }
            }

            // 7b. Photoshop-style vector pen path, Bezier handles, anchors & hover feedback
            val vp = ov.vectorPen
            if (vp.active) {
                val psBlue = Color(0xFF1E88E5)
                val psBlueRubber = Color(0xC71E88E5) // alpha 0.78
                val psBlueHandle = Color(0xD91E88E5) // alpha 0.85
                val contrastHalo = Color(0x8CFFFFFF) // alpha 0.55

                // 1. Main path curve (contrast halo + PS blue solid stroke)
                if (vp.curvePoints.size >= 2) {
                    val curvePts = vp.curvePoints.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                    val path = Path().apply {
                        moveTo(curvePts[0].x, curvePts[0].y)
                        for (pt in curvePts.drop(1)) lineTo(pt.x, pt.y)
                    }
                    drawPath(
                        path,
                        color = contrastHalo,
                        style = Stroke(width = 2.6f * d, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                    drawPath(
                        path,
                        color = psBlue,
                        style = Stroke(width = 1.5f * d, cap = StrokeCap.Round, join = StrokeJoin.Round),
                    )
                }

                // 2. Rubber-band live preview curve (dashed PS blue)
                if (vp.rubberPoints.size >= 2) {
                    val rubberPts = vp.rubberPoints.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                    val path = Path().apply {
                        moveTo(rubberPts[0].x, rubberPts[0].y)
                        for (pt in rubberPts.drop(1)) lineTo(pt.x, pt.y)
                    }
                    drawPath(
                        path,
                        color = psBlueRubber,
                        style = Stroke(
                            width = 1.3f * d,
                            cap = StrokeCap.Round,
                            join = StrokeJoin.Round,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(5f * d, 4f * d), 0f),
                        ),
                    )
                }

                // 3. Bezier control handles (lines + circular knobs)
                fun drawVpHandle(anchorV: Offset, handleV: Offset) {
                    drawLine(
                        color = psBlueHandle,
                        start = anchorV,
                        end = handleV,
                        strokeWidth = 1.0f * d,
                    )
                    drawCircle(color = Color.White, radius = 3.2f * d, center = handleV)
                    drawCircle(
                        color = psBlue,
                        radius = 3.2f * d,
                        center = handleV,
                        style = Stroke(width = 1.3f * d),
                    )
                }
                for (anc in vp.anchors) {
                    val ancV = holder.canvasToView(anc.pos.first, anc.pos.second, size, rulerPx)
                    anc.handleIn?.let { h ->
                        drawVpHandle(ancV, holder.canvasToView(h.first, h.second, size, rulerPx))
                    }
                    anc.handleOut?.let { h ->
                        drawVpHandle(ancV, holder.canvasToView(h.first, h.second, size, rulerPx))
                    }
                }

                // 4. Anchor squares (drawn above control handles)
                val halfBox = 3.0f * d
                val boxSize = Size(halfBox * 2f, halfBox * 2f)
                for (anc in vp.anchors) {
                    val ancV = holder.canvasToView(anc.pos.first, anc.pos.second, size, rulerPx)
                    val topLeft = Offset(ancV.x - halfBox, ancV.y - halfBox)
                    if (anc.selected) {
                        drawRect(color = psBlue, topLeft = topLeft, size = boxSize)
                        drawRect(
                            color = Color.White,
                            topLeft = topLeft,
                            size = boxSize,
                            style = Stroke(width = 1.2f * d),
                        )
                    } else {
                        drawRect(color = Color.White, topLeft = topLeft, size = boxSize)
                        drawRect(
                            color = psBlue,
                            topLeft = topLeft,
                            size = boxSize,
                            style = Stroke(width = 1.4f * d),
                        )
                    }
                }

                // 5. Hover interaction feedback
                vp.hoverPoint?.let { hpRaw ->
                    if (vp.hoverKind.isNotEmpty() && vp.hoverKind != "none") {
                        val hp = holder.canvasToView(hpRaw.first, hpRaw.second, size, rulerPx)
                        when (vp.hoverKind) {
                            "close" -> {
                                drawCircle(
                                    color = psBlue,
                                    radius = 7.5f * d,
                                    center = hp,
                                    style = Stroke(width = 1.8f * d),
                                )
                            }
                            "add" -> {
                                drawCircle(color = Color.White, radius = 4.5f * d, center = hp)
                                drawCircle(
                                    color = psBlue,
                                    radius = 4.5f * d,
                                    center = hp,
                                    style = Stroke(width = 1.3f * d),
                                )
                                val arm = 2.2f * d
                                drawLine(
                                    color = psBlue,
                                    start = Offset(hp.x - arm, hp.y),
                                    end = Offset(hp.x + arm, hp.y),
                                    strokeWidth = 1.2f * d,
                                    cap = StrokeCap.Round,
                                )
                                drawLine(
                                    color = psBlue,
                                    start = Offset(hp.x, hp.y - arm),
                                    end = Offset(hp.x, hp.y + arm),
                                    strokeWidth = 1.2f * d,
                                    cap = StrokeCap.Round,
                                )
                            }
                            "delete" -> {
                                drawCircle(
                                    color = Color(0xFFE53935),
                                    radius = 7.0f * d,
                                    center = hp,
                                    style = Stroke(width = 1.8f * d),
                                )
                            }
                            "convert" -> {
                                drawCircle(
                                    color = Color(0xFFFB8C00),
                                    radius = 7.0f * d,
                                    center = hp,
                                    style = Stroke(width = 1.8f * d),
                                )
                            }
                            "select" -> {
                                drawCircle(
                                    color = Color(0x471E88E5), // alpha ~0.28
                                    radius = 6.5f * d,
                                    center = hp,
                                )
                                drawCircle(
                                    color = psBlueHandle,
                                    radius = 6.5f * d,
                                    center = hp,
                                    style = Stroke(width = 1.2f * d),
                                )
                            }
                        }
                    }
                }
            }

            // 8. Text hover highlight border (rotated-aware 1px crisp contrasting solid frame)
            ov.textHover?.let { th ->
                val hoverCorners = if (th.corners.size == 4) {
                    th.corners.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                } else {
                    val hb = th.bounds
                    listOf(
                        holder.canvasToView(hb[0], hb[1], size, rulerPx),
                        holder.canvasToView(hb[2], hb[1], size, rulerPx),
                        holder.canvasToView(hb[2], hb[3], size, rulerPx),
                        holder.canvasToView(hb[0], hb[3], size, rulerPx),
                    )
                }
                val hBox = Path().apply {
                    moveTo(hoverCorners[0].x, hoverCorners[0].y)
                    lineTo(hoverCorners[1].x, hoverCorners[1].y)
                    lineTo(hoverCorners[2].x, hoverCorners[2].y)
                    lineTo(hoverCorners[3].x, hoverCorners[3].y)
                    close()
                }
                drawPath(hBox, color = Color(0xB8FFFFFF), style = Stroke(width = 2.2f * d))
                drawPath(hBox, color = Color(0xF538BDF8), style = Stroke(width = 1.0f * d))
            }

            // 8b. Active text session Photoshop-grade vector overlay:
            // creatingBox, selectionQuads, rotated box frame, IME preedit underlines, 8+1 handles, blinking caret.
            // (True text pixels are composited directly by Core `ActiveTextPreview`.)
            ov.textPreview?.takeIf { it.active }?.let { tp ->
                // 1. Live rubber-band creation box when dragging to create an area text box
                tp.creatingBox?.takeIf { it.size >= 4 }?.let { cb ->
                    val cPts = listOf(
                        holder.canvasToView(cb[0], cb[1], size, rulerPx),
                        holder.canvasToView(cb[2], cb[1], size, rulerPx),
                        holder.canvasToView(cb[2], cb[3], size, rulerPx),
                        holder.canvasToView(cb[0], cb[3], size, rulerPx),
                    )
                    val createPath = Path().apply {
                        moveTo(cPts[0].x, cPts[0].y)
                        lineTo(cPts[1].x, cPts[1].y)
                        lineTo(cPts[2].x, cPts[2].y)
                        lineTo(cPts[3].x, cPts[3].y)
                        close()
                    }
                    drawPath(createPath, color = Color(0x1A3B82F6))
                    drawPath(createPath, color = Color(0xE0FFFFFF), style = Stroke(width = 2.0f * d))
                    drawPath(
                        createPath,
                        color = Color(0xFA2563EB),
                        style = Stroke(
                            width = 1.25f * d,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(5f * d, 4f * d), 0f),
                        ),
                    )
                }

                // Resolve 4 view-space corners (prefer rotated `corners`, fallback to `bounds`)
                val viewCorners = if (tp.corners.size == 4) {
                    tp.corners.map { holder.canvasToView(it.first, it.second, size, rulerPx) }
                } else {
                    val l = tp.bounds[0]
                    val t = tp.bounds[1]
                    val r = tp.bounds[2]
                    val b = tp.bounds[3]
                    listOf(
                        holder.canvasToView(l, t, size, rulerPx),
                        holder.canvasToView(r, t, size, rulerPx),
                        holder.canvasToView(r, b, size, rulerPx),
                        holder.canvasToView(l, b, size, rulerPx),
                    )
                }

                // 2. Multi-line / multi-column selection quads (rotated-aware translucent Photoshop blue)
                if (tp.selectionQuads.isNotEmpty()) {
                    val selColor = Color(0x472563EB)
                    for (quad in tp.selectionQuads) {
                        if (quad.size < 4) continue
                        val qp0 = holder.canvasToView(quad[0].first, quad[0].second, size, rulerPx)
                        val qp1 = holder.canvasToView(quad[1].first, quad[1].second, size, rulerPx)
                        val qp2 = holder.canvasToView(quad[2].first, quad[2].second, size, rulerPx)
                        val qp3 = holder.canvasToView(quad[3].first, quad[3].second, size, rulerPx)
                        val selPath = Path().apply {
                            moveTo(qp0.x, qp0.y)
                            lineTo(qp1.x, qp1.y)
                            lineTo(qp2.x, qp2.y)
                            lineTo(qp3.x, qp3.y)
                            close()
                        }
                        drawPath(selPath, color = selColor)
                    }
                }

                // 3. Text box boundary frame
                val box = Path().apply {
                    moveTo(viewCorners[0].x, viewCorners[0].y)
                    lineTo(viewCorners[1].x, viewCorners[1].y)
                    lineTo(viewCorners[2].x, viewCorners[2].y)
                    lineTo(viewCorners[3].x, viewCorners[3].y)
                    close()
                }
                if (tp.isBoxMode) {
                    drawPath(box, color = Color(0x083B82F6))
                    drawPath(box, color = Color(0xE0FFFFFF), style = Stroke(width = 2.0f * d))
                    drawPath(
                        box,
                        color = Color(0xF52563EB),
                        style = Stroke(
                            width = 1.2f * d,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f * d, 3f * d), 0f),
                        ),
                    )
                } else {
                    drawPath(box, color = Color(0xCCFFFFFF), style = Stroke(width = 1.6f * d))
                    drawPath(
                        box,
                        color = Color(0xE03B82F6),
                        style = Stroke(
                            width = 1.0f * d,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f * d, 4f * d), 0f),
                        ),
                    )
                }

                // 4. IME preedit underlines (white halo + crisp accent line)
                if (tp.preeditUnderlines.isNotEmpty()) {
                    for ((p0, p1) in tp.preeditUnderlines) {
                        val u0 = holder.canvasToView(p0.first, p0.second, size, rulerPx)
                        val u1 = holder.canvasToView(p1.first, p1.second, size, rulerPx)
                        drawLine(
                            color = Color(0xDBFFFFFF),
                            start = u0,
                            end = u1,
                            strokeWidth = 3.2f * d,
                            cap = StrokeCap.Round,
                        )
                        drawLine(
                            color = Color(0xFA2563EB),
                            start = u0,
                            end = u1,
                            strokeWidth = 2.0f * d,
                            cap = StrokeCap.Round,
                        )
                    }
                }

                // 5. 8+1 vector transform handles (square scale handles + stalked circular rotation handle)
                if (tp.handles.isNotEmpty()) {
                    val topMid = Offset(
                        (viewCorners[0].x + viewCorners[1].x) * 0.5f,
                        (viewCorners[0].y + viewCorners[1].y) * 0.5f,
                    )
                    tp.handles.firstOrNull { it.kind == "rotate" }?.let { rotH ->
                        val rp = holder.canvasToView(rotH.pos.first, rotH.pos.second, size, rulerPx)
                        drawLine(
                            color = Color(0xD6FFFFFF),
                            start = topMid,
                            end = rp,
                            strokeWidth = 2.4f * d,
                        )
                        drawLine(
                            color = Color(0xF02563EB),
                            start = topMid,
                            end = rp,
                            strokeWidth = 1.1f * d,
                        )
                    }
                    val handleHalf = 3.5f * d
                    val handleSize = Size(handleHalf * 2f, handleHalf * 2f)
                    for (handle in tp.handles) {
                        val hp = holder.canvasToView(handle.pos.first, handle.pos.second, size, rulerPx)
                        if (handle.kind == "rotate") {
                            drawCircle(color = Color.White, radius = 4.5f * d, center = hp)
                            drawCircle(
                                color = Color(0xFF2563EB),
                                radius = 4.5f * d,
                                center = hp,
                                style = Stroke(width = 1.4f * d),
                            )
                            drawCircle(color = Color(0xFF2563EB), radius = 1.4f * d, center = hp)
                        } else {
                            val topLeft = Offset(hp.x - handleHalf, hp.y - handleHalf)
                            drawRect(color = Color.White, topLeft = topLeft, size = handleSize)
                            drawRect(
                                color = Color(0xFF2563EB),
                                topLeft = topLeft,
                                size = handleSize,
                                style = Stroke(width = 1.3f * d),
                            )
                        }
                    }
                } else {
                    val handleHalf = 3.5f * d
                    val handleSize = Size(handleHalf * 2f, handleHalf * 2f)
                    for (corner in viewCorners) {
                        val topLeft = Offset(corner.x - handleHalf, corner.y - handleHalf)
                        drawRect(color = Color.White, topLeft = topLeft, size = handleSize)
                        drawRect(
                            color = Color(0xFF2563EB),
                            topLeft = topLeft,
                            size = handleSize,
                            style = Stroke(width = 1.3f * d),
                        )
                    }
                }

                // 6. Blinking vector caret (0.53s cycle; visible when no selection or during IME preedit)
                if ((!tp.hasSelection || tp.hasPreedit) && caretVisible) {
                    tp.caret?.let { (c0, c1) ->
                        val p0 = holder.canvasToView(c0.first, c0.second, size, rulerPx)
                        val p1 = holder.canvasToView(c1.first, c1.second, size, rulerPx)
                        drawLine(
                            color = Color(0xE6FFFFFF),
                            start = p0,
                            end = p1,
                            strokeWidth = 3.2f * d,
                            cap = StrokeCap.Round,
                        )
                        drawLine(
                            color = Color(0xFF185CE8),
                            start = p0,
                            end = p1,
                            strokeWidth = 1.8f * d,
                            cap = StrokeCap.Round,
                        )
                    }
                }
            }

            // 9. Tool-aware cursor overlay (uses local hover position so pure hover skips JSON parsing)
            val cursorCenter = if (ov.cursorResizing) {
                holder.canvasToView(ov.cursorX, ov.cursorY, size, rulerPx)
            } else {
                hoverViewPos
            }
            if (cursorCenter != null && !spacePressed) {
                if (ov.cursorKind == "brush") {
                    val polledLiveDiam = MisaRinCanvasBridge.liveBrushCursorDiameter()
                    val effectiveDiam = when {
                        polledLiveDiam > 0.0 -> polledLiveDiam
                        liveBrushCursorDiam > 0.0 -> liveBrushCursorDiam
                        else -> ov.cursorDiameter
                    }
                    val screenDiam = if (effectiveDiam.isFinite() && effectiveDiam > 0.0) {
                        (effectiveDiam * z).toFloat()
                    } else {
                        1f
                    }
                    val radius = max(0.5f, screenDiam * 0.5f)
                    val ringW = 1f * d
                    val outerRadius = radius + ringW
                    val innerRadius = max(radius - ringW, 0f)
                    drawCircle(
                        color = Color.White,
                        radius = outerRadius,
                        center = cursorCenter,
                        style = Stroke(width = ringW),
                    )
                    drawCircle(
                        color = Color.Black,
                        radius = radius,
                        center = cursorCenter,
                        style = Stroke(width = ringW),
                    )
                    if (innerRadius > 0f) {
                        drawCircle(
                            color = Color.White,
                            radius = innerRadius,
                            center = cursorCenter,
                            style = Stroke(width = ringW),
                        )
                    } else {
                        drawRect(
                            color = Color.White,
                            topLeft = Offset(cursorCenter.x - ringW * 0.5f, cursorCenter.y - ringW * 0.5f),
                            size = Size(ringW, ringW),
                        )
                    }
                } else if (ov.cursorKind == "crosshair" ||
                    ov.cursorKind == "eyedropper" ||
                    ov.cursorKind == "bucket" ||
                    ov.cursorKind == "wand"
                ) {
                    val gap = 3.0f * d
                    val arm = 10.0f * d
                    for ((col, w) in listOf(Color(0xC7000000) to 2.5f * d, Color(0xF5FFFFFF) to 1.1f * d)) {
                        drawLine(col, Offset(cursorCenter.x - arm, cursorCenter.y), Offset(cursorCenter.x - gap, cursorCenter.y), strokeWidth = w)
                        drawLine(col, Offset(cursorCenter.x + gap, cursorCenter.y), Offset(cursorCenter.x + arm, cursorCenter.y), strokeWidth = w)
                        drawLine(col, Offset(cursorCenter.x, cursorCenter.y - arm), Offset(cursorCenter.x, cursorCenter.y - gap), strokeWidth = w)
                        drawLine(col, Offset(cursorCenter.x, cursorCenter.y + gap), Offset(cursorCenter.x, cursorCenter.y + arm), strokeWidth = w)
                    }
                    drawCircle(color = Color(0xF5FFFFFF), radius = 1.25f * d, center = cursorCenter)
                }
            }
        }

        // 18dp Studio Darkroom Pixel Rulers (top + left + "px" corner + hover indicator hairlines)
        if (size.width > rulerPx && size.height > rulerPx) {
            val rulerBg = Color(chrome.rulerBg)
            val rulerBorder = Color(chrome.rulerBorder)
            val majorTick = Color(chrome.rulerMajor)
            val minorTick = Color(chrome.rulerMinor)
            val indicatorColor = if (theme.dark) Color(0xF0FFFFFF) else Color(0xEB111115)
            val step = selectRulerStep(ov.zoom, d)
            val subCount = if (step >= 4.0) (if (step.toInt() % 4 == 0) 4 else 5) else 1
            val subStep = step / subCount.toDouble()
            val originX = rulerPx.toDouble() + paintW * 0.5 + ov.panX - holder.canvasWidth * 0.5 * ov.zoom
            val originY = rulerPx.toDouble() + paintH * 0.5 + ov.panY - holder.canvasHeight * 0.5 * ov.zoom

            // Top ruler
            clipRect(rulerPx, 0f, size.width, rulerPx) {
                drawRect(color = rulerBg, topLeft = Offset(rulerPx, 0f), size = Size(paintW, rulerPx))
                val minCX = (rulerPx - originX) / max(0.05, ov.zoom)
                val maxCX = (size.width - originX) / max(0.05, ov.zoom)
                var cxVal = floor(minCX / step) * step - step
                val endCX = ceil(maxCX / step) * step + step
                while (cxVal <= endCX) {
                    for (s in 0 until subCount) {
                        val tc = cxVal + s * subStep
                        val sx = (originX + tc * ov.zoom).toFloat()
                        if (sx < rulerPx - d || sx > size.width + d) continue
                        val isMajor = s == 0
                        val isMid = !isMajor && subCount == 4 && s == 2
                        val tickH = (if (isMajor) 7f else if (isMid) 5f else 3f) * d
                        drawLine(
                            color = if (isMajor) majorTick else minorTick,
                            start = Offset(sx, rulerPx - tickH),
                            end = Offset(sx, rulerPx),
                            strokeWidth = d,
                        )
                        if (isMajor) {
                            val displayVal = if (ov.mirrorPreview) (holder.canvasWidth - tc) else tc
                            drawContext.canvas.nativeCanvas.drawText(
                                displayVal.roundToInt().toString(),
                                sx + 2.5f * d,
                                9.5f * d,
                                rulerPaint,
                            )
                        }
                    }
                    cxVal += step
                }
                drawLine(
                    color = rulerBorder,
                    start = Offset(rulerPx, rulerPx - 0.5f * d),
                    end = Offset(size.width, rulerPx - 0.5f * d),
                    strokeWidth = d,
                )
            }

            // Left ruler
            clipRect(0f, rulerPx, rulerPx, size.height) {
                drawRect(color = rulerBg, topLeft = Offset(0f, rulerPx), size = Size(rulerPx, paintH))
                val minCY = (rulerPx - originY) / max(0.05, ov.zoom)
                val maxCY = (size.height - originY) / max(0.05, ov.zoom)
                var cyVal = floor(minCY / step) * step - step
                val endCY = ceil(maxCY / step) * step + step
                while (cyVal <= endCY) {
                    for (s in 0 until subCount) {
                        val tc = cyVal + s * subStep
                        val sy = (originY + tc * ov.zoom).toFloat()
                        if (sy < rulerPx - d || sy > size.height + d) continue
                        val isMajor = s == 0
                        val isMid = !isMajor && subCount == 4 && s == 2
                        val tickW = (if (isMajor) 7f else if (isMid) 5f else 3f) * d
                        drawLine(
                            color = if (isMajor) majorTick else minorTick,
                            start = Offset(rulerPx - tickW, sy),
                            end = Offset(rulerPx, sy),
                            strokeWidth = d,
                        )
                        if (isMajor) {
                            val nc = drawContext.canvas.nativeCanvas
                            nc.save()
                            nc.translate(9.5f * d, sy - 2.5f * d)
                            nc.rotate(-90f)
                            nc.drawText(tc.roundToInt().toString(), 0f, 0f, rulerPaint)
                            nc.restore()
                        }
                    }
                    cyVal += step
                }
                drawLine(
                    color = rulerBorder,
                    start = Offset(rulerPx - 0.5f * d, rulerPx),
                    end = Offset(rulerPx - 0.5f * d, size.height),
                    strokeWidth = d,
                )
            }

            // 1px bright white real-time hover/active cursor hairlines
            val indicatorPt = if (ov.cursorResizing) {
                holder.canvasToView(ov.cursorX, ov.cursorY, size, rulerPx)
            } else {
                hoverViewPos
            }
            if (indicatorPt != null) {
                if (indicatorPt.x in rulerPx..size.width) {
                    drawLine(
                        color = indicatorColor,
                        start = Offset(indicatorPt.x, 0f),
                        end = Offset(indicatorPt.x, rulerPx),
                        strokeWidth = d,
                    )
                }
                if (indicatorPt.y in rulerPx..size.height) {
                    drawLine(
                        color = indicatorColor,
                        start = Offset(0f, indicatorPt.y),
                        end = Offset(rulerPx, indicatorPt.y),
                        strokeWidth = d,
                    )
                }
            }

            // Top-left 18dp corner box with micro "px" label
            drawRect(color = rulerBg, topLeft = Offset.Zero, size = Size(rulerPx, rulerPx))
            drawLine(
                color = rulerBorder,
                start = Offset(rulerPx - 0.5f * d, 0f),
                end = Offset(rulerPx - 0.5f * d, rulerPx),
                strokeWidth = d,
            )
            drawLine(
                color = rulerBorder,
                start = Offset(0f, rulerPx - 0.5f * d),
                end = Offset(rulerPx, rulerPx - 0.5f * d),
                strokeWidth = d,
            )
            val unitText = "px" // bern-ignore-l10n
            drawContext.canvas.nativeCanvas.drawText(
                unitText,
                3.5f * d,
                11.5f * d,
                cornerPaint,
            )
        }
        }
    }
}
