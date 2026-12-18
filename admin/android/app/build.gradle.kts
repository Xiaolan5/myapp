plugins {
    id("com.android.application")
}

android {
    namespace = "com.sanbiao.admin"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.sanbiao.admin"
        minSdk = 24
        targetSdk = 36
        versionCode = 2
        versionName = "0.2.0"
    }

    // 与 app 模块一致：用 Android 自带的 debug 密钥签 release 包，
    // 这样产出的 APK 能直接装上手机，也方便后续原地覆盖升级。
    signingConfigs {
        create("sharedDebugKey") {
            storeFile = File(System.getProperty("user.home"), ".android/debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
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

    // 纯 Java + WebView 壳，没有任何 native 库和第三方依赖。
    buildFeatures {
        buildConfig = false
    }
}
