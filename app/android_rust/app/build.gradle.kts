plugins {
    id("com.android.application")
}

dependencies {
    // QR decoding in the camera scanner; pure Java, no AndroidX dependency.
    implementation(files("libs/zxing-core-3.5.3.jar"))
}

android {
    namespace = "com.sanbiao.lite"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.sanbiao.lite"
        minSdk = 24
        targetSdk = 36
        versionCode = 96
        versionName = "0.11.31"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    // Sign release builds with the standard debug key so the APK installs
    // straight onto a phone (and updates the earlier debug install in place).
    signingConfigs {
        create("sharedDebugKey") {
            storeFile = File(System.getProperty("user.home"), ".android/debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
    }

    sourceSets {
        getByName("main") {
            // Prebuilt Rust cdylib, dropped here by build-rust-apk.ps1
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    buildTypes {
        getByName("debug") {
            isMinifyEnabled = false
        }
        getByName("release") {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("sharedDebugKey")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            keepDebugSymbols += "**/*.so"
        }
    }
}
