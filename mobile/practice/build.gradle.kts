plugins { id("com.android.application") }

// Two small apps for the test on the emulator. They are not part of Dost.
android {
    namespace = "in.dost.practice"
    compileSdk = 36
    defaultConfig {
        applicationId = "in.dost.practice"
        minSdk = 30
        targetSdk = 36
    }
}
