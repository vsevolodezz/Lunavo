package app.lunavo.android.playback

import android.content.SharedPreferences
import app.lunavo.android.data.readEqualizerPreference
import java.lang.reflect.Proxy
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.AudioProcessingPipeline
import androidx.media3.common.audio.BaseAudioProcessor
import com.google.common.collect.ImmutableList
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.*
import org.junit.Assert.*
import org.junit.Test

class EqualizerTest {
    private val rate = 48000
    private fun config(vararg changes: Pair<Int, Int>) = EqualizerConfig(true, EqualizerConfig.flat.toMutableList().apply {
        changes.forEach { (i, db) -> this[i] = db }
    }.toList())

    private fun amplitude(eq: EqualizerConfig, hz: Double): Double {
        val processor = EqualizerDsp(rate, 1, eq)
        var energy = 0.0
        repeat(rate) { frame ->
            val x = (16000 * sin(2 * PI * hz * frame / rate)).toInt().toShort()
            val y = processor.sample(x, 0).toDouble()
            processor.endFrame()
            if (frame >= rate / 2) energy += y * y
        }
        return sqrt(energy / (rate / 2))
    }

    @Test fun persistedChoicesClampingAndPresets() {
        assertEquals(EqualizerConfig.DEFAULT, EqualizerConfig.decode(""))
        assertEquals(EqualizerConfig.DEFAULT, EqualizerConfig.decode("1:bad"))
        assertEquals(EqualizerConfig.DEFAULT, EqualizerConfig.decode("0:0,1"))
        for ((_, bands) in EqualizerConfig.presets) {
            val chosen = EqualizerConfig(true, bands)
            assertEquals(chosen, EqualizerConfig.decode(chosen.encode()))
            assertEquals(chosen.copy(enabled = false), EqualizerConfig.decode(chosen.copy(enabled = false).encode()))
        }
        assertEquals(listOf(12, -12) + List(8) { 0 },
            EqualizerConfig.decode("1:99,-99,0,0,0,0,0,0,0,0").bands)
        assertEquals(12, EqualizerConfig.DEFAULT.withBand(5, 80).bands[5])
    }

    @Test fun offAndZeroBitExactAndFrequencyResponseNotFake() {
        for (c in listOf(EqualizerConfig.DEFAULT, EqualizerConfig(false, EqualizerConfig.presets.getValue("Бас")),
            EqualizerConfig(true, EqualizerConfig.flat))) {
            val dsp = EqualizerDsp(rate, 2, c)
            assertTrue(dsp.bypass)
            for (x in Short.MIN_VALUE.toInt()..Short.MAX_VALUE.toInt() step 123) assertEquals(x.toShort(), dsp.sample(x.toShort(), 1))
        }
        val cut = config(5 to -9)
        assertTrue(amplitude(cut, 1000.0) / amplitude(EqualizerConfig.DEFAULT, 1000.0) in .33.. .38)
        assertTrue(amplitude(cut, 63.0) / amplitude(EqualizerConfig.DEFAULT, 63.0) > .98)
        val boost = config(5 to 9)
        assertTrue(amplitude(boost, 1000.0) / amplitude(boost, 63.0) > 2.5)
    }

    @Test fun noStereoBleedAndUnsupportedHighBandsAreSkipped() {
        val dsp = EqualizerDsp(rate, 2, config(5 to 12))
        repeat(rate / 4) { i ->
            dsp.sample(if (i == 0) 30000 else 0, 0)
            assertEquals(0.toShort(), dsp.sample(0, 1))
            dsp.endFrame()
        }
        assertTrue(EqualizerDsp(22050, 1, config(9 to 12)).bypass)
    }

    @Test fun rapidChangesSmoothAndEventuallyRestoreExactOff() {
        val dsp = EqualizerDsp(rate, 1, EqualizerConfig.DEFAULT)
        dsp.select(config(3 to 12, 4 to 12, 5 to 12))
        assertFalse(dsp.bypass)
        val first = dsp.sample(16000, 0).toInt()
        assertTrue(abs(first - 16000) < 200)
        dsp.endFrame()
        dsp.select(EqualizerConfig.DEFAULT) // ignored until present blend has finished
        repeat(rate / 50) { dsp.sample(16000, 0); dsp.endFrame() }
        dsp.select(EqualizerConfig.DEFAULT)
        repeat(rate / 50) { dsp.sample(16000, 0); dsp.endFrame() }
        assertTrue(dsp.bypass)
        assertEquals(Short.MAX_VALUE, dsp.sample(Short.MAX_VALUE, 0))
    }

    @Test fun headroomAndFinitePcmUnderWorstCaseBoost() {
        val boosted = EqualizerConfig(true, List(10) { 12 })
        val dsp = EqualizerDsp(rate, 2, boosted)
        var nearRail = 0
        repeat(rate) { i ->
            val pcm = (32760 * sin(2 * PI * 1000 * i / rate)).toInt().toShort()
            val a = dsp.sample(pcm, 0).toInt()
            val b = dsp.sample(pcm, 1).toInt()
            assertEquals(a, b)
            if (abs(a) > 32760) nearRail++
            dsp.endFrame()
        }
        assertTrue("headroom prevents repeated rail clipping", nearRail < rate / 100)
    }

    @Test fun processorKeepsFrameCountBypassesAndResetsBetweenFormats() {
        var config = EqualizerConfig.DEFAULT
        val p = EqualizerAudioProcessor { config }
        val stereo = AudioProcessor.AudioFormat(rate, 2, C.ENCODING_PCM_16BIT)
        assertEquals(stereo, p.configure(stereo))
        p.flush(AudioProcessor.StreamMetadata.DEFAULT)
        fun input() = ByteBuffer.allocateDirect(4096).order(ByteOrder.nativeOrder()).apply {
            repeat(2048) { putShort((it * 31).toShort()) }; flip()
        }
        val input = input()
        val expected = input.duplicate()
        p.queueInput(input)
        val untouched = p.getOutput()
        assertEquals(expected, untouched)
        assertEquals(0, input.remaining())
        config = config(5 to 9)
        p.queueInput(input())
        assertEquals(4096, p.getOutput().remaining())
        p.configure(AudioProcessor.AudioFormat(22050, 1, C.ENCODING_PCM_16BIT))
        config = EqualizerConfig.DEFAULT
        p.flush(AudioProcessor.StreamMetadata.DEFAULT)
        p.queueInput(input())
        assertEquals(input(), p.getOutput())
        p.queueEndOfStream()
        assertTrue(p.isEnded())
        p.reset()
        assertEquals(AudioProcessor.AudioFormat.NOT_SET, p.configure(AudioProcessor.AudioFormat(rate, 2, C.ENCODING_PCM_FLOAT)))
    }

    private fun direct(bytes: ByteArray) = ByteBuffer.allocateDirect(bytes.size).order(ByteOrder.nativeOrder()).apply {
        put(bytes); flip()
    }

    private fun bytes(buffer: ByteBuffer) = ByteArray(buffer.remaining()).also { buffer.get(it) }
    private fun fixture(count: Int) = ByteArray(count) { (it * 31 + 17).toByte() }
    private val format = AudioProcessor.AudioFormat(rate, 2, C.ENCODING_PCM_16BIT)

    @Test fun oldBaseProcessorReproducesExactEmptyBufferCrashAndNewPipelinePumpsNormally() {
        val legacy = object : BaseAudioProcessor() {
            override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat) = inputAudioFormat
            override fun queueInput(inputBuffer: ByteBuffer) {
                replaceOutputBuffer(inputBuffer.remaining()).put(inputBuffer).flip()
            }
        }
        val old = AudioProcessingPipeline(ImmutableList.of<AudioProcessor>(legacy))
        old.configure(format); old.flush(AudioProcessor.StreamMetadata.DEFAULT)
        val exception = assertThrows(IllegalArgumentException::class.java) { old.output }
        assertTrue(exception.message.orEmpty().contains("source buffer is this buffer", ignoreCase = true))
        for (setting in listOf(EqualizerConfig.DEFAULT, config(5 to 9))) {
            val main = EqualizerAudioProcessor { setting }
            val tail = EqualizerAudioProcessor { setting }
            val pipelines = listOf(main, tail).map { processor ->
                AudioProcessingPipeline(ImmutableList.of<AudioProcessor>(processor)).apply {
                    configure(format); flush(AudioProcessor.StreamMetadata.DEFAULT)
                    assertFalse(output.hasRemaining())
                }
            }
            repeat(8) {
                val input = fixture(4096)
                val out = pipelines.map { pipe ->
                    pipe.queueInput(direct(input))
                    bytes(pipe.output).also { data ->
                        assertEquals(input.size, data.size)
                        assertFalse(pipe.output.hasRemaining())
                    }
                }
                assertArrayEquals(out[0], out[1]) // main/tail independent, same state and input
                if (!setting.enabled) assertArrayEquals(input, out[0])
            }
            for (pipe in pipelines) {
                pipe.queueEndOfStream()
                assertFalse(pipe.output.hasRemaining())
                assertTrue(pipe.isEnded)
                pipe.reset()
            }
        }
    }

    @Test fun previousOutputAndItsSliceCanBeRequeuedWithoutClearingInputOrOverlapping() {
        for (setting in listOf(EqualizerConfig.DEFAULT, config(5 to 9))) {
            val p = EqualizerAudioProcessor { setting }
            val ref = EqualizerAudioProcessor { setting }
            for (processor in listOf(p, ref)) {
                processor.configure(format); processor.flush(AudioProcessor.StreamMetadata.DEFAULT)
            }
            var input = direct(fixture(1024))
            repeat(10) { n ->
                val expectedInput = bytes(input.duplicate())
                val end = input.limit()
                p.queueInput(input)
                ref.queueInput(direct(expectedInput))
                val out = p.getOutput()
                assertNotSame(input, out)
                assertEquals(end, input.position())
                assertEquals(end, input.limit())
                assertArrayEquals(bytes(ref.getOutput()), bytes(out.duplicate()))
                // Alternate exact identity, duplicate and position-offset views of last output.
                input = when (n % 3) {
                    0 -> out
                    1 -> out.duplicate().order(ByteOrder.nativeOrder())
                    else -> out.apply { position(4) }.slice().order(ByteOrder.nativeOrder())
                }
            }
            p.queueInput(AudioProcessor.EMPTY_BUFFER)
            assertFalse(p.getOutput().hasRemaining())
        }
    }

    @Test fun fragmentedFramesAtAnyBoundaryMatchWholeFramesAndFlushDiscardsOldCarry() {
        for (setting in listOf(EqualizerConfig.DEFAULT, config(4 to -6, 5 to 6))) {
            fun processor() = EqualizerAudioProcessor { setting }.apply {
                configure(format); flush(AudioProcessor.StreamMetadata.DEFAULT)
            }
            val raw = fixture(4099) // trailing incomplete stereo frame, copied verbatim at EOS
            val whole = processor()
            whole.queueInput(direct(raw))
            val expected = bytes(whole.getOutput()).toMutableList()
            whole.queueEndOfStream()
            expected += bytes(whole.getOutput()).toList()
            assertTrue(whole.isEnded())
            val split = processor()
            val actual = mutableListOf<Byte>()
            var position = 0
            val chunks = listOf(1, 2, 5, 33, 127, 6, 11)
            var index = 0
            while (position < raw.size) {
                val next = minOf(raw.size, position + chunks[index++ % chunks.size])
                val piece = direct(raw.copyOfRange(position, next))
                split.queueInput(piece)
                assertFalse(piece.hasRemaining())
                actual += bytes(split.getOutput()).toList()
                split.queueInput(AudioProcessor.EMPTY_BUFFER)
                position = next
            }
            split.queueEndOfStream()
            actual += bytes(split.getOutput()).toList()
            assertTrue(split.isEnded())
            assertEquals(expected, actual)
            if (!setting.enabled) assertArrayEquals(raw, actual.toByteArray())

            val mono = AudioProcessor.AudioFormat(22050, 1, C.ENCODING_PCM_16BIT)
            split.flush(AudioProcessor.StreamMetadata.DEFAULT)
            split.queueInput(direct(byteArrayOf(123)))
            assertFalse(split.getOutput().hasRemaining())
            split.configure(mono); split.flush(AudioProcessor.StreamMetadata.DEFAULT)
            val fresh = processor().apply { configure(mono); flush(AudioProcessor.StreamMetadata.DEFAULT) }
            val newInput = fixture(320)
            split.queueInput(direct(newInput)); fresh.queueInput(direct(newInput))
            assertArrayEquals(bytes(fresh.getOutput()), bytes(split.getOutput()))
        }
    }

    @Test fun balancedBassKeepsPunchAndVocalsInsteadOfExcessSubAndLowMidBoost() {
        val old = EqualizerConfig(true, listOf(6, 5, 4, 2, 0, -1, 0, 0, 1, 1))
        val balanced = EqualizerConfig(true, EqualizerConfig.presets.getValue("Бас"))
        assertEquals(listOf(2, 4, 3, 0, -1, 0, 0, 0, 0, 0), balanced.bands)
        val frequencies = EqualizerConfig.frequencies
        val before = frequencies.map { amplitude(old, it.toDouble()) }
        val after = frequencies.map { amplitude(balanced, it.toDouble()) }
        val neutral = amplitude(EqualizerConfig.DEFAULT, 1000.0)
        fun db(a: Double, b: Double) = 20 * log10(a / b)
        // 63 Hz remains prominent, sub-bass sits below it, and headroom no longer
        // unnecessarily attenuates the midrange. Do not boost the treble.
        assertTrue(after[1] > after[0] * 1.15)
        assertTrue(after[1] > after[5] * 1.5)
        assertTrue(after[1] / after[5] < before[1] / before[5] * .8)
        assertTrue(after[3] / after[5] < before[3] / before[5] * .8)
        assertTrue(after[5] > before[5] * 1.25)
        assertTrue(abs(db(after[8], after[5])) < 1)
        println("Actual 48kHz DSP old dB: ${before.map { "%.2f".format(java.util.Locale.US, db(it, neutral)) }}")
        println("Actual 48kHz DSP new dB: ${after.map { "%.2f".format(java.util.Locale.US, db(it, neutral)) }}")

        fun peakOfFullScaleTones(eq: EqualizerConfig): Int {
            var peak = 0
            for (frequency in frequencies) {
                val engine = EqualizerDsp(rate, 1, eq)
                repeat(rate / 3) { frame ->
                    val pcm = (32760 * sin(2 * PI * frequency * frame / rate)).toInt().toShort()
                    peak = maxOf(peak, abs(engine.sample(pcm, 0).toInt()))
                    engine.endFrame()
                }
            }
            return peak
        }
        val oldPeak = peakOfFullScaleTones(old)
        val newPeak = peakOfFullScaleTones(balanced)
        assertTrue(oldPeak < 32767)
        assertTrue(newPeak in 1..32766)
        println("Full-scale synthetic tone sweep peak (PCM16): old=$oldPeak new=$newPeak, rail=32767")
    }

    @Test fun legacyBassPreferenceMigratesExactlyOnceAndRetainsEnabledAndCustomGains() {
        val oldBass = EqualizerConfig(true, listOf(6, 5, 4, 2, 0, -1, 0, 0, 1, 1))
        val balanced = oldBass.copy(bands = EqualizerConfig.presets.getValue("Бас"))
        val custom = oldBass.withBand(0, 5)
        val cases = listOf(
            null to EqualizerConfig.DEFAULT,
            oldBass to balanced,
            oldBass.copy(enabled = false) to balanced.copy(enabled = false),
            custom to custom,
            EqualizerConfig(true, EqualizerConfig.presets.getValue("Вокал")) to EqualizerConfig(true, EqualizerConfig.presets.getValue("Вокал")),
        )
        for ((saved, expected) in cases) {
            val values = mutableMapOf<String, String>()
            saved?.let { values["equalizer.v1"] = it.encode() }
            var writes = 0
            val editor = Proxy.newProxyInstance(SharedPreferences.Editor::class.java.classLoader,
                arrayOf(SharedPreferences.Editor::class.java)) { proxy, method, args ->
                when (method.name) {
                    "putString" -> { values[args[0] as String] = args[1] as String; proxy }
                    "apply" -> { writes++; null }
                    else -> error("Unexpected preference write")
                }
            } as SharedPreferences.Editor
            val prefs = Proxy.newProxyInstance(SharedPreferences::class.java.classLoader,
                arrayOf(SharedPreferences::class.java)) { _, method, args ->
                when (method.name) {
                    "getString" -> values[args[0] as String] ?: args[1]
                    "edit" -> editor
                    else -> error("Unexpected preference read")
                }
            } as SharedPreferences
            assertEquals(expected, readEqualizerPreference(prefs, "equalizer.v2"))
            assertEquals(saved?.encode(), values["equalizer.v1"])
            assertEquals(if (saved == null) 0 else 1, writes)
            assertEquals(expected, readEqualizerPreference(prefs, "equalizer.v2"))
            assertEquals(if (saved == null) 0 else 1, writes)
            // A user can deliberately recreate the old curve after migration.
            values["equalizer.v2"] = oldBass.encode()
            assertEquals(oldBass, readEqualizerPreference(prefs, "equalizer.v2"))
        }
    }

    @Test fun sliderDraftCommitsOnlyFinalValueAndNeverOverwritesNewPreset() {
        val installed = EqualizerConfig(true, EqualizerConfig.presets.getValue("Бас"))
        var pref = installed
        var writes = 0
        // Preview a long continuous gesture. Nothing changes in the real DSP configuration yet.
        var draft = EqualizerBandDraft(pref, 1, pref.bands[1].toFloat())
        repeat(121) { frame ->
            draft = EqualizerBandDraft(pref, 1, -6f + frame * .1f)
            assertEquals(installed, pref)
        }
        draft.commit(pref)?.let { pref = it; writes++ }
        assertEquals(1, writes)
        assertEquals(6, pref.bands[1])
        assertEquals(installed.bands[0], pref.bands[0])
        assertNull(draft.commit(pref)) // same gesture cannot apply twice

        val other = EqualizerConfig(true, EqualizerConfig.presets.getValue("Вокал"))
        val started = EqualizerBandDraft(pref, 1, 7f)
        // Continued pointer movement keeps the gesture's original base even after a preset switch.
        assertNull(started.copy(gain = 8f).commit(other))
        assertNull(EqualizerBandDraft(pref, 1, Float.NaN).commit(pref))
        assertNull(EqualizerBandDraft(pref, -1, 6f).commit(pref))
        val disabled = pref.copy(enabled = false)
        assertNull(EqualizerBandDraft(disabled, 1, 10f).commit(disabled))

        val reset = EqualizerBandDraft(pref, 1, 0f).commit(pref)!!
        assertEquals(0, reset.bands[1])
        assertEquals(pref.bands.filterIndexed { i, _ -> i != 1 }, reset.bands.filterIndexed { i, _ -> i != 1 })
        assertNull(EqualizerBandDraft(reset, 1, 0f).commit(reset))
    }
}
