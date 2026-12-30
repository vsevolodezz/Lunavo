package app.lunavo.android.playback

import kotlin.math.roundToInt

internal data class EqualizerConfig(val enabled: Boolean, val bands: List<Int>) {
    fun withBand(index: Int, gain: Int) = copy(
        enabled = true, bands = bands.mapIndexed { i, old -> if (i == index) gain.coerceIn(-12, 12) else old },
    )
    fun encode(): String = "${if (enabled) 1 else 0}:${bands.joinToString(",")}"
    /** Apply only when reading a setting written before the balanced bass preset. */
    fun migrateLegacyBass(): EqualizerConfig =
        if (bands == LEGACY_BASS) copy(bands = presets.getValue("Бас")) else this


    companion object {
        val frequencies = listOf(31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000)
        val flat = List(frequencies.size) { 0 }
        val DEFAULT = EqualizerConfig(false, flat)
        private val LEGACY_BASS = listOf(6, 5, 4, 2, 0, -1, 0, 0, 1, 1)
        val presets = linkedMapOf(
            "Ровно" to flat,
            "Бас" to listOf(2, 4, 3, 0, -1, 0, 0, 0, 0, 0),
            "Вокал" to listOf(-4, -3, -2, 0, 2, 4, 4, 2, 0, -1),
            "Рок" to listOf(4, 3, 1, -1, -2, 0, 2, 3, 4, 3),
            "Электроника" to listOf(5, 4, 2, 0, -2, -1, 1, 2, 4, 5),
        )
        fun decode(raw: String): EqualizerConfig {
            val parts = raw.split(':', limit = 2)
            if (parts.size != 2 || parts[0] !in listOf("0", "1")) return DEFAULT
            val bands = parts[1].split(',').map { it.toIntOrNull()?.coerceIn(-12, 12) }
            if (bands.size != frequencies.size || bands.any { it == null }) return DEFAULT
            return EqualizerConfig(parts[0] == "1", bands.map { it!! })
        }
    }
}

/** A slider gesture previews continuously but applies at most one coherent DSP update on release. */
internal data class EqualizerBandDraft(val base: EqualizerConfig, val index: Int, val gain: Float) {
    fun commit(current: EqualizerConfig): EqualizerConfig? {
        if (current != base || !current.enabled || index !in current.bands.indices || !gain.isFinite()) return null
        val chosen = gain.roundToInt().coerceIn(-12, 12)
        return if (chosen == current.bands[index]) null else current.withBand(index, chosen)
    }
}

/** Real per-channel peaking EQ, same centers and Q≈1.4 as the iOS implementation. */
internal class EqualizerDsp(private val sampleRate: Int, private val channels: Int, initial: EqualizerConfig) {
    private val transitionFrames = (sampleRate / 50).coerceAtLeast(1) // 20 ms, linear blend without click
    private var selected = initial
    private var current = bank(initial)
    private var target: Bank? = null
    private var frames = 0

    val bypass: Boolean get() = target == null && current.filters.isEmpty()

    /** Called at buffer boundaries. Finish a short blend before adopting a newer slider value. */
    fun select(config: EqualizerConfig) {
        if (target != null || config == selected) return
        selected = config
        val next = bank(config)
        if (current.filters.isEmpty() && next.filters.isEmpty()) return
        target = next
        frames = 0
    }

    fun sample(pcm: Short, channel: Int): Short {
        val next = target
        if (next == null && current.filters.isEmpty()) return pcm
        val x = pcm.toDouble() / 32768
        val y = current.sample(x, channel)
        val value = if (next == null) y else {
            val t = (frames + 1).toDouble() / transitionFrames
            y * (1 - t) + next.sample(x, channel) * t
        }
        // Soften the rare transient that exceeds estimated steady-state headroom, never wrap PCM.
        val magnitude = kotlin.math.abs(value)
        val limited = if (magnitude <= .98) value
            else kotlin.math.sign(value) * (.98 + .02 * kotlin.math.tanh((magnitude - .98) / .02))
        return if (!limited.isFinite()) pcm else (limited * 32768).toInt().coerceIn(-32768, 32767).toShort()
    }

    fun endFrame() {
        val next = target ?: return
        if (++frames >= transitionFrames) {
            current = next
            target = null
        }
    }

    private fun bank(config: EqualizerConfig): Bank {
        if (!config.enabled) return Bank(emptyList(), 1.0)
        val filters = EqualizerConfig.frequencies.mapIndexedNotNull { i, hz ->
            val db = config.bands.getOrElse(i) { 0 }.coerceIn(-12, 12)
            if (db == 0 || hz >= sampleRate * .49) null
            else PeakingFilter(hz, db, sampleRate, channels)
        }
        if (filters.isEmpty()) return Bank(filters, 1.0)
        // Estimate the actual peak of the combined cascade (adjacent boosts add).
        // A 0.3 dB safety margin plus the final soft limiting handles transients.
        var peak = 1.0
        for (i in 0..192) {
            val hz = 10.0 * kotlin.math.exp(kotlin.math.ln((sampleRate * .49) / 10.0) * i / 192)
            val omega = 2 * kotlin.math.PI * hz / sampleRate
            // The same frequency is evaluated for all bands. Compute its trig terms once.
            val c1 = kotlin.math.cos(omega); val s1 = kotlin.math.sin(omega)
            val c2 = kotlin.math.cos(2 * omega); val s2 = kotlin.math.sin(2 * omega)
            var power = 1.0
            filters.forEach { power *= it.powerAt(c1, s1, c2, s2) }
            peak = maxOf(peak, kotlin.math.sqrt(power))
        }
        return Bank(filters, if (peak > 1.0001) .966 / peak else 1.0)
    }

    private class Bank(val filters: List<PeakingFilter>, private val gain: Double) {
        fun sample(x: Double, channel: Int): Double {
            var y = x * gain
            var i = 0
            while (i < filters.size) y = filters[i++].sample(y, channel)
            return y
        }
    }

    private class PeakingFilter(hz: Int, db: Int, rate: Int, channels: Int) {
        private val a: Double
        private val b0: Double
        private val b1: Double
        private val b2: Double
        private val a1: Double
        private val a2: Double
        private val z1 = DoubleArray(channels)
        private val z2 = DoubleArray(channels)

        init {
            val w = 2 * kotlin.math.PI * hz / rate
            val alpha = kotlin.math.sin(w) / 2.8
            a = kotlin.math.exp(kotlin.math.ln(10.0) * db / 40.0)
            val invA0 = 1 / (1 + alpha / a)
            b0 = (1 + alpha * a) * invA0
            b1 = -2 * kotlin.math.cos(w) * invA0
            b2 = (1 - alpha * a) * invA0
            a1 = b1
            a2 = (1 - alpha / a) * invA0
        }

        fun sample(x: Double, channel: Int): Double {
            val y = b0 * x + z1[channel]
            z1[channel] = b1 * x - a1 * y + z2[channel]
            z2[channel] = b2 * x - a2 * y
            return y
        }

        fun powerAt(c1: Double, s1: Double, c2: Double, s2: Double): Double {
            val br = b0 + b1 * c1 + b2 * c2; val bi = b1 * s1 + b2 * s2
            val ar = 1 + a1 * c1 + a2 * c2; val ai = a1 * s1 + a2 * s2
            return (br * br + bi * bi) / (ar * ar + ai * ai)
        }
    }
}
