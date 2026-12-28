package `in`.dost.mobile

import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_SET_TEXT
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf

/** The rules that the accessibility service keeps itself. The engine checks them again: crates/android/tests/phone.rs. */
@RunWith(RobolectricTestRunner::class)
class HandsServiceTest {
    private val context = RuntimeEnvironment.getApplication()
    private val hands = Robolectric.buildService(HandsService::class.java).create().get()

    @Suppress("DEPRECATION") // Robolectric ties a node to a view only in obtain.
    private fun item(set: AccessibilityNodeInfo.() -> Unit) = AccessibilityNodeInfo.obtain(View(context)).apply {
        isVisibleToUser = true
        isEnabled = true
        set()
    }

    /** What the service gives the engine for a screen of another app with these items. */
    private fun screen(vararg items: AccessibilityNodeInfo): List<JSONObject> {
        val root = item { packageName = "in.test.bank" }
        items.forEach { shadowOf(root).addChild(it) }
        shadowOf(hands).setRootInActiveWindow(root)
        val all = hands.screen().getJSONArray("items")
        return List(all.length()) { all.getJSONObject(it) }
    }

    @Test
    fun the_text_of_a_password_field_stays_on_the_phone() {
        val password = item { isEditable = true; isPassword = true; text = "s3cret" }
        val hint = item { isEditable = true; text = "Enter OTP"; hintText = "Enter OTP"; isShowingHintText = true }
        val name = item { isEditable = true; text = "Asha" }
        val (_, shownPassword, shownHint, shownName) = screen(password, hint, name)
        assertFalse(shownPassword.toString(), shownPassword.has("text"))
        assertTrue(shownPassword.getBoolean("password"))
        assertFalse(shownHint.toString(), shownHint.has("text"))
        assertEquals("Asha", shownName.getString("text"))
    }

    @Test
    fun never_types_into_a_password_field() {
        val password = item { isEditable = true; isPassword = true }
        val name = item { isEditable = true }
        val (_, shownPassword, shownName) = screen(password, name)
        val refused = assertThrows(Hands.Refused::class.java) { hands.type(shownPassword.getInt("ref"), "s3cret", true) }
        assertTrue(refused.message, refused.message!!.contains("password field"))
        assertFalse(ACTION_SET_TEXT in shadowOf(password).performedActions)
        assertEquals("Done.", hands.type(shownName.getInt("ref"), "Asha", true))
        assertTrue(ACTION_SET_TEXT in shadowOf(name).performedActions)
    }
}
