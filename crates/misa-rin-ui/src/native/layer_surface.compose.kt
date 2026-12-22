import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isCtrlPressed
import androidx.compose.ui.input.pointer.isMetaPressed
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.isShiftPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import kotlin.math.floor

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val current by rememberUpdatedState(props)
    val handlers by rememberUpdatedState(actions)
    var editing by remember { mutableStateOf(false) }
    var height by remember { mutableIntStateOf(1) }
    var lastShift by remember { mutableStateOf(false) }
    var lastPrimary by remember { mutableStateOf(false) }
    fun selectIfUnselected() { if (!current.selected) handlers.selectRow() }
    fun selectSingle() { if (!current.selected || current.multiSelected) handlers.selectRow() }

    Box(Modifier.fillMaxSize().onSizeChanged { height = it.height.coerceAtLeast(1) }
        .semantics {
            contentDescription = props.layerName
            role = Role.Button
            selected = props.selected
            onClick { selectSingle(); true }
            customActions = listOf(CustomAccessibilityAction(props.layerNameLabel) {
                selectIfUnselected(); editing = true; true
            })
        }
        .pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    if (event.type == PointerEventType.Press) {
                        if (event.buttons.isSecondaryPressed) {
                            if (!current.selected) handlers.contextSelectRow()
                        } else {
                            val mods = event.keyboardModifiers
                            lastShift = mods.isShiftPressed
                            lastPrimary = mods.isCtrlPressed || mods.isMetaPressed
                        }
                    }
                }
            }
        }
        .pointerInput(Unit) {
            detectTapGestures(
                onPress = {
                    if (tryAwaitRelease()) {
                        when {
                            lastShift -> handlers.rangeSelectRow()
                            lastPrimary -> handlers.toggleSelectRow()
                            else -> selectSingle()
                        }
                    }
                },
                onDoubleTap = {
                    if (!lastShift && !lastPrimary) {
                        selectIfUnselected()
                        editing = true
                    }
                }
            )
        }
        .pointerInput(Unit) {
            var dest = -1L
            detectDragGesturesAfterLongPress(
                onDragStart = {
                    if (!lastShift && !lastPrimary) selectIfUnselected()
                    dest = -1L
                },
                onDrag = { change, _ ->
                    change.consume()
                    val row = current.rowIndex
                    val delta = floor(change.position.y / height).toLong()
                    val target = (row + delta).coerceIn(0L, (current.rowCount - 1L).coerceAtLeast(0L))
                    dest = if (target == row) -1L else target
                    handlers.setMoveTo(dest)
                },
                onDragEnd = {
                    if (dest >= 0) handlers.reorder()
                    handlers.setMoveTo(-1L)
                },
                onDragCancel = { handlers.setMoveTo(-1L) }
            )
        }) {
        if (editing) {
            var name by remember { mutableStateOf(props.layerName) }
            val focus = remember { FocusRequester() }
            DisposableEffect(Unit) {
                handlers.setRenameOpen(true)
                onDispose { handlers.setRenameOpen(false) }
            }
            LaunchedEffect(props.selected) { if (!props.selected) editing = false }
            fun save() {
                if (name.isBlank()) return
                if (name.trim() != props.layerName) actions.setLayerName(name.trim())
                editing = false
            }
            Popup(alignment = Alignment.TopEnd, offset = IntOffset(0, height),
                onDismissRequest = { editing = false }, properties = PopupProperties(focusable = true)) {
                Surface(shape = MaterialTheme.shapes.small, color = theme.surface, shadowElevation = 6.dp) {
                    Column(Modifier.width(244.dp).padding(12.dp)) {
                        OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true,
                            label = { Text(props.layerNameLabel) }, modifier = Modifier.focusRequester(focus),
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                            keyboardActions = KeyboardActions(onDone = { save() }))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                            TextButton(onClick = { editing = false }) { Text(props.cancelText) }
                            TextButton(onClick = { save() }, enabled = name.isNotBlank()) { Text(props.saveText) }
                        }
                    }
                }
                LaunchedEffect(Unit) { focus.requestFocus() }
            }
        }
    }
}
