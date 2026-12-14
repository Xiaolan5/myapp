pluginManagement {
    repositories {
        // 复用 app/tools 下已缓存的本地仓库，离线也能解析到 AGP。
        maven { url = uri("${settingsDir}/../../app/tools/maven-local") }
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.PREFER_SETTINGS)
    repositories {
        maven { url = uri("${settingsDir}/../../app/tools/maven-local") }
        google()
        mavenCentral()
    }
}

rootProject.name = "sanbiao-admin"
include(":app")
