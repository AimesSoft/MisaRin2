import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs

// In-process JNI bridge backed by `misa-rin-core/src/native_bridge.rs` inside `libbern_app.so`.
internal object MisaRinFloatingDragBarBridge {
    external fun nativeCardFocus(cardIdUtf8: ByteArray): Int
    external fun nativeCardDrag(cardIdUtf8: ByteArray, dx: Double, dy: Double): Int
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val density = LocalDensity.current.density.coerceAtLeast(1f)
    val latestCardId by rememberUpdatedState(props.cardId)
    val latestFocusCard by rememberUpdatedState(actions.focusCard)
    var layoutCoords by remember { mutableStateOf<LayoutCoordinates?>(null) }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned { coords -> layoutCoords = coords }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val cardId = latestCardId
                    if (cardId.isNotEmpty()) {
                        runCatching {
                            MisaRinFloatingDragBarBridge.nativeCardFocus(
                                cardId.toByteArray(Charsets.UTF_8),
                            )
                        }
                    }
                    latestFocusCard()

                    // Track pointer in window coordinates (immune to parent card movement -> zero jitter).
                    var lastWindowPos = layoutCoords
                        ?.takeIf { it.isAttached }
                        ?.localToWindow(down.position)
                        ?: down.position
                    down.consume()

                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == down.id }
                            ?: event.changes.firstOrNull()
                            ?: break
                        if (!change.pressed) {
                            change.consume()
                            break
                        }

                        val curWindowPos = layoutCoords
                            ?.takeIf { it.isAttached }
                            ?.localToWindow(change.position)
                            ?: change.position
                        val dxDp = ((curWindowPos.x - lastWindowPos.x) / density).toDouble()
                        val dyDp = ((curWindowPos.y - lastWindowPos.y) / density).toDouble()
                        lastWindowPos = curWindowPos

                        val activeId = latestCardId
                        if (activeId.isNotEmpty() &&
                            dxDp.isFinite() &&
                            dyDp.isFinite() &&
                            (abs(dxDp) > 1e-4 || abs(dyDp) > 1e-4)
                        ) {
                            runCatching {
                                MisaRinFloatingDragBarBridge.nativeCardDrag(
                                    activeId.toByteArray(Charsets.UTF_8),
                                    dxDp,
                                    dyDp,
                                )
                            }
                        }
                        change.consume()
                    }
                }
            }
            .padding(start = 8.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        BasicText(
            text = "⋮⋮",
            style = TextStyle(
                color = theme.textSecondary.copy(alpha = 0.55f),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
            ),
            maxLines = 1,
        )
        BasicText(
            text = props.title,
            modifier = Modifier.weight(1f),
            style = TextStyle(
                color = theme.textPrimary,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
