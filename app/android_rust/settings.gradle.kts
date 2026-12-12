pluginManagement {
    repositories {
        maven { url = uri("${settingsDir}/../tools/maven-local") }
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.PREFER_SETTINGS)
    repositories {
        maven { url = uri("${settingsDir}/../tools/maven-local") }
        google()
        mavenCentral()
    }
}

rootProject.name = "sanbiao-rust"
include(":app")
