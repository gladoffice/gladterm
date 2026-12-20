plugins {
    id("com.android.application") version "9.3.1"
    id("org.jetbrains.kotlin.plugin.compose") version "2.2.10"
}

android {
    namespace = "dev.gladterm.mobile"
    compileSdk = 36
    defaultConfig {
        applicationId = "dev.gladterm.mobile"
        minSdk = 28
        targetSdk = 36
        versionCode = 7
        versionName = "1.0.0-alpha.0.dev.6"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    buildFeatures { compose = true }
    sourceSets["main"].apply {
        kotlin.directories += "build/rust/kotlin"
        jniLibs.directories += "build/rust/jniLibs"
    }
}

dependencies {
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation("com.google.zxing:core:3.5.4")
    implementation(platform("androidx.compose:compose-bom:2026.01.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.12.2")
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
