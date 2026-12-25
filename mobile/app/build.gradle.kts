plugins { id("com.android.application") }

// cargo xtask android compiles the engine to build/rust, gives the version, and then calls Gradle.
val dostVersion = providers.gradleProperty("dostVersion").getOrElse("0.0.1")

// The phone draws the birds of the desktop from the same file.
val birds = tasks.register<Copy>("birds") {
    from("../../ui/birds.js")
    into(layout.buildDirectory.dir("ui"))
}
tasks.named("preBuild") { dependsOn(birds) }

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
    sourceSets["main"].assets.srcDir("build/ui")
    testOptions.unitTests.isIncludeAndroidResources = true
    buildTypes {
        // A preview that people install by hand. A release in a store needs a key of the team.
        release { signingConfig = signingConfigs["debug"] }
    }
}

dependencies {
    // Tests on the computer with the classes of Android, for the rules that the Kotlin side keeps.
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
}
