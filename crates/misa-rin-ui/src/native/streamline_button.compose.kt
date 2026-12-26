import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.*
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import kotlin.math.PI
import kotlin.math.sin

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        StrokeSwitch(props, actions, theme, pressure = false)
        StrokeSwitch(props, actions, theme, pressure = true)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StrokeSwitch(props: Props, actions: Actions, theme: Theme, pressure: Boolean) {
    val width = if (pressure) 130 else 106
    val on = if (pressure) props.virtualPressure else props.penStreamline
    val title = if (pressure) props.virtualPressureLabel else props.penStreamlineLabel
    val caption = if (pressure) props.pressureCaption else props.caption
    val hint = if (pressure) props.pressureHint else props.hint
    val t = remember { Animatable(if (on) 1f else 0f) }
    LaunchedEffect(on) {
        t.animateTo(if (on) 1f else 0f, tween(115, easing = Easing { u ->
            val v = 1f - u
            1f - v * v * v
        }))
    }
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val hovered by interaction.collectIsHoveredAsState()
    var hintOpen by remember { mutableStateOf(false) }
    LaunchedEffect(hovered, bernTooltipsEnabled.value) {
        if (!bernTooltipsEnabled.value) {
            hintOpen = false
        } else if (hovered) {
            kotlinx.coroutines.delay(380)
            if (bernTooltipsEnabled.value) {
                hintOpen = true
            }
        } else {
            hintOpen = false
        }
    }
    val status = if (on) props.onText else props.offText
    Box(Modifier.size(width.dp, 28.dp)
        .hoverable(interaction)
        .combinedClickable(interactionSource = interaction, indication = null, role = Role.Switch,
            onLongClick = { if (bernTooltipsEnabled.value) hintOpen = true }, onClick = {
                if (pressure) actions.setVirtualPressure(!on) else actions.setPenStreamline(!on)
            })
        .semantics(mergeDescendants = true) {
            contentDescription = title
            toggleableState = ToggleableState(on)
        }) {
        Canvas(Modifier.matchParentSize()) {
            val k = 1.dp.toPx()
            val radius = CornerRadius(1.5f * k)
            val bounds = Size((width-1)*k, 27*k)
            drawRoundRect(theme.role(if (pressed) "selection.background" else if (hovered) "fill.strong" else "fill.subtle"), Offset(k/2,k/2), bounds, radius)
            drawRoundRect(if (pressed) theme.textPrimary else if (hovered) theme.textSecondary else theme.border, Offset(k/2,k/2), bounds, radius, style = Stroke(k))
            val progress = t.value.toDouble()
            val path = Path()
            for (edge in 0..1) for (i in 0..56) {
                val u = (if (edge == 0) i else 56-i) / 56.0
                val env = sin(PI*u)
                val x = (width-67 + 38*u).toFloat()*k
                val y = if (pressure) 17 - 6*u else 14 - 3.9*sin(2*PI*u) + 2.55*(1-progress)*env*sin(9*PI*u)
                val r = if (pressure) 1.5*(1-progress) + 3.5*progress*env else 0.5 + 1.1*env*(0.65 + 0.35*progress)
                val yy = (if (edge == 0) y-r else y+r).toFloat()*k
                if (edge == 0 && i == 0) path.moveTo(x,yy) else path.lineTo(x,yy)
            }
            path.close()
            drawPath(path, theme.textPrimary, alpha = 0.68f + 0.32f * t.value)
            drawRect(theme.border, Offset((width-24)*k,5*k), Size(k,18*k))
        }
        BasicText(caption, Modifier.align(Alignment.CenterStart).offset(x=6.dp),
            style=TextStyle(color=theme.textPrimary, fontSize=12.sp))
        Box(Modifier.align(Alignment.CenterEnd).size(24.dp,28.dp), contentAlignment=Alignment.Center) {
            BasicText(status, style=TextStyle(color=theme.textPrimary.copy(alpha = if (on) 1f else 0.8f), fontSize=12.sp))
        }
        if (hintOpen && bernTooltipsEnabled.value) {
            val dy = with(androidx.compose.ui.platform.LocalDensity.current) { 35.dp.roundToPx() }
            Popup(Alignment.TopStart, offset=IntOffset(0,dy), onDismissRequest={ hintOpen=false },
                properties=PopupProperties(focusable=true)) {
                Column(Modifier.sizeIn(maxWidth=242.dp).background(theme.role("surface.raised"), RoundedCornerShape(4.dp)).padding(10.dp)) {
                    BasicText(title, style=TextStyle(color=theme.textPrimary,fontSize=13.sp))
                    BasicText(hint, style=TextStyle(color=theme.textSecondary,fontSize=12.sp))
                }
            }
        }
    }
}
