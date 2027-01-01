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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val current by rememberUpdatedState(props)
    val handlers by rememberUpdatedState(actions)
    var editing by remember { mutableStateOf(false) }
    var height by remember { mutableIntStateOf(1) }
    fun activate() { if (!current.active) handlers.selectTab() }

    Box(Modifier.fillMaxSize().onSizeChanged { height = it.height.coerceAtLeast(1) }
        .semantics {
            contentDescription = props.tabTitle
            role = Role.Tab
            selected = props.active
            onClick { activate(); true }
            customActions = listOf(CustomAccessibilityAction(props.tabTitleLabel) {
                activate(); editing = true; true
            })
        }
        .pointerInput(Unit) {
            detectTapGestures(
                onPress = {
                    if (tryAwaitRelease()) {
                        activate()
                    }
                },
                onDoubleTap = {
                    activate()
                    editing = true
                }
            )
        }) {
        if (editing) {
            var field by remember {
                mutableStateOf(
                    TextFieldValue(
                        text = props.tabTitle,
                        selection = TextRange(0, props.tabTitle.length),
                    )
                )
            }
            var sawActive by remember { mutableStateOf(props.active) }
            val focus = remember { FocusRequester() }
            DisposableEffect(Unit) {
                handlers.setRenameOpen(true)
                onDispose { handlers.setRenameOpen(false) }
            }
            LaunchedEffect(props.active) {
                if (props.active) {
                    sawActive = true
                } else if (sawActive) {
                    editing = false
                }
            }
            fun save() {
                val trimmed = field.text.trim()
                if (trimmed.isEmpty()) return
                if (trimmed != current.tabTitle) handlers.setTabTitle(trimmed)
                editing = false
            }
            Popup(
                alignment = Alignment.TopStart,
                offset = IntOffset(0, height),
                onDismissRequest = { editing = false },
                properties = PopupProperties(focusable = true),
            ) {
                Surface(shape = MaterialTheme.shapes.small, color = theme.surface, shadowElevation = 6.dp) {
                    Column(Modifier.width(244.dp).padding(12.dp)) {
                        OutlinedTextField(
                            value = field,
                            onValueChange = { field = it },
                            singleLine = true,
                            label = { Text(props.tabTitleLabel) },
                            modifier = Modifier.focusRequester(focus),
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                            keyboardActions = KeyboardActions(onDone = { save() }),
                        )
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                            TextButton(onClick = { editing = false }) { Text(props.cancelText) }
                            TextButton(onClick = { save() }, enabled = field.text.isNotBlank()) { Text(props.saveText) }
                        }
                    }
                }
                LaunchedEffect(Unit) { focus.requestFocus() }
            }
        }
    }
}
