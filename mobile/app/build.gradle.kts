plugins { id("com.android.application") }

// cargo xtask android compiles the engine to build/rust, gives the version, and then calls Gradle.
val dostVersion = providers.gradleProperty("dostVersion").getOrElse("0.0.1")

android {
    namespace = "in.dost.mobile"
    compileSdk = 36
    defaultConfig {
        applicationId = "in.dost.mobile"
        minSdk = 30 // Android 11: pictures of the screen, and Enter in a field.
        targetSdk = 36
        versionName = dostVersion
        versionCode = dostVersion.split(".").fold(0) { all, part -> all * 100 + (part.toIntOrNull() ?: 0) }
    }
    buildFeatures { buildConfig = true }
    sourceSets["main"].jniLibs.srcDir("build/rust")
    buildTypes {
        // A preview that people install by hand. A release in a store needs a key of the team.
        release { signingConfig = signingConfigs["debug"] }
    }
}
