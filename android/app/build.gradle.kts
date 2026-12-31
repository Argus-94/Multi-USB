plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val releaseStoreFilePath = providers.gradleProperty("windusbReleaseStoreFile")
    .orElse(providers.environmentVariable("WINDUSB_RELEASE_STORE_FILE")).orNull
val releaseStorePassword = providers.gradleProperty("windusbReleaseStorePassword")
    .orElse(providers.environmentVariable("WINDUSB_RELEASE_STORE_PASSWORD")).orNull
val releaseKeyAlias = providers.gradleProperty("windusbReleaseKeyAlias")
    .orElse(providers.environmentVariable("WINDUSB_RELEASE_KEY_ALIAS")).orNull
val releaseKeyPassword = providers.gradleProperty("windusbReleaseKeyPassword")
    .orElse(providers.environmentVariable("WINDUSB_RELEASE_KEY_PASSWORD")).orNull
val releaseSigningReady = releaseStoreFilePath?.let { file(it).isFile } == true &&
    !releaseStorePassword.isNullOrBlank() && !releaseKeyAlias.isNullOrBlank() &&
    !releaseKeyPassword.isNullOrBlank()

val verifyReleaseSigning by tasks.registering {
    doLast {
        if (!releaseSigningReady) {
            throw GradleException(
                "Release signing requires a production keystore and the WINDUSB_RELEASE_STORE_FILE, " +
                    "WINDUSB_RELEASE_STORE_PASSWORD, WINDUSB_RELEASE_KEY_ALIAS, and " +
                    "WINDUSB_RELEASE_KEY_PASSWORD values. Debug signing is disabled for release builds.",
            )
        }
    }
}

tasks.configureEach {
    if (name.contains("Release") &&
        (name.startsWith("assemble") || name.startsWith("bundle") || name.startsWith("package"))
    ) {
        dependsOn(verifyReleaseSigning)
    }
}

android {
    namespace = "io.github.windusb"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.windusb"
        minSdk = 28 // lifts the 16 KB USB transfer limit
        targetSdk = 35
        versionCode = 10218
        versionName = "1.2.18"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86") }
    }

    signingConfigs {
        create("production") {
            if (releaseSigningReady) {
                storeFile = file(releaseStoreFilePath!!)
                storePassword = releaseStorePassword!!
                keyAlias = releaseKeyAlias!!
                keyPassword = releaseKeyPassword!!
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = if (releaseSigningReady) signingConfigs.getByName("production") else null
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("rustJniLibs"))
    packaging { jniLibs { useLegacyPackaging = false } }
}

// The Rust core (android/core) -> app/build/rustJniLibs/<abi>/libwindusb.so.
// Set -PrustAbis=arm64-v8a to build a single ABI while developing.
val cargoBuild by tasks.registering(Exec::class) {
    val abis = (findProperty("rustAbis") as String?)?.split(",") ?: emptyList()
    workingDir = rootProject.projectDir
    commandLine(listOf("bash", "native/build-rust.sh", "release") + abis)
    inputs.dir(rootProject.file("core/src"))
    inputs.dir(rootProject.file("core/assets"))
    inputs.file(rootProject.file("core/Cargo.toml"))
    inputs.file(rootProject.file("core/Cargo.lock"))
    inputs.file(rootProject.file("core/build.rs"))
    inputs.file(rootProject.file("native/build-rust.sh"))
    inputs.dir(rootProject.file("../po"))
    inputs.dir(rootProject.file("vendor"))
    outputs.dir(layout.buildDirectory.dir("rustJniLibs"))
}
tasks.named("preBuild") { dependsOn(cargoBuild) }

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.core:core-splashscreen:1.0.1")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")
    testImplementation("junit:junit:4.13.2")
}
