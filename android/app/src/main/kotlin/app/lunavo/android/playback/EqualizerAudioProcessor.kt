package app.lunavo.android.playback

import android.content.Context
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.audio.AudioOffloadSupport
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import app.lunavo.android.data.Settings
import java.nio.ByteBuffer
import java.nio.ByteOrder

@OptIn(UnstableApi::class)
internal class EqualizerAudioProcessor(private val config: () -> EqualizerConfig) : AudioProcessor {
    private var pendingFormat = AudioProcessor.AudioFormat.NOT_SET
    private var format = AudioProcessor.AudioFormat.NOT_SET
    private var dsp: EqualizerDsp? = null
    private var ended = false
    private var output = AudioProcessor.EMPTY_BUFFER
    // Alternate owned output buffers. Media3 may send the shared EMPTY_BUFFER, or reuse the
    // previously returned buffer/view as input. Never clear or write into its source.
    private val buffers = arrayOf(AudioProcessor.EMPTY_BUFFER, AudioProcessor.EMPTY_BUFFER)
    private var lastSlot = 1
    private var fragment = ByteBuffer.allocate(0).order(ByteOrder.nativeOrder())

    override fun configure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        pendingFormat = if (inputAudioFormat.encoding == C.ENCODING_PCM_16BIT &&
            inputAudioFormat.sampleRate in 8000..384000 && inputAudioFormat.channelCount in 1..16
        ) inputAudioFormat else AudioProcessor.AudioFormat.NOT_SET
        return pendingFormat
    }

    override fun isActive() = pendingFormat != AudioProcessor.AudioFormat.NOT_SET

    override fun flush(streamMetadata: AudioProcessor.StreamMetadata) {
        format = pendingFormat
        output = AudioProcessor.EMPTY_BUFFER
        ended = false
        fragment = ByteBuffer.allocate(format.bytesPerFrame.coerceAtLeast(0)).order(ByteOrder.nativeOrder())
        dsp = if (format != AudioProcessor.AudioFormat.NOT_SET)
            EqualizerDsp(format.sampleRate, format.channelCount, config()) else null
    }

    @Suppress("DEPRECATION")
    override fun flush() = flush(AudioProcessor.StreamMetadata.DEFAULT)

    override fun reset() {
        pendingFormat = AudioProcessor.AudioFormat.NOT_SET
        flush(AudioProcessor.StreamMetadata.DEFAULT)
        buffers[0] = AudioProcessor.EMPTY_BUFFER
        buffers[1] = AudioProcessor.EMPTY_BUFFER
        lastSlot = 1
    }

    private fun writable(source: ByteBuffer, bytes: Int): ByteBuffer {
        var slot = 1 - lastSlot
        if (buffers[slot] === source) slot = 1 - slot
        if (buffers[slot] === source || buffers[slot].capacity() < bytes)
            buffers[slot] = ByteBuffer.allocateDirect(bytes).order(ByteOrder.nativeOrder())
        lastSlot = slot
        return buffers[slot].apply { clear(); limit(bytes) }
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        // Media3's pump legitimately calls queueInput(EMPTY_BUFFER), including before the first
        // real PCM. BaseAudioProcessor.replaceOutputBuffer(0) used to return that same object.
        if (!inputBuffer.hasRemaining() || ended || output.hasRemaining()) return
        val engine = dsp
        val frameBytes = format.bytesPerFrame
        if (engine == null || frameBytes <= 0) {
            output = writable(inputBuffer, inputBuffer.remaining()).apply { put(inputBuffer); flip() }
            return
        }
        engine.select(config())
        val total = fragment.position() + inputBuffer.remaining()
        val complete = total - total % frameBytes
        if (complete == 0) {
            fragment.put(inputBuffer)
            return
        }
        val destination = writable(inputBuffer, complete)
        if (fragment.position() > 0) {
            while (fragment.hasRemaining()) fragment.put(inputBuffer.get())
            fragment.flip()
            writeFrame(fragment, destination, engine)
            fragment.clear()
        }
        // Only whole interleaved frames reach the EQ. Preserve even an unexpected split frame.
        val end = inputBuffer.limit()
        inputBuffer.limit(inputBuffer.position() + inputBuffer.remaining() / frameBytes * frameBytes)
        try {
            while (inputBuffer.hasRemaining() && !engine.bypass) writeFrame(inputBuffer, destination, engine)
            destination.put(inputBuffer)
        } finally { inputBuffer.limit(end) }
        fragment.put(inputBuffer)
        destination.flip()
        output = destination
    }

    private fun writeFrame(source: ByteBuffer, destination: ByteBuffer, engine: EqualizerDsp) {
        if (engine.bypass) {
            repeat(format.channelCount) { destination.putShort(source.short) }
            return
        }
        repeat(format.channelCount) { channel -> destination.putShort(engine.sample(source.short, channel)) }
        engine.endFrame()
    }

    override fun queueEndOfStream() { ended = true }
    override fun isEnded() = ended && !output.hasRemaining() && fragment.position() == 0

    override fun getOutput(): ByteBuffer {
        if (output.hasRemaining()) return output.also { output = AudioProcessor.EMPTY_BUFFER }
        // A malformed final partial frame must not be interpreted as PCM samples.
        if (ended && fragment.position() > 0) {
            fragment.flip()
            val tail = writable(fragment, fragment.remaining()).apply { put(fragment); flip() }
            fragment.clear()
            return tail
        }
        return AudioProcessor.EMPTY_BUFFER
    }
}

/** One independent filter bank per sink, for both normal and crossfade-tail players. */
@OptIn(UnstableApi::class)
internal open class LunavoAudioRenderers(context: Context, private val settings: Settings) : DefaultRenderersFactory(context) {
    override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioOutputPlaybackParams: Boolean): AudioSink {
        val sink = DefaultAudioSink.Builder(context)
            .setEnableFloatOutput(false) // Media3's float path bypasses all custom audio processors.
            .setEnableAudioOutputPlaybackParameters(enableAudioOutputPlaybackParams)
            .setAudioProcessors(arrayOf(EqualizerAudioProcessor { settings.equalizer.value }))
            .build()
        return object : ForwardingAudioSink(sink) {
            // Music codecs must be decoded to PCM; retain native passthrough for unusual
            // compressed surround formats so enabling EQ never breaks their playback.
            private fun music(format: Format) = format.sampleMimeType in setOf(
                MimeTypes.AUDIO_AAC, MimeTypes.AUDIO_MPEG, MimeTypes.AUDIO_FLAC,
                MimeTypes.AUDIO_OPUS, MimeTypes.AUDIO_VORBIS, MimeTypes.AUDIO_ALAC,
            )
            override fun supportsFormat(format: Format): Boolean =
                !music(format) && super.supportsFormat(format)
            override fun getFormatSupport(format: Format): Int =
                if (music(format)) AudioSink.SINK_FORMAT_UNSUPPORTED else super.getFormatSupport(format)
            override fun getFormatOffloadSupport(format: Format): AudioOffloadSupport =
                AudioOffloadSupport.DEFAULT_UNSUPPORTED
        }
    }
}
