plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// Release builds need the app's client identities and request-signing configuration.
val ymVariables = listOf(
    "LUNAVO_YM_CLIENT_ID", "LUNAVO_YM_CLIENT_SECRET", "LUNAVO_YM_CLIENT",
    "LUNAVO_YM_SIGN_CLIENT", "LUNAVO_YM_SIGN_KEY", "LUNAVO_YM_LYRICS_SIGN_KEY",
)
val ymValues = ymVariables.associateWith { providers.environmentVariable(it).orNull.orEmpty() }
val missingYmVariables = ymValues.filterValues { it.isBlank() || it.any(Char::isISOControl) }.keys.toList()

fun javaLiteral(value: String): String = buildString {
    append('"')
    value.forEach { ch ->
        if (ch == '\\' || ch == '"') append('\\')
        append(ch)
    }
    append('"')
}

android {
    namespace = "app.lunavo.android"
    compileSdk = 37

    defaultConfig {
        applicationId = "app.lunavo.android"
        minSdk = 33
        targetSdk = 36
        versionCode = 29
        versionName = "0.4.6"
        ymValues.forEach { (name, value) ->
            // Invalid or absent debug configuration stays empty; never substitute production values.
            buildConfigField("String", name, javaLiteral(if (missingYmVariables.isEmpty()) value else ""))
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        buildConfig = true
        compose = true
    }

}

val validateReleaseYandexConfig = tasks.register("validateReleaseYandexConfig") {
    group = "verification"
    doLast {
        if (missingYmVariables.isNotEmpty())
            throw GradleException("Missing or invalid Android API build configuration: " + missingYmVariables.joinToString())
    }
}
tasks.configureEach {
    if (name == "preReleaseBuild" || name == "generateReleaseBuildConfig") dependsOn(validateReleaseYandexConfig)
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.animation)
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.session)
    implementation(libs.media3.datasource.okhttp)
    implementation(libs.coroutines.android)
    implementation(libs.coroutines.guava)
    implementation(libs.serialization.json)
    implementation(libs.okhttp)
    implementation(libs.coil.compose)
    implementation(libs.coil.okhttp)
    implementation(libs.material.color.utilities)

    testImplementation(libs.junit)
}
