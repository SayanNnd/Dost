package `in`.dost.mobile

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import java.io.File
import org.json.JSONArray

/**
 * Rings when a saved task is due, also while Dost is closed. Dost offers the task by itself when it opens.
 * `on` is the other device of the user that starts this task. Here it is only a reminder.
 */
class Reminders : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != RING) {
            // The phone started again, or Dost is new. Android forgot the alarms.
            val saved = runCatching { JSONArray(File(context.filesDir, "later.json").readText()) }.getOrDefault(JSONArray())
            context.getSharedPreferences("alarms", Context.MODE_PRIVATE).edit().clear().apply()
            return plan(context, saved)
        }
        val period = when (intent.getStringExtra("repeat")) { "daily" -> DAY; "weekly" -> 7 * DAY; else -> 0 }
        val other = intent.getStringExtra("on").orEmpty()
        if (period > 0) alarm(context, intent.data!!, intent.getStringExtra("task")!!, intent.getLongExtra("at", 0) + period, intent.getStringExtra("repeat")!!, other)
        if (Dost.elder) Dost.stayAwake(60_000) // The engine looks for due tasks each ten seconds.
        if (MainActivity.visible) return // Dost asks on the screen.
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel("later", "Saved tasks", NotificationManager.IMPORTANCE_HIGH))
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(context, "later")
            .setSmallIcon(R.drawable.small)
            .setContentTitle(if (other.isEmpty()) "Dost: it is time" else "Dost: it is time, on $other")
            .setContentText(intent.getStringExtra("task"))
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        manager.notify(intent.data!!.schemeSpecificPart, 2, notification)
    }

    companion object {
        private const val RING = "in.dost.mobile.RING"
        private const val DAY = 86_400_000L

        private fun intent(context: Context, id: Uri) = Intent(context, Reminders::class.java).setAction(RING).setData(id)

        private fun alarm(context: Context, id: Uri, task: String, at: Long, repeat: String, on: String) {
            val ring = intent(context, id).putExtra("task", task).putExtra("at", at).putExtra("repeat", repeat).putExtra("on", on)
            val pending = PendingIntent.getBroadcast(context, 0, ring, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            context.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
        }

        /** One alarm for each task in the list, and none for the tasks that are gone. */
        fun plan(context: Context, tasks: JSONArray) {
            val known = context.getSharedPreferences("alarms", Context.MODE_PRIVATE)
            val next = known.edit().clear()
            val ids = mutableSetOf<String>()
            for (i in 0 until tasks.length()) {
                val task = tasks.getJSONObject(i)
                val (id, at) = task.getString("id") to task.getLong("at")
                ids += id
                next.putLong(id, at)
                if (at > System.currentTimeMillis() && known.getLong(id, 0) != at) alarm(context, Uri.fromParts("dost", id, null), task.getString("task"), at, task.optString("repeat", "none"), task.optString("on"))
            }
            for (id in known.all.keys - ids) {
                val uri = Uri.fromParts("dost", id, null)
                PendingIntent.getBroadcast(context, 0, intent(context, uri), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_NO_CREATE)?.let {
                    context.getSystemService(AlarmManager::class.java).cancel(it)
                    it.cancel()
                }
                context.getSystemService(NotificationManager::class.java).cancel(id, 2)
            }
            next.apply()
        }
    }
}
