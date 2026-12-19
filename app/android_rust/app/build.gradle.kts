import java.io.FileInputStream
import java.util.Properties

plugins {
    id("com.android.application")
}

// 正式发布签名配置放在 android_rust/keystore.properties（不入库，见 .gitignore）。
// 缺失时 release 构建直接失败，避免误用 debug key 发布。
val keystorePropsFile = rootProject.file("keystore.properties")
val keystoreProps = Properties()
if (keystorePropsFile.exists()) {
    FileInputStream(keystorePropsFile).use { keystoreProps.load(it) }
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
        versionCode = 100
        versionName = "0.11.35"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    // 正式发布签名（RSA 2048，别名 sanbiao）；debug 构建仍走系统 debug key。
    signingConfigs {
        create("release") {
            storeFile = File(keystoreProps.getProperty("storeFile", ""))
            storePassword = keystoreProps.getProperty("storePassword", "")
            keyAlias = keystoreProps.getProperty("keyAlias", "")
            keyPassword = keystoreProps.getProperty("keyPassword", "")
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
            signingConfig = signingConfigs.getByName("release")
        }
    }

    // 只要本次构建包含 release 任务，就必须有正式签名配置。
    gradle.taskGraph.whenReady {
        if (hasTask(":app:assembleRelease") && !keystorePropsFile.exists()) {
            throw GradleException(
                "缺少 app/android_rust/keystore.properties，无法用正式签名打包 release；" +
                    "备份见 archive/keystore-backup-20261219/README.txt"
            )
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
