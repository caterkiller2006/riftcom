package org.riftcom.client

import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import java.util.Locale

/** Les textes d'Android (notifications, écran verrouillé) dans la langue choisie dans Riftcom ; ceux de la page sont traduits par i18n.js. */
fun Context.dit(id: Int, vararg v: Any): String {
    val choix = getSharedPreferences("riftcom", Context.MODE_PRIVATE).getString("langue", "auto")!!
    // Même règle que i18n.js : une langue de téléphone inconnue donne l'anglais.
    val code = if (choix != "auto") choix else Resources.getSystem().configuration.locales[0].language.takeIf { it in setOf("fr", "en", "es", "it", "de") } ?: "en"
    val c = Configuration(resources.configuration).apply { setLocale(Locale.forLanguageTag(code)) }
    return createConfigurationContext(c).resources.getString(id, *v)
}
