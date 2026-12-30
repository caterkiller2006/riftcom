plugins { id("com.android.application") version "9.5.3" }

android {
    namespace = "org.riftcom.essai"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "org.riftcom.essai"
        minSdk = 26
        targetSdk = 36
        versionCode = 5
        versionName = "android-3"
        ndk { abiFilters += "arm64-v8a" }
    }
}
