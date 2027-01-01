package app.lunavo.android.data

import kotlin.math.floor

/** A reporting cadence, not a claim about a server-side acceptance threshold. */
internal class ListenCadence(private val duration: Double) {
    private var last = 0.0
    fun checkpoint(heard: Double, final: Boolean, pause: Boolean = false): Double? {
        if (!duration.isFinite() || duration <= 0 || !heard.isFinite() || heard <= 0 || heard >= 86400) return null
        val now = floor(heard * 10) / 10
        if (now <= 0 || now < last) return null
        val crossedHalf = last < duration / 2 && now >= duration / 2
        if (!final && (now == last || (!pause && !crossedHalf && now - last < 30))) return null
        last = now
        return now
    }
}
