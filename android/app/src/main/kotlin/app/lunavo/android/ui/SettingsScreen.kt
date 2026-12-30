package app.lunavo.android.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.material3.SwitchDefaults
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.App
import app.lunavo.android.playback.EqualizerConfig
import app.lunavo.android.playback.EqualizerBandDraft
import app.lunavo.android.playback.PlaybackQuality
import app.lunavo.android.data.Pref
import app.lunavo.android.data.DEFAULT_THEME_SEED
import app.lunavo.android.data.showOfflineSettings
import app.lunavo.android.data.offlineStatusForUi
import kotlin.math.roundToInt

private val THEMES = listOf("system", "light", "dark")
private val THEME_LABELS = listOf("Системная", "Светлая", "Тёмная")

private val QUALITIES = PlaybackQuality.options
private val QUALITY_LABELS = listOf("Без потерь", "Высокое", "Обычное")
private val QUALITY_HINTS = mapOf(
    "lossless" to "FLAC, если трек есть без потерь; иначе — AAC. Около 25 МБ на трек",
    "hq" to "AAC или MP3 высокого битрейта",
    "nq" to "Низкий битрейт — экономит трафик",
)

private val ACCENTS = listOf(DEFAULT_THEME_SEED, "#FFCC00", "#FF6D00", "#E8175D", "#6750A4", "#00A3FF", "#00BFA5", "#1DB954")

/** Способ → название и пояснение — те же, что в настройках десктопного клиента. */
private val TRANSITIONS = listOf(
    Triple("wipe", "Шторка", "Новые цвета и фон въезжают сбоку: слева направо — следующий трек, справа налево — предыдущий"),
    Triple("ripple", "Волна от обложки", "Новые цвета и фон расходятся от обложки фигурой с волнистым краем"),
    Triple("dissolve", "Растворение", "Старые цвета и фон спокойно тают, проявляя новые"),
    Triple("liquid", "Перетекание", "Старая картинка растекается и тает неровной волной в сторону перехода"),
)
private val BACKDROPS = listOf(
    Triple("gauss", "Мягкое", "Ровное размытие без пятен и полос: обложка плавно растворяется в цвете"),
    Triple("glass", "Матовое стекло", "Обложка угадывается, как за матовым стеклом; поверх — мелкое зерно"),
    Triple("palette", "Градиент", "Без обложки: плавный градиент из цветов темы"),
    Triple("blobs", "Пятна", "Крупные цветовые пятна"),
)

/** Настройки (перенос SettingsPage.qml): группы-карточки с заголовком и значком, строки «подпись — контрол». */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(app: App, contentPadding: PaddingValues) {
    val settings = app.settings
    val account = app.session.account
    val colors = MaterialTheme.colorScheme
    var confirmSignOut by remember { mutableStateOf(false) }
    var confirmClear by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp)
            .padding(top = contentPadding.calculateTopPadding(), bottom = contentPadding.calculateBottomPadding() + 16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(22.dp)) {
            SettingsCard("Аккаунт", "person", boxed = true) {
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val compact = maxWidth < 270.dp || androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
                    val accountInfo: @Composable (Modifier) -> Unit = { modifier ->
                        Row(modifier, verticalAlignment = Alignment.CenterVertically) {
                            Avatar(account?.displayName.orEmpty(), size = 48.dp)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                Text(account?.displayName.orEmpty(), style = MaterialTheme.typography.bodyLarge)
                                Text(listOf(account?.login.orEmpty(), if (account?.hasPlus == true) "Плюс" else "без Плюса")
                                    .filter { it.isNotEmpty() }.joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
                            }
                        }
                    }
                    if (compact) Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        accountInfo(Modifier.fillMaxWidth())
                        FilledTonalButton(onClick = { confirmSignOut = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Выйти") }
                    } else Row(verticalAlignment = Alignment.CenterVertically) {
                        accountInfo(Modifier.weight(1f))
                        FilledTonalButton(onClick = { confirmSignOut = true }) { Text("Выйти") }
                    }
                }
            }

            UpdatePanel(app.updates)

            SettingsCard("Оформление", "palette") {
                val theme by settings.themeMode.flow.collectAsStateWithLifecycle()
                SettingRow("Тема", stacked = true) {
                    SettingsChoices(THEMES.zip(THEME_LABELS), theme, { settings.themeMode.value = it }, columns = 3)
                }
                val fromCover by settings.accentFromCover.flow.collectAsStateWithLifecycle()
                Toggle("Цвет из обложки", "Приложение перекрашивается под обложку играющего трека", settings.accentFromCover)
                val seed by settings.customSeed.flow.collectAsStateWithLifecycle()
                SettingRow("Акцентный цвет", if (fromCover) "Когда ничего не играет" else "Основной цвет приложения", stacked = true) {
                    BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val columns = fittingColumns(maxWidth.value, 4, 48f)
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        ACCENTS.chunked(columns).forEach { group ->
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
                                group.forEach { accent ->
                                    val selected = seed.equals(accent, ignoreCase = true)
                                    Box(Modifier.size(48.dp).clip(CircleShape).background(Color(android.graphics.Color.parseColor(accent)))
                                        .selectable(selected, role = Role.RadioButton, onClick = { settings.customSeed.value = accent })
                                        .semantics { contentDescription = "Акцент $accent" }, contentAlignment = Alignment.Center) {
                                        if (selected) Symbol("check", size = 22.dp, filled = true, tint = if (Color(android.graphics.Color.parseColor(accent)).luminance() > .179f) Color.Black else Color.White)
                                    }
                                }
                            }
                        }
                    }
                    }
                }
                Choice("Цветовая схема", SCHEME_VARIANTS.map { Triple(it.first, it.second, "") }, settings.schemeVariant)
                Choice("Смена цветов и фона", TRANSITIONS, settings.trackTransition)
                val backdrop by settings.backdropMode.flow.collectAsStateWithLifecycle()
                Choice("Фон из обложки", BACKDROPS, settings.backdropMode)
                val blur by settings.nowPlayingBlur.flow.collectAsStateWithLifecycle()
                SettingRow(
                    "Размытие фона плеера",
                    if (backdrop == "palette") "Градиент от обложки не зависит"
                    else "${(blur * 100).roundToInt()} % · 0 — чёткая обложка, 100 — только цвет",
                    stacked = true,
                    modifier = Modifier.alpha(if (backdrop == "palette") 0.5f else 1f),
                ) {
                    Steps(blur, 0f..1f, 19, enabled = backdrop != "palette") { settings.nowPlayingBlur.value = (it * 20).roundToInt() / 20f }
                }
                val drift by settings.nowPlayingDrift.flow.collectAsStateWithLifecycle()
                SettingRow(
                    "Плавание размытия",
                    if (drift > 0) "${(drift * 100).roundToInt()} % · цвета фона медленно переливаются, пока играет музыка"
                    else "Выключено — размытие неподвижно",
                    stacked = true,
                ) {
                    Steps(drift, 0f..1f, 19) { settings.nowPlayingDrift.value = (it * 20).roundToInt() / 20f }
                }
                Toggle("Рамка обложки вращается", "Пока играет музыка, фигурная рамка обложки медленно крутится; сама картинка стоит", settings.coverSpin)
                Toggle("Обложка дышит в такт", "В полноэкранном плеере обложка слегка пульсирует по громкости музыки", settings.coverPulse)
                Toggle("Атмосферный фон", "Размытая обложка играющего трека за всем приложением — слабым цветным свечением", settings.ambientBackground)
            }

            SettingsCard("Эквалайзер", "equalizer", boxed = true) {
                EqualizerPanel(settings.equalizer)
            }

            SettingsCard("Воспроизведение", "graphic_eq") {
                val quality by settings.quality.flow.collectAsStateWithLifecycle()
                SettingRow("Качество звука", QUALITY_HINTS[quality].orEmpty(), stacked = true) {
                    SettingsChoices(QUALITIES.zip(QUALITY_LABELS), quality, { settings.quality.value = it }, columns = 2)
                }
                val crossfade by settings.crossfade.flow.collectAsStateWithLifecycle()
                SettingRow(
                    "Плавный переход между треками",
                    if (crossfade > 0) "Следующий трек начинается за $crossfade с до конца текущего и плавно сменяет его"
                    else "Выключен — треки идут друг за другом без пауз",
                    stacked = true,
                ) {
                    Steps(crossfade.toFloat(), 0f..12f, 11) { settings.crossfade.value = it.roundToInt() }
                }
            }

            SettingsCard("", "cloud", boxed = true) {
                val permission by app.saynex.permission.collectAsStateWithLifecycle()
                val status by app.saynex.status.collectAsStateWithLifecycle()
                SettingRow("F#ck Censor", "Автоматическое обновление полного списка каждую минуту") {
                    HouseSwitch(permission.enabled, app.saynex::setEnabled)
                }
                Text(status, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
            }

            val done by app.downloads.done.collectAsStateWithLifecycle()
            val pending by app.downloads.pending.collectAsStateWithLifecycle()
            val offlineStatus by app.downloads.status.collectAsStateWithLifecycle()
            val offlinePermission by app.downloads.ownerPermission.collectAsStateWithLifecycle()
            val offlineCatalog by app.downloads.ownerCatalog.collectAsStateWithLifecycle()
            val canSaveNew = offlinePermission.enabled && offlineCatalog?.media?.values?.any { it.downloadAllowed } == true
            if (showOfflineSettings(canSaveNew, done.size, pending.size)) SettingsCard("Офлайн", "download") {
                val megabytes = done.values.sumOf { it.size } / (1024 * 1024)
                SettingRow(
                    "Скачано: ${tracksCount(done.size)}" + if (megabytes > 0) " · $megabytes МБ" else "",
                    when {
                        pending.isNotEmpty() -> listOf("В очереди ещё ${pending.size}", offlineStatusForUi(offlineStatus)).filter { it.isNotBlank() }.joinToString(" · ")
                        canSaveNew -> "Скачать доступные записи можно в меню трека или шапке списка."
                        else -> "Скачанные треки играют без сети."
                    },
                )
                if (canSaveNew || pending.isNotEmpty()) Toggle("Только по Wi-Fi", "Не тратить мобильный трафик на скачивание", settings.downloadOnWifiOnly)
                if (done.isNotEmpty() || pending.isNotEmpty()) {
                    TextButton(onClick = { confirmClear = true }) { Text("Удалить всё скачанное") }
                }
            }

            SettingsCard("О программе", "info") {
                SettingRow(
                    "Lunavo для Android",
                    "Lunavo — неофициальный музыкальный клиент с собственным оформлением. Шрифты: Google Sans (OFL), Material Symbols (Apache 2.0)",
                )
            }
        }
    }
    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text("Удалить всё скачанное?") },
            text = { Text("Файлы треков будут удалены с телефона, очередь скачивания — очищена.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmClear = false
                    app.downloads.clear()
                }) { Text("Удалить") }
            },
            dismissButton = { TextButton(onClick = { confirmClear = false }) { Text("Отмена") } },
        )
    }
    if (confirmSignOut) {
        AlertDialog(
            onDismissRequest = { confirmSignOut = false },
            title = { Text("Выйти из аккаунта?") },
            text = { Text("Токен будет удалён с этого телефона.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmSignOut = false
                    app.saynex.setEnabled(false)
                    app.session.signOut()
                }) { Text("Выйти") }
            },
            dismissButton = { TextButton(onClick = { confirmSignOut = false }) { Text("Отмена") } },
        )
    }
}

@Composable
private fun EqualizerPanel(pref: Pref<EqualizerConfig>) {
    val eq by pref.flow.collectAsStateWithLifecycle()
    SettingRow("Эквалайзер", "10 полос · ±12 дБ") {
        HouseSwitch(eq.enabled) { pref.value = pref.value.copy(enabled = it) }
    }
    if (eq.enabled) {
        val selected = EqualizerConfig.presets.entries.firstOrNull { it.value == eq.bands }?.key.orEmpty()
        SettingsChoices(EqualizerConfig.presets.keys.map { it to it }, selected,
            { name -> EqualizerConfig.presets[name]?.let { pref.value = EqualizerConfig(true, it) } }, columns = 2)
        val colors = MaterialTheme.colorScheme
        val fontScale = androidx.compose.ui.platform.LocalDensity.current.fontScale
        for ((index, hz) in EqualizerConfig.frequencies.withIndex()) {
            var draft by remember(index) { mutableStateOf<EqualizerBandDraft?>(null) }
            val preview = draft?.takeIf { it.base == eq }?.gain ?: eq.bands[index].toFloat()
            val value = preview.roundToInt()
            val frequency = if (hz >= 1000) "${hz / 1000} кГц" else "$hz Гц"
            val db = (if (value > 0) "+$value" else "$value") + " дБ"
            val slider: @Composable (Modifier) -> Unit = { modifier ->
                // Gains are whole dB. Native 1dB steps also make D-pad/TalkBack adjustments
                // effective; keep the track visually clean rather than drawing 23 tick marks.
                val sliderState = remember { SliderState(value = preview, steps = 23, trackRange = -12f..12f) }
                sliderState.value = preview
                Slider(state = sliderState, onValueChange = { gain ->
                    if (gain.isFinite()) draft = EqualizerBandDraft(draft?.base ?: pref.value, index, gain.coerceIn(-12f, 12f))
                }, onValueChangeFinished = {
                    val edit = draft
                    draft = null
                    edit?.commit(pref.value)?.let { pref.value = it }
                }, modifier = modifier.heightIn(min = 48.dp)
                    .semantics { contentDescription = "Частота $frequency, $db" },
                    track = { SliderDefaults.Track(sliderState = it, drawTick = { _, _ -> }) })
            }
            val reset: @Composable (Modifier) -> Unit = { modifier ->
                Box(modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
                    .clickable(role = Role.Button, onClickLabel = "Сбросить полосу $frequency") {
                        draft = null
                        val current = pref.value
                        EqualizerBandDraft(current, index, 0f).commit(current)?.let { pref.value = it }
                    }, contentAlignment = Alignment.Center) {
                    Text(db, color = if (value == 0) colors.onSurfaceVariant else colors.primary)
                }
            }
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                if (maxWidth < 268.dp || fontScale > 1.25f) {
                    Column {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically) {
                            Text(frequency, color = colors.onSurfaceVariant)
                            reset(Modifier.widthIn(min = 64.dp).padding(horizontal = 4.dp))
                        }
                        slider(Modifier.fillMaxWidth())
                    }
                } else Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(frequency, Modifier.width(58.dp), color = colors.onSurfaceVariant)
                    slider(Modifier.weight(1f))
                    reset(Modifier.width(64.dp))
                }
            }
        }
        TextButton(onClick = { pref.value = pref.value.copy(bands = EqualizerConfig.flat) },
            modifier = Modifier.fillMaxWidth()) { Text("Сбросить") }
        Text("Нажмите значение дБ для сброса полосы. Звук меняется после отпускания ползунка. Применяется к декодируемому звуку; высокие полосы выше частоты записи не задействуются. Усиление компенсируется для защиты от перегрузки.",
            style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
    }
}

/** Группа настроек: заголовок секции со значком + карточка. */
@Composable
private fun SettingsCard(title: String, icon: String, boxed: Boolean = false, rows: @Composable ColumnScope.() -> Unit) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (title.isNotEmpty()) Text(title, style = MaterialTheme.typography.titleLarge.copy(fontSize = 22.sp), fontWeight = FontWeight.SemiBold)
        if (boxed) Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(22.dp), color = colors.surfaceContainer) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(14.dp), content = rows)
        } else Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(14.dp), content = rows)
    }
}

/** Строка настройки: заголовок и пояснение слева, контрол справа; широкий контрол ([stacked]) — под подписью. */
@Composable
private fun SettingRow(
    title: String,
    description: String = "",
    stacked: Boolean = false,
    modifier: Modifier = Modifier,
    control: @Composable () -> Unit = {},
) {
    val label = @Composable {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (description.isNotEmpty()) {
                Text(description, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
    if (stacked) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            label()
            control()
        }
    } else {
        Row(modifier.fillMaxWidth().heightIn(min = 48.dp), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { label() }
            control()
        }
    }
}

@Composable
private fun Toggle(title: String, description: String, pref: Pref<Boolean>) {
    val on by pref.flow.collectAsStateWithLifecycle()
    SettingRow(title, description) { HouseSwitch(on) { pref.value = it } }
}

/** Выбор одного из вариантов сплошной кнопкой с перетекающей подсветкой; под ней — пояснение к выбранному. */
@Composable
private fun Choice(title: String, options: List<Triple<String, String, String>>, pref: Pref<String>) {
    val chosen by pref.flow.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        SettingsChoices(options.map { it.first to it.second }, chosen, { pref.value = it }, columns = if (options.size >= 6) 3 else 2)
        val hint = options.firstOrNull { it.first == chosen }?.third.orEmpty()
        if (hint.isNotEmpty()) {
            AnimatedContent(hint, transitionSpec = { fadeIn(tween(Motion.EffectsDefault)) togetherWith fadeOut(tween(Motion.EffectsFast)) }, label = "hint") {
                Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun SettingsChoices(options: List<Pair<String, String>>, selected: String, onSelect: (String) -> Unit, columns: Int) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val safeColumns = fittingColumns(maxWidth.value, columns, 72f * androidx.compose.ui.platform.LocalDensity.current.fontScale, 6f)
        PillChoices(options, selected, onSelect, columns = safeColumns)
    }
}

@Composable
private fun HouseSwitch(checked: Boolean, change: (Boolean) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Switch(checked = checked, onCheckedChange = change,
        colors = SwitchDefaults.colors(checkedTrackColor = colors.primary, checkedThumbColor = colors.onPrimary))
}

/** Ползунок с шагами. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Steps(value: Float, range: ClosedFloatingPointRange<Float>, steps: Int, enabled: Boolean = true, onChange: (Float) -> Unit) {
    val slider = remember { SliderState(value = value, steps = steps, trackRange = range) }
    slider.value = value
    Slider(state = slider, onValueChange = onChange, enabled = enabled)
}
