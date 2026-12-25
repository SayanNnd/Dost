package `in`.dost.mobile

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.Looper
import android.view.ContextThemeWrapper
import android.view.LayoutInflater
import android.view.View
import android.view.View.MeasureSpec
import android.widget.ScrollView
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The look of the computer on the phone. The pictures go to build/screens, for a person to look at. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = "w360dp-h740dp-xhdpi")
class LookTest {
    private val context = ContextThemeWrapper(RuntimeEnvironment.getApplication(), R.style.Dost)

    @Test
    fun the_phone_has_the_six_birds_of_the_computer() {
        assertEquals(listOf("Bulbul", "Neeli", "Mithu", "Gyani", "Mayuri", "Gauri"), Birds.all(context).values.map { it.name })
    }

    @Test
    fun draws_a_bird_on_its_branch() {
        val view = BirdView(context, null).apply { bird = "neeli"; layout(0, 0, 300, 320) }
        val picture = Bitmap.createBitmap(300, 320, Bitmap.Config.ARGB_8888).also { view.draw(Canvas(it)) }
        // These are the colours of Neeli. One pixel of the bird is a square of 10 here. The body and the branch never move.
        assertEquals(Color.parseColor("#2b62b8"), picture.getPixel(135, 145))
        assertEquals(Color.parseColor("#1b1f3b"), picture.getPixel(85, 145))
        assertEquals(Color.parseColor("#4fae5a"), picture.getPixel(225, 225))
        assertEquals(Color.TRANSPARENT, picture.getPixel(5, 5))
    }

    @Test
    fun an_open_microphone_puts_the_bird_on_an_orange_square() {
        val view = BirdView(context, null).apply {
            setBackgroundResource(R.drawable.listening)
            layout(0, 0, 150, 160)
        }
        fun picture() = Bitmap.createBitmap(150, 160, Bitmap.Config.ARGB_8888).also { view.draw(Canvas(it)) }
        assertEquals(Color.TRANSPARENT, picture().getPixel(10, 2))
        view.isSelected = true // As show() does while the microphone is open.
        val open = picture()
        assertEquals(context.getColor(R.color.saffron), open.getPixel(10, 2))
        assertEquals(Color.TRANSPARENT, open.getPixel(1, 1))
    }

    @Test
    fun pictures_of_the_screens() = pictures("light")

    @Test
    @Config(qualifiers = "+night")
    fun pictures_of_the_screens_at_night() = pictures("dark")

    private fun pictures(name: String) {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val themed = ContextThemeWrapper(activity, R.style.Dost)
        Dost.lines.clear()
        Dost.lines += listOf(
            Dost.Line("user", "Asha ko WhatsApp pe bolo ki main kal aaunga"),
            Dost.Line("step", "Opening WhatsApp", "done"),
            Dost.Line("step", "Typing \"Main kal aaunga\"", "running"),
            Dost.Line("dost", "Asha ko bata diya ki aap kal aayenge."),
        )
        val main = DostView(themed, overOthers = false)
        activity.setContentView(main)
        shadowOf(Looper.getMainLooper()).idle()
        save("main-$name", main, 1480)
        val panel = DostView(themed, overOthers = true)
        activity.setContentView(panel)
        shadowOf(Looper.getMainLooper()).idle()
        save("panel-$name", panel)
        val settings = LayoutInflater.from(themed).inflate(R.layout.settings, null) as ScrollView
        showBirds(settings.findViewById(R.id.birds), "mithu")
        save("settings-$name", settings.getChildAt(0))
    }

    /** `height` 0 is as high as the contents. */
    private fun save(name: String, view: View, height: Int = 0) {
        val tall = if (height > 0) MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY) else MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)
        view.measure(MeasureSpec.makeMeasureSpec(720, MeasureSpec.EXACTLY), tall)
        view.layout(0, 0, view.measuredWidth, view.measuredHeight)
        val picture = Bitmap.createBitmap(view.measuredWidth, view.measuredHeight, Bitmap.Config.ARGB_8888)
        Canvas(picture).also {
            it.drawColor(view.context.getColor(R.color.paper))
            view.draw(it)
        }
        File("build/screens").mkdirs()
        File("build/screens/$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
