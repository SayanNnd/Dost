package `in`.dost.mobile

import android.annotation.SuppressLint
import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioRecordingConfiguration
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.LinkedBlockingDeque
import java.util.concurrent.LinkedBlockingQueue
import kotlin.math.sqrt

/** The microphone as 16-bit samples at 16 kHz, a tenth of a second at a time. */
class Mic(private val context: Context) {
    /** How loud the user is: 0 is silence, and speech is about 0.1. For the waves. */
    @Volatile var loud = 0f; private set
    /** The same for the face, 0 to 1. */
    val level get() = (loud * 8).coerceAtMost(1f)
    private var running: Recording? = null

    private inner class Recording(val record: AudioRecord) : Thread("dost-mic") {
        @Volatile var on = true

        override fun run() {
            // Keeps Dost from hearing its own voice, and in a call on the loudspeaker most of the other person.
            // A check for fraud needs the other person too.
            val echo = if (Dost.guard != Dost.Guard.ON && AcousticEchoCanceler.isAvailable()) AcousticEchoCanceler.create(record.audioSessionId)?.apply { enabled = true } else null
            val block = ByteArray(3200)
            var (blocks, quiet) = 0 to 0
            var calm = 0
            try {
                record.startRecording()
                while (on) {
                    val size = record.read(block, 0, block.size)
                    if (size < 0) throw IllegalStateException("read $size")
                    if (size == 0 || !on) continue
                    // Android gives silence, and no error, while another app has the microphone.
                    if (++blocks % 5 == 0) quiet = if (record.activeRecordingConfiguration?.isClientSilenced == true) quiet + 1 else 0
                    if (quiet >= 2) throw IllegalStateException("silenced")
                    // Some phones cannot take the voice of Dost out of the sound. There the user interrupts with a tap, or wears headphones.
                    if (echo == null && Dost.guard != Dost.Guard.ON && Dost.speaker.sounds && !headphones()) {
                        loud = 0f
                        continue
                    }
                    loud = loudness(block, 0, size)
                    // The waves stand still in a quiet room, and this wakes them.
                    if (loud < QUIET) calm++ else {
                        if (calm > 20) Dost.heardSound()
                        calm = 0
                    }
                    Dost.audio(block.copyOf(size))
                }
            } catch (_: IllegalStateException) {
                if (on) Handler(Looper.getMainLooper()).post { Dost.silenced() }
            } finally {
                loud = 0f
                echo?.release()
                record.release()
            }
        }
    }

    private val audio = context.getSystemService(AudioManager::class.java)
    private val own = mutableSetOf<Int>()

    private fun headphones() = audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any { it.type in HEADPHONES }

    /** Another app records now, for example a voice message. `changed` runs on the main thread. */
    var others = false; private set

    fun follow(changed: () -> Unit) {
        audio.registerAudioRecordingCallback(object : AudioManager.AudioRecordingCallback() {
            override fun onRecordingConfigChanged(all: List<AudioRecordingConfiguration>) {
                val now = all.any { it.clientAudioSessionId !in own && it.clientAudioSource in RECORDS }
                if (now == others) return
                others = now
                changed()
            }
        }, Handler(Looper.getMainLooper()))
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
        // In a call, the source for calls belongs to the call. Android lets the service for screen readers listen beside it only with the other one.
        val source = if (Calls.active) MediaRecorder.AudioSource.VOICE_RECOGNITION else MediaRecorder.AudioSource.VOICE_COMMUNICATION
        // Without the last line but one, Android would give silence to every other app that records while Dost listens.
        val record = AudioRecord.Builder().setAudioSource(source)
            .setAudioFormat(AudioFormat.Builder().setEncoding(format).setSampleRate(16000).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build())
            .setPrivacySensitive(false).setBufferSizeInBytes(size).build()
        own += record.audioSessionId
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
        loud = 0f
    }

    companion object {
        /** Less than this is silence for the waves, as in ui/scene.js. */
        const val QUIET = .008f
        private val HEADPHONES = setOf(AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET)
        /** Not the one that waits for "Hey Google": it is always there. */
        private val RECORDS = setOf(MediaRecorder.AudioSource.DEFAULT, MediaRecorder.AudioSource.MIC, MediaRecorder.AudioSource.CAMCORDER, MediaRecorder.AudioSource.VOICE_RECOGNITION,
            MediaRecorder.AudioSource.VOICE_COMMUNICATION, MediaRecorder.AudioSource.UNPROCESSED, MediaRecorder.AudioSource.VOICE_PERFORMANCE)
    }
}

/** Plays the voice block by block, and can stop at once. Its methods work from every thread. `heard` tells if the user can hear a sentence, one time for each. */
class Speaker(private val heard: (Boolean) -> Unit) {
    private class Block(val id: Int, val frame: ByteArray)
    /** The loudness of the sound before this frame of the track. */
    private class Part(val end: Long, val loud: Float)

    private val blocks = LinkedBlockingQueue<Block>()
    private val parts = LinkedBlockingDeque<Part>()
    private val lock = Any()
    private var track: AudioTrack? = null
    private var written = 0L
    /** When the last sound ends. The track itself can stop before its end, for example when the headphones go. */
    private var until = 0L
    private var told = 0
    private var newest = 0
    private var stopped = 0
    private var volume = 1f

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

    /** Somebody talks into the sentence: the voice becomes low, and later normal again. */
    fun soften(on: Boolean) {
        synchronized(lock) {
            volume = if (on) 0.2f else 1f
            track?.setVolume(volume)
        }
    }

    fun stop() {
        synchronized(lock) {
            stopped = newest
            blocks.clear()
            parts.clear()
            until = 0
            written = 0
            track?.apply { pause(); flush() }
        }
    }

    /** How loud the sound is that the user hears at this moment: 0 is silence, and speech is about 0.1. */
    val loud: Float get() = synchronized(lock) {
        val at = (track ?: return 0f).playbackHeadPosition.toLong() and 0xFFFFFFFFL
        while (parts.peekFirst()?.let { it.end <= at } == true) parts.pollFirst()
        if (SystemClock.uptimeMillis() > until) parts.clear()
        parts.peekFirst()?.loud ?: 0f
    }

    /** Some of the voice is still to be heard. */
    val sounds get() = synchronized(lock) { SystemClock.uptimeMillis() < until }

    private fun tell(id: Int, can: Boolean) {
        if (told == id) return
        told = id
        heard(can)
    }

    private fun write(block: Block) {
        var at = 5
        while (at < block.frame.size) {
            val track = synchronized(lock) {
                if (block.id <= stopped) return
                try {
                    (track ?: make().also { track = it; written = 0 }).apply { if (playState != AudioTrack.PLAYSTATE_PLAYING) play() }
                } catch (_: RuntimeException) { // No way to play sound now.
                    lose()
                    null
                }
            } ?: return tell(block.id, false)
            // Small parts, so a stop never waits long.
            val size = minOf(2400, block.frame.size - at)
            val done = track.write(block.frame, at, size)
            if (done < 0) {
                synchronized(lock) { lose() } // For example, the headphones are gone.
                told = 0
                return tell(block.id, false)
            }
            synchronized(lock) {
                if (block.id <= stopped) return
                written += done / 2
                until = maxOf(until, SystemClock.uptimeMillis() + DELAY) + done / 48 // 48 bytes are one millisecond.
                parts.add(Part(written, loudness(block.frame, at, done)))
            }
            tell(block.id, true)
            at += done
        }
    }

    private fun lose() {
        track?.release()
        track = null
        until = 0
        parts.clear()
    }

    private fun make(): AudioTrack {
        val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(24000).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build()
        val size = maxOf(AudioTrack.getMinBufferSize(24000, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT), 9600)
        return AudioTrack.Builder().setAudioFormat(format).setAudioAttributes(USE).setBufferSizeInBytes(size).setTransferMode(AudioTrack.MODE_STREAM).build()
            // Else a short "Haan" would wait for the next sentence.
            .apply {
                if (Build.VERSION.SDK_INT >= 31) startThresholdInFrames = 1200
                setVolume(volume)
            }
    }

    companion object {
        /** From the track to the air, and a little echo of the room. */
        private const val DELAY = 250L
        val USE: AudioAttributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
    }
}

/** 0 to 1, the same measure as in ui/audio. */
private fun loudness(block: ByteArray, from: Int, size: Int): Float {
    val samples = ByteBuffer.wrap(block, from, size).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
    val count = samples.remaining().coerceAtLeast(1)
    var sum = 0.0
    while (samples.hasRemaining()) (samples.get() / 32768.0).let { sum += it * it }
    return sqrt(sum / count).toFloat()
}
