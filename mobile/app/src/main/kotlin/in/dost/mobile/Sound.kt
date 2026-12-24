package `in`.dost.mobile

import android.annotation.SuppressLint
import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.os.Handler
import android.os.Looper
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.LinkedBlockingQueue
import kotlin.math.sqrt

/** The microphone as 16-bit samples at 16 kHz, a tenth of a second at a time. */
class Mic(private val context: Context) {
    /** How loud the user is, 0 to 1. For the face. */
    @Volatile var level = 0f; private set
    private var running: Recording? = null

    private inner class Recording(val record: AudioRecord) : Thread("dost-mic") {
        @Volatile var on = true

        override fun run() {
            // Keeps Dost from hearing its own voice.
            val echo = if (AcousticEchoCanceler.isAvailable()) AcousticEchoCanceler.create(record.audioSessionId)?.apply { enabled = true } else null
            val block = ByteArray(3200)
            try {
                record.startRecording()
                while (on) {
                    val size = record.read(block, 0, block.size)
                    if (size < 0) throw IllegalStateException("read $size")
                    if (size == 0 || !on) continue
                    level = loudness(block, size)
                    Dost.audio(block.copyOf(size))
                }
            } catch (_: IllegalStateException) {
                if (on) fail("Another app uses the microphone.")
            } finally {
                level = 0f
                echo?.release()
                record.release()
            }
        }
    }

    private fun loudness(block: ByteArray, size: Int): Float {
        val samples = ByteBuffer.wrap(block, 0, size).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        var sum = 0.0
        while (samples.hasRemaining()) (samples.get() / 32768.0).let { sum += it * it }
        return (sqrt(sum / (size / 2)) * 8).coerceAtMost(1.0).toFloat()
    }

    private fun fail(why: String) = Handler(Looper.getMainLooper()).post { Dost.micFailed(why) }

    @SuppressLint("MissingPermission") // The line below checks it.
    fun start() {
        if (running != null) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            fail("Dost cannot use the microphone. Allow it in the settings of the phone.")
            return
        }
        val format = AudioFormat.ENCODING_PCM_16BIT
        val size = maxOf(AudioRecord.getMinBufferSize(16000, AudioFormat.CHANNEL_IN_MONO, format), 6400)
        val record = AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, 16000, AudioFormat.CHANNEL_IN_MONO, format, size)
        if (record.state != AudioRecord.STATE_INITIALIZED) {
            record.release()
            fail("The microphone did not start.")
            return
        }
        running = Recording(record).also { it.start() }
    }

    fun stop() {
        running?.on = false
        running = null
    }
}

/** Plays the voice block by block, and can stop at once. Its methods work from every thread. */
class Speaker {
    private class Block(val id: Int, val frame: ByteArray)

    private val blocks = LinkedBlockingQueue<Block>()
    private val lock = Any()
    private var track: AudioTrack? = null
    private var newest = 0
    private var stopped = 0

    init {
        Thread({ while (true) write(blocks.take()) }, "dost-speaker").apply { isDaemon = true }.start()
    }

    /** `frame` is one byte, the number of the sentence, and 16-bit samples at 24 kHz. */
    fun play(frame: ByteArray) {
        val id = ByteBuffer.wrap(frame, 1, 4).order(ByteOrder.LITTLE_ENDIAN).int
        synchronized(lock) {
            if (id <= stopped) return // A late block of a sentence that was stopped.
            newest = maxOf(newest, id)
        }
        blocks.put(Block(id, frame))
    }

    fun stop() {
        synchronized(lock) {
            stopped = newest
            blocks.clear()
            track?.apply { pause(); flush() }
        }
    }

    private fun write(block: Block) {
        var at = 5
        while (at < block.frame.size) {
            val track = synchronized(lock) {
                if (block.id <= stopped) return
                (track ?: make().also { track = it }).apply { if (playState != AudioTrack.PLAYSTATE_PLAYING) play() }
            }
            // Small parts, so a stop never waits long.
            val size = minOf(2400, block.frame.size - at)
            val written = track.write(block.frame, at, size)
            if (written < 0) {
                synchronized(lock) { track.release(); this.track = null } // For example, the headphones are gone.
                return
            }
            at += size
        }
    }

    private fun make(): AudioTrack {
        val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(24000).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build()
        val use = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        val size = maxOf(AudioTrack.getMinBufferSize(24000, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT), 9600)
        return AudioTrack.Builder().setAudioFormat(format).setAudioAttributes(use).setBufferSizeInBytes(size).setTransferMode(AudioTrack.MODE_STREAM).build()
    }
}
