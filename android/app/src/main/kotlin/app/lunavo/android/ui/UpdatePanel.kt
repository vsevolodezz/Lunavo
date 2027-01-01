package app.lunavo.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.update.UpdateStore

/** Same compact, scroll-friendly Lunavo update card for the profile and signed-out screen. */
@Composable
internal fun UpdatePanel(updates: UpdateStore, onlyWhenAvailable: Boolean = false) {
    if (!updates.enabled) {
        if (!onlyWhenAvailable) Text("Тестовая сборка · обновления стабильной версии отключены",
            style = MaterialTheme.typography.bodySmall)
        return
    }
    val state by updates.state.collectAsStateWithLifecycle()
    val asset = state.available
    if (onlyWhenAvailable && asset == null) return
    val colors = MaterialTheme.colorScheme
    Surface(
        modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(22.dp),
        color = if (asset != null) colors.secondaryContainer else colors.surfaceContainer,
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(if (asset != null) "Доступно обновление ${asset.version}" else "Обновление Lunavo",
                style = MaterialTheme.typography.titleMedium)
            Text("Версия ${updates.currentVersion} · проверка каждые 3 часа", style = MaterialTheme.typography.bodySmall)
            if (state.checking) LinearProgressIndicator(Modifier.fillMaxWidth())
            else if (state.checkMessage.isNotBlank()) Text(state.checkMessage, style = MaterialTheme.typography.bodySmall)
            if (asset != null) {
                val action: () -> Unit = when {
                    state.downloading -> updates::cancelDownload
                    state.ready -> updates::install
                    asset.sha256 != null -> updates::download
                    else -> updates::openRelease
                }
                val label = when {
                    state.downloading -> "Отменить"
                    state.ready -> "Установить"
                    asset.sha256 != null -> "Скачать обновление"
                    else -> "Открыть GitHub"
                }
                if (state.downloading) {
                    Text("Скачивание · ${state.progress}%", style = MaterialTheme.typography.bodyMedium)
                    LinearProgressIndicator(progress = { state.progress / 100f }, modifier = Modifier.fillMaxWidth())
                }
                if (asset.sha256 == null) Text("Нет контрольной суммы для безопасного автоматического скачивания.", style = MaterialTheme.typography.bodySmall)
                if (state.downloadMessage.isNotBlank()) Text(state.downloadMessage, style = MaterialTheme.typography.bodyMedium)
                FilledTonalButton(onClick = action, enabled = !state.checking,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(label) }
                if (asset.sha256 != null && !state.downloading)
                    TextButton(onClick = updates::openRelease, modifier = Modifier.fillMaxWidth()) { Text("Релиз на GitHub") }
            }
            if (!state.downloading) TextButton(onClick = { updates.check(force = true) }, enabled = !state.checking,
                modifier = Modifier.fillMaxWidth()) { Text("Проверить обновления") }
        }
    }
}
