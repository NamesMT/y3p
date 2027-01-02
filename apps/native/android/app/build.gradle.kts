import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.api.artifacts.result.ResolvedComponentResult
import org.gradle.api.artifacts.result.ResolvedDependencyResult

plugins {
    id("com.android.application")
    id("kotlin-parcelize")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "app.y3p"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "app.y3p"
        // Install a test build beside the previous trial, with its own data.
        val trial = providers.gradleProperty("y3pTrial").orNull == "true"
        if (trial) applicationIdSuffix = ".trial"
        manifestPlaceholders["appLabel"] = if (trial) "y3p Trial" else "y3p"
        minSdk = 29
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    buildTypes {
        release {
            // Only to try it out. What is released is signed elsewhere.
            signingConfig = signingConfigs.getByName("debug")
            proguardFiles("proguard-rules.pro")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

dependencies {
    implementation("androidx.credentials:credentials:1.6.0")
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    testImplementation(kotlin("test-junit"))
}

// The Rust library, for the processors that Flutter builds for. Cargo knows what is up to date.
val rustLibraries = layout.buildDirectory.dir("rust")
// Use the same targets for the packaged libraries and their notices.
val rustTargets = (findProperty("target-platform") as String? ?: "android-arm64").split(",").map {
    when (it) {
        "android-arm64" -> "aarch64-linux-android"
        "android-arm" -> "armv7-linux-androideabi"
        "android-x64" -> "x86_64-linux-android"
        else -> error("Unsupported Android target: $it")
    }
}
val rust = tasks.register<Exec>("rust") {
    val out = rustLibraries.get().asFile
    workingDir = rootDir.resolve("../../..")
    environment("ANDROID_NDK_HOME", android.ndkDirectory.path)
    commandLine(
        listOf("cargo", "ndk", "--platform", "29", "--output-dir", out.path) +
            rustTargets.flatMap { listOf("--target", it) } +
            listOf("build", "--profile", "app", "--package", "y3p-ffi", "--package", "y3p-reader", "--lib", "--locked"),
    )
    doFirst { out.deleteRecursively() }
}
android.sourceSets["main"].jniLibs.srcDir(rustLibraries.get().asFile)
tasks.named("preBuild") { dependsOn(rust) }

// The words, for Dart and for Android. Their sheets are in `locals/locales`, which pnpm builds.
val texts = layout.buildDirectory.dir("texts")
val writeTexts = tasks.register<Exec>("texts") {
    commandLine("node", rootDir.resolve("../scripts/texts.mjs").path, texts.get().asFile.path)
}
android.sourceSets["main"].res.srcDir(texts.get().asFile)
tasks.named("preBuild") { dependsOn(writeTexts) }

// The notices of what others made.
val writeLicenses = tasks.register<Exec>("licenses") {
    val libraries = configurations.named("releaseRuntimeClasspath").flatMap { it.incoming.resolutionResult.rootComponent }.map { root ->
        val found = mutableSetOf<ResolvedComponentResult>()
        fun add(one: ResolvedComponentResult) {
            if (found.add(one)) one.dependencies.filterIsInstance<ResolvedDependencyResult>().forEach { add(it.selected) }
        }
        add(root)
        found.map { it.id }.filterIsInstance<ModuleComponentIdentifier>().map { it.displayName }
    }
    commandLine("node", rootDir.resolve("scripts/licenses.mjs").path, rustTargets.joinToString(","))
    argumentProviders.add { libraries.get() }
}
// Flutter packs its part before.
tasks.matching { it.name.startsWith("compileFlutterBuild") }.configureEach { dependsOn(writeTexts, writeLicenses) }
