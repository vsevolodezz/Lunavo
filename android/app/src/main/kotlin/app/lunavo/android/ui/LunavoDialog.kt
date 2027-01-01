package app.lunavo.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider

/** The window owns back/outside dismissal; one app-owned surface owns all dialog content. */
@Composable
internal fun LunavoDialog(
    title: String, confirm: String, onConfirm: () -> Unit, onDismiss: () -> Unit,
    cancel: String? = "Отмена", destructive: Boolean = false, busy: Boolean = false,
    enabled: Boolean = true, body: @Composable ColumnScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Dialog(onDismissRequest = { if (!busy) onDismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnBackPress = !busy, dismissOnClickOutside = !busy)) {
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        SideEffect { window?.setDimAmount(.44f) }
        BoxWithConstraints {
            val dims = productDialogSize(maxWidth.value,maxHeight.value)
            Surface(Modifier.width(dims.width.dp).heightIn(max = dims.maxHeight.dp).semantics { paneTitle = title },
                shape = RoundedCornerShape(24.dp), color = colors.surfaceContainer, contentColor = colors.onSurface,
                border = BorderStroke(1.dp, colors.surfaceContainerHigh)) {
                Column(Modifier.fillMaxWidth().padding(dims.padding.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Column(Modifier.weight(1f, fill = false).fillMaxWidth().verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(title, fontSize = 24.sp, lineHeight = 29.sp, fontWeight = FontWeight.SemiBold)
                        if (busy) Text("Выполняем запрос…", style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
                        CompositionLocalProvider(LocalContentColor provides colors.onSurfaceVariant) {
                            ProvideTextStyle(MaterialTheme.typography.bodyMedium.copy(fontSize = 14.sp)) { body() }
                        }
                    }
                    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        if (cancel != null) Button(onClick = onDismiss, enabled = !busy,
                            modifier = Modifier.heightIn(min = 48.dp), shape = RoundedCornerShape(18.dp),
                            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = colors.surfaceContainerHigh, contentColor = colors.onSurface)) {
                            Text(cancel)
                        }
                        Button(onClick = onConfirm, enabled = enabled && !busy, shape = RoundedCornerShape(18.dp),
                            modifier = Modifier.heightIn(min = 48.dp), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = if (destructive) Color(0xFFAA2D36) else colors.primary,
                                contentColor = if (destructive) Color.White else colors.onPrimary)) {
                            Text(confirm)
                        }
                    }
                }
            }
        }
    }
}
