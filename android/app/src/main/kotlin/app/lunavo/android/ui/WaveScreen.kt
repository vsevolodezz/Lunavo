package app.lunavo.android.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.WaveGroup
import app.lunavo.android.data.Wave
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** iOS-style central hero and four fixed satellites. Filters expand below the decoration rather
 * than competing with the play button; all existing server-provided choices remain available. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WaveScreen(wave: Wave, player: PlayerConnection, playerState: PlayerState, contentPadding: PaddingValues, onRooms: () -> Unit) {
    val groups by wave.groups.collectAsStateWithLifecycle()
    val selection by wave.selection.collectAsStateWithLifecycle()
    val loading by wave.loading.collectAsStateWithLifecycle()
    val error by wave.error.collectAsStateWithLifecycle()
    val colors = MaterialTheme.colorScheme
    // A private room is not the personal wave; its controls must not alter room playback.
    val active = playerState.wave && !playerState.privateWave
    val playing = active && playerState.playing
    var expanded by rememberSaveable { mutableStateOf("") }
    val group = groups.firstOrNull { it.key == expanded }
    BackHandler(enabled = group != null) { expanded = "" }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(contentPadding)
        .padding(horizontal = 18.dp, vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            val l = waveLayout(maxWidth.value, LocalDensity.current.fontScale)
            val hero: @Composable (Dp) -> Unit = { size ->
                Box(Modifier.size(size), contentAlignment = Alignment.Center) {
                    MorphShape(Shapes.SoftSquare, colors.secondaryContainer, Modifier.fillMaxSize())
                    RoundPlayButton(playing, { if (active) player.togglePlay() else wave.start() },
                        size = (size * .57f).coerceAtLeast(48.dp), enabled = !loading || active)
                    if (loading || (active && playerState.buffering)) {
                        LoadingIndicator(Modifier.size((size * .64f).coerceAtLeast(54.dp)).alpha(.5f), color = colors.primary)
                    }
                }
            }
            if (l.orbit && groups.size <= 4) {
                Box(Modifier.size(l.width.dp, l.height.dp), contentAlignment = Alignment.Center) {
                    WaveHalo(playing, Modifier.fillMaxSize())
                    hero(l.core.dp)
                    groups.forEachIndexed { index, item ->
                        val dx = if (index == 0 || index == 3) l.offset else -l.offset
                        val dy = if (index < 2) l.offset else -l.offset
                        WaveSatellite(item, selection[item.key], expanded == item.key,
                            { expanded = if (expanded == item.key) "" else item.key },
                            Modifier.offset(dx.dp, dy.dp).size(l.satelliteW.dp, l.satelliteH.dp))
                    }
                }
            } else {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    hero(132.dp.coerceAtMost(l.width.dp))
                    groups.chunked(2).forEach { pair ->
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            pair.forEach { item ->
                                WaveSatellite(item, selection[item.key], expanded == item.key,
                                    { expanded = if (expanded == item.key) "" else item.key }, Modifier.weight(1f).heightIn(min = 70.dp))
                            }
                            if (pair.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
        Text(when {
            error.isNotEmpty() -> error
            active && playerState.track != null -> "${playerState.track.title} — ${playerState.track.artists}"
            else -> "Бесконечный поток под ваш вкус"
        }, color = if (error.isEmpty()) colors.onSurfaceVariant else colors.error, textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        FilledTonalButton(onClick = onRooms) { Text("Совместная волна") }
        if (group != null) {
            Text(group.title, Modifier.fillMaxWidth(), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
            PillChoices(group.items.map { it.seed to it.label }, selection[group.key].orEmpty(),
                { seed -> wave.select(group.key, seed, active) }, columns = 2)
            if (selection.isNotEmpty()) FilledTonalButton(onClick = { wave.reset(active) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("Сбросить настройки волны")
            }
        }
    }
}

@Composable
private fun WaveHalo(playing: Boolean, modifier: Modifier) {
    val color = MaterialTheme.colorScheme.primary
    val time = rememberTime(playing)
    val path = androidx.compose.runtime.remember { Path() }
    Canvas(modifier) {
        for (ring in 0..2) {
            val radius = size.minDimension * (.26f + ring * .072f)
            path.rewind()
            for (step in 0..120) {
                val angle = step * (2f * PI.toFloat() / 120f)
                val r = radius + 3.dp.toPx() * sin(angle * (7 + ring) - time() * .65f + ring * 1.7f)
                val p = Offset(center.x + r * cos(angle), center.y + r * sin(angle))
                if (step == 0) path.moveTo(p.x,p.y) else path.lineTo(p.x,p.y)
            }
            path.close()
            drawPath(path, color.copy(alpha = .17f - ring * .035f), style = Stroke(1.3.dp.toPx()))
        }
    }
}

@Composable
private fun WaveSatellite(group: WaveGroup, selected: String?, expanded: Boolean, onClick: () -> Unit, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    val accent = expanded || selected != null
    val (container, foreground, icon) = when (group.key) {
        "context" -> Triple(colors.tertiaryContainer, colors.onTertiaryContainer, "directions_walk")
        "diversity" -> Triple(colors.primaryContainer, colors.onPrimaryContainer, "auto_awesome")
        "moodEnergy" -> Triple(colors.secondaryContainer, colors.onSecondaryContainer, "mood")
        else -> Triple(colors.secondaryContainer, colors.onSecondaryContainer, "language")
    }
    val fill by animateColorAsState(if (accent) colors.primary else container, tween(Motion.EffectsDefault), label = "wave")
    val tint = if (accent) colors.onPrimary else foreground
    Column(modifier.clip(RoundedCornerShape(26.dp)).background(fill)
        .selectable(accent, role = Role.Button, onClick = onClick).semantics {
            stateDescription = group.items.firstOrNull { it.seed == selected }?.label ?: "Любое"
        }.padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Symbol(icon, size = 22.dp, filled = accent, tint = tint)
        val choice = group.items.firstOrNull { it.seed == selected }?.label
        Text(group.title, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Medium, color = tint,
            maxLines = if (choice == null) 2 else 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
        if (choice != null) Text(choice, style = MaterialTheme.typography.labelSmall, color = tint, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
