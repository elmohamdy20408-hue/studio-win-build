// The spike shell: a native Kotlin + Jetpack Compose app over the Rust
// engine (crates/concat-mobile). Same application id as the shipping Slint
// app (app.concat.editor), so it installs over it as an update.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}
rootProject.name = "concat-spike"
include(":app")
