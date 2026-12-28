package `in`.dost.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Handler
import android.os.IBinder
import android.os.Looper

/** Keeps the microphone while the user is in another app, and shows that in a notification with a stop button. */
class TalkService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val rest = Runnable { stopSelf() }
    private val watch: () -> Unit = {
        main.removeCallbacks(rest)
        // In a call, on a locked phone and while the user closed the microphone, Dost waits for a longer time.
        if (!Dost.busy) main.postDelayed(rest, if (Dost.wanted || Dost.muted) WAIT_FOR else REST_AFTER)
        if (running && shown != Dost.listening) getSystemService(NotificationManager::class.java).notify(1, notification())
    }
    private var shown = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        if (intent?.action == STOP) {
            Dost.stopAll()
            stopSelf()
            return START_NOT_STICKY
        }
        if (intent?.action == MICROPHONE && running) {
            Talk.toggle(this)
            return START_NOT_STICKY
        }
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("talk", "Dost listens", NotificationManager.IMPORTANCE_LOW))
        try {
            startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        } catch (error: SecurityException) { // The user took the permission away a moment ago.
            stopSelf()
            Dost.micFailed(MainActivity.NO_MICROPHONE)
            return START_NOT_STICKY
        }
        running = true
        Dost.watchers += watch
        Dost.changed()
        return START_NOT_STICKY
    }

    private fun notification(): Notification {
        shown = Dost.listening
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(this, 1, Intent(this, TalkService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE)
        val microphone = PendingIntent.getService(this, 2, Intent(this, TalkService::class.java).setAction(MICROPHONE), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, "talk")
            .setSmallIcon(R.drawable.small)
            .setContentTitle("Dost is with you")
            .setContentText(if (Dost.guard == Dost.Guard.ON) "It listens to this call for signs of fraud." else if (shown) "Its microphone is open." else "Its microphone is closed.")
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, if (shown) "Mute" else "Unmute", microphone).build())
            .addAction(Notification.Action.Builder(null, "Stop", stop).build())
            .setOnlyAlertOnce(true)
            .build()
    }

    /** The user swiped the app away. That closes Dost, also over other apps. */
    override fun onTaskRemoved(root: Intent?) {
        if (root?.component?.className == MainActivity::class.java.name) {
            Dost.stopAll()
            stopSelf()
        }
    }

    override fun onDestroy() {
        running = false
        main.removeCallbacks(rest)
        Dost.watchers -= watch
        if (Dost.wanted) Dost.stopListening()
        Dost.changed()
        super.onDestroy()
    }

    companion object {
        private const val STOP = "stop"
        private const val MICROPHONE = "microphone"
        private const val WAIT_FOR = 30 * 60_000L
        private const val REST_AFTER = 120_000L
        var running = false
            private set
    }
}
