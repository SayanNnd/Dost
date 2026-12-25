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
        if (!Dost.busy) main.postDelayed(rest, REST_AFTER)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        if (intent?.action == STOP) {
            Dost.stopAll()
            stopSelf()
            return START_NOT_STICKY
        }
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("talk", "Dost listens", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(this, 1, Intent(this, TalkService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(this, "talk")
            .setSmallIcon(R.drawable.small)
            .setContentTitle("Dost is with you")
            .setContentText("It can hear you while the square behind the bird is orange.")
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Stop", stop).build())
            .build()
        startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        running = true
        Dost.watchers += watch
        Dost.changed()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running = false
        main.removeCallbacks(rest)
        Dost.watchers -= watch
        if (Dost.listening) Dost.stopListening()
        Dost.changed()
        super.onDestroy()
    }

    companion object {
        private const val STOP = "stop"
        private const val REST_AFTER = 120_000L
        var running = false
            private set
    }
}
