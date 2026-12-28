package `in`.dost.mobile

/** The engine, in Rust: crates/android/src/jni.rs. Text travels as UTF-8 bytes. */
object Native {
    init {
        // The trained reader uses one thread. With more, they all wait for each other: crates/desktop/src/reply.rs.
        android.system.Os.setenv("RAYON_NUM_THREADS", "1", true)
        System.loadLibrary("dost_android")
    }

    /** Starts an engine and returns the number of its session, or 0. */
    external fun open(config: ByteArray): Long

    /** Waits for the next thing to show: 0 and JSON, or 1 and a block of the voice. Null after the end. */
    external fun next(session: Long): ByteArray?

    external fun send(session: Long, message: ByteArray)

    external fun audio(session: Long, pcm: ByteArray)

    external fun close(session: Long)
}
