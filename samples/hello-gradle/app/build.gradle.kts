plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.fmsouza.droidless.sample"
    compileSdk = 36
    // Java only: no Kotlin sources, so no Kotlin standard library to download.
    enableKotlin = false

    defaultConfig {
        applicationId = "io.github.fmsouza.droidless.sample"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"
    }

    // A keystore that does not exist: the release build succeeds only because droidless switches
    // the project's signing off and signs the bundle itself.
    signingConfigs {
        create("release") {
            storeFile = file("does-not-exist.jks")
            storePassword = "none"
            keyAlias = "none"
            keyPassword = "none"
        }
    }

    buildTypes {
        getByName("release") {
            signingConfig = signingConfigs.getByName("release")
        }
    }
}
