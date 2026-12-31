plugins { id("com.android.application") version "9.5.3" }

// Seul endroit où la version Android est écrite (lue aussi par le script et l'automate de publication).
val versionAndroid = "0.3.0"

android {
    namespace = "org.riftcom.client"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "org.riftcom.client"
        minSdk = 26
        targetSdk = 36
        versionName = versionAndroid
        // Android ne compare que ce nombre : 0.1.2 donne 102, 1.0.0 donne 10000.
        versionCode = versionAndroid.split(".").map(String::toInt).let { (a, b, c) -> a * 10000 + b * 100 + c }
        manifestPlaceholders["nom"] = "Riftcom"
        ndk { abiFilters += "arm64-v8a" }
    }
    val cle = System.getenv("RIFTCOM_KEYSTORE").orEmpty()
    if (cle.isNotEmpty()) signingConfigs.create("definitive") {
        storeFile = file(cle)
        storePassword = System.getenv("RIFTCOM_KEYSTORE_PASSWORD")
        keyAlias = "riftcom"
        keyPassword = storePassword
    }
    buildTypes {
        // Version d'essai : une application à part, installable à côté de la vraie.
        debug {
            applicationIdSuffix = ".essai"
            manifestPlaceholders["nom"] = "Riftcom essai"
        }
        release { signingConfig = signingConfigs.findByName("definitive") }
    }
}
