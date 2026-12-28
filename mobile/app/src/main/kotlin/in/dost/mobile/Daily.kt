package `in`.dost.mobile

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.AlarmClock
import android.provider.CalendarContract
import android.provider.ContactsContract
import android.provider.Settings
import android.telephony.TelephonyManager
import android.text.format.DateFormat
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.util.Calendar
import java.util.Date
import org.json.JSONArray
import org.json.JSONObject

/** Alarms, calls, SMS, dates and switches, with the functions of Android itself. crates/android/src/daily.rs asks the user before a call. */
object Daily {
    private fun refuse(why: String): Nothing = throw Hands.Refused(why)

    private fun open(context: Context, intent: Intent, missing: String) = try {
        (HandsService.now ?: context).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        refuse(missing)
    }

    /** Asks the user the first time, and waits as long as the engine does. */
    private fun allowed(context: Context, permission: String): Boolean {
        fun has() = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
        if (has()) return true
        AllowActivity.done = false
        open(context, Intent(context, AllowActivity::class.java).putExtra("permission", permission), "Android cannot ask for the permission.")
        val end = SystemClock.uptimeMillis() + 17_000
        while (!has() && !AllowActivity.done && SystemClock.uptimeMillis() < end) Thread.sleep(150)
        return has()
    }

    // ------------------------------------------------------------ people

    fun contacts(context: Context, name: String): JSONArray {
        if (!allowed(context, Manifest.permission.READ_CONTACTS)) {
            refuse("Dost may not read the contacts. If Android shows a question about it now, use wait_for_user and then try again. Otherwise ask the user for the number, or to allow it in the settings of the phone, under Apps, Dost, Permissions.")
        }
        val phone = ContactsContract.CommonDataKinds.Phone.CONTENT_FILTER_URI.buildUpon().appendPath(name).build()
        val columns = arrayOf(ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME, ContactsContract.CommonDataKinds.Phone.NUMBER, ContactsContract.CommonDataKinds.Phone.TYPE, ContactsContract.CommonDataKinds.Phone.LABEL)
        val found = JSONArray()
        val seen = mutableSetOf<String>()
        context.contentResolver.query(phone, columns, null, null, null)?.use {
            while (it.moveToNext() && found.length() < 20) {
                val number = it.getString(1) ?: continue
                // Accounts such as WhatsApp save the same number again, with or without +91.
                if (!seen.add(it.getString(0) + number.filter(Char::isDigit).takeLast(10))) continue
                val kind = ContactsContract.CommonDataKinds.Phone.getTypeLabel(context.resources, it.getInt(2), it.getString(3))
                found.put(JSONObject().put("name", it.getString(0)).put("number", number).put("kind", kind.toString()))
            }
        }
        return found
    }

    fun dial(context: Context, number: String): String {
        if (Calls.active) refuse("The user is in a call already.")
        val to = Uri.fromParts("tel", number, null)
        val phone = context.getSystemService(TelephonyManager::class.java)
        val emergency = runCatching { phone.isEmergencyNumber(number) }.getOrDefault(number.length <= 3)
        // Android lets only the user call for help.
        if (emergency || !allowed(context, Manifest.permission.CALL_PHONE)) {
            open(context, Intent(Intent.ACTION_DIAL, to), "This phone has no app for calls.")
            return "The number is in the phone app and nobody is called yet. " + if (emergency) "The user must press the call button now. Tell them." else "The user can press the call button there."
        }
        open(context, Intent(Intent.ACTION_CALL, to), "This phone has no app for calls.")
        return "The phone calls now."
    }

    fun sms(context: Context, number: String, text: String): String {
        open(context, Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", number, null)).putExtra("sms_body", text), "This phone has no app for SMS.")
        return "Opened."
    }

    // ------------------------------------------------------------ the clock and the calendar

    fun alarm(context: Context, args: JSONObject): String {
        val label = args.optString("label")
        val none = "This phone has no clock app that takes alarms from Dost."
        if (args.has("seconds")) {
            open(context, Intent(AlarmClock.ACTION_SET_TIMER).putExtra(AlarmClock.EXTRA_LENGTH, args.getInt("seconds")).putExtra(AlarmClock.EXTRA_MESSAGE, label).putExtra(AlarmClock.EXTRA_SKIP_UI, true), none)
            return "The clock app got the timer."
        }
        val (hour, minute) = args.getInt("hour") to args.getInt("minute")
        val intent = Intent(AlarmClock.ACTION_SET_ALARM).putExtra(AlarmClock.EXTRA_HOUR, hour).putExtra(AlarmClock.EXTRA_MINUTES, minute)
            .putExtra(AlarmClock.EXTRA_MESSAGE, label).putExtra(AlarmClock.EXTRA_SKIP_UI, true)
        val days = args.optJSONArray("days") ?: JSONArray()
        val week = listOf("sun", "mon", "tue", "wed", "thu", "fri", "sat")
        val chosen = (0 until days.length()).map { week.indexOf(days.getString(it)) }.filter { it >= 0 }.map { it + Calendar.SUNDAY }
        if (chosen.isNotEmpty()) intent.putIntegerArrayListExtra(AlarmClock.EXTRA_DAYS, ArrayList(chosen))
        open(context, intent, none)
        // The clock app says nothing back. The next alarm of the phone is what can be seen from here.
        Thread.sleep(1200)
        val next = context.getSystemService(AlarmManager::class.java).nextAlarmClock?.triggerTime
        val shown = next?.let { DateFormat.format("EEE HH:mm", Date(it)) }
        return "The clock app got the alarm for %02d:%02d. ".format(hour, minute) + if (shown == null) "But the phone shows no next alarm, so open the clock and look." else "The next alarm of this phone is $shown."
    }

    fun event(context: Context, args: JSONObject): String {
        val start = args.getString("start").trim()
        val intent = Intent(Intent.ACTION_INSERT, CalendarContract.Events.CONTENT_URI).putExtra(CalendarContract.Events.TITLE, args.getString("title"))
        try {
            if ('T' in start || ' ' in start) {
                val from = LocalDateTime.parse(start.replace(' ', 'T')).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
                intent.putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, from).putExtra(CalendarContract.EXTRA_EVENT_END_TIME, from + args.optLong("minutes", 60).coerceIn(1, 100_000) * 60_000)
            } else {
                val from = LocalDate.parse(start).atStartOfDay().toInstant(ZoneOffset.UTC).toEpochMilli()
                intent.putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, from).putExtra(CalendarContract.EXTRA_EVENT_END_TIME, from + 86_400_000).putExtra(CalendarContract.EXTRA_EVENT_ALL_DAY, true)
            }
        } catch (_: java.time.format.DateTimeParseException) {
            refuse("Write the start like 2026-12-31T18:00.")
        }
        args.optString("place").takeIf(String::isNotBlank)?.let { intent.putExtra(CalendarContract.Events.EVENT_LOCATION, it) }
        open(context, intent, "This phone has no calendar app.")
        return "Opened."
    }

    // ------------------------------------------------------------ switches

    private val PAGES = mapOf(
        "wifi" to Settings.Panel.ACTION_WIFI, "mobile_data" to Settings.Panel.ACTION_INTERNET_CONNECTIVITY, "bluetooth" to Settings.ACTION_BLUETOOTH_SETTINGS,
        "airplane_mode" to Settings.ACTION_AIRPLANE_MODE_SETTINGS, "hotspot" to Settings.ACTION_WIRELESS_SETTINGS, "location" to Settings.ACTION_LOCATION_SOURCE_SETTINGS,
        "battery" to Intent.ACTION_POWER_USAGE_SUMMARY, "display" to Settings.ACTION_DISPLAY_SETTINGS, "sound" to Settings.ACTION_SOUND_SETTINGS,
        "storage" to Settings.ACTION_INTERNAL_STORAGE_SETTINGS, "date" to Settings.ACTION_DATE_SETTINGS,
    )

    fun setting(context: Context, what: String, value: String): String {
        val audio = context.getSystemService(AudioManager::class.java)
        val notes = context.getSystemService(NotificationManager::class.java)
        fun on() = when (value) { "on" -> true; "off" -> false; else -> refuse("Say on or off.") }
        fun share() = value.removeSuffix("%").trim().toIntOrNull()?.takeIf { it in 0..100 } ?: refuse("Say a number from 0 to 100.")
        fun page(action: String, why: String, own: Boolean = false): String {
            open(context, Intent(action).apply { if (own) data = Uri.fromParts("package", context.packageName, null) }, "This phone does not have that page.")
            return "Opened $why"
        }
        fun loud(stream: Int): String {
            val (low, high) = audio.getStreamMinVolume(stream) to audio.getStreamMaxVolume(stream)
            val wanted = low + Math.round((high - low) * share() / 100f)
            audio.setStreamVolume(stream, wanted, AudioManager.FLAG_SHOW_UI)
            val now = audio.getStreamVolume(stream)
            return if (now == wanted) "Done: $what is ${share()}%." else "The phone did not take it: $what is ${(now - low) * 100 / (high - low)}%. Do Not Disturb can hold it."
        }
        fun quiet() = page(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS, "the page where the user must allow Dost to change Do Not Disturb. This is needed one time. Then try again.")
        return when (what) {
            "torch" -> {
                val camera = context.getSystemService(CameraManager::class.java)
                val light = camera.cameraIdList.firstOrNull { camera.getCameraCharacteristics(it).get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true } ?: refuse("This phone has no torch.")
                camera.setTorchMode(light, on())
                "Done: the torch is $value."
            }
            "brightness" -> {
                val wanted = share()
                if (!Settings.System.canWrite(context)) return page(Settings.ACTION_MANAGE_WRITE_SETTINGS, "the page where the user must allow Dost to change settings. This is needed one time. Then try again.", true)
                Settings.System.putInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS_MODE, Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL)
                // The eye sees the square, as the slider of the phone does.
                Settings.System.putInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS, (wanted * wanted * 255 / 10_000).coerceIn(2, 255))
                "Done: the brightness is $wanted%, and it does not change with the light around any more."
            }
            "volume" -> loud(AudioManager.STREAM_MUSIC)
            "ring_volume" -> loud(AudioManager.STREAM_RING)
            "alarm_volume" -> loud(AudioManager.STREAM_ALARM)
            "ringer" -> {
                val mode = mapOf("normal" to AudioManager.RINGER_MODE_NORMAL, "vibrate" to AudioManager.RINGER_MODE_VIBRATE, "silent" to AudioManager.RINGER_MODE_SILENT)[value] ?: refuse("Say normal, vibrate or silent.")
                if (value == "silent" && !notes.isNotificationPolicyAccessGranted) return quiet()
                try {
                    audio.ringerMode = mode
                } catch (_: SecurityException) { // Do Not Disturb is on.
                    return quiet()
                }
                if (audio.ringerMode == mode) "Done: the ringer is $value." else "The phone did not take it."
            }
            "do_not_disturb" -> {
                val wanted = if (on()) NotificationManager.INTERRUPTION_FILTER_PRIORITY else NotificationManager.INTERRUPTION_FILTER_ALL
                if (!notes.isNotificationPolicyAccessGranted) return quiet()
                notes.setInterruptionFilter(wanted)
                "Done: Do Not Disturb is $value."
            }
            else -> page(PAGES[what] ?: refuse("There is no setting $what."), "the page for ${what.replace('_', ' ')}. Android lets only a tap change it. Click the switch there if the user wanted that.")
        }
    }
}

/** Shows the question of Android for one permission, when the user asks for something that needs it. */
class AllowActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val permission = intent.getStringExtra("permission")
        if (permission !in listOf(Manifest.permission.READ_CONTACTS, Manifest.permission.CALL_PHONE)) return finish()
        if (state == null) requestPermissions(arrayOf(permission), 1)
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        done = true
        finish()
    }

    companion object {
        /** The user answered. */
        @Volatile var done = false
    }
}
