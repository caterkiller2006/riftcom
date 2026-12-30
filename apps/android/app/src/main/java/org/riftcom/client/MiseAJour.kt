package org.riftcom.client

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import org.json.JSONObject
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlin.concurrent.thread

private const val SOURCE = "https://github.com/caterkiller2006/riftcom/releases/download/android/"
private const val HEURE = 3600 * 1000L
private const val TAILLE_MAX = 200L * 1024 * 1024

/**
 * Nouvelle version sur GitHub : cherchée à l'ouverture (une fois par heure au plus), téléchargée et installée seulement à la demande.
 * Android refuse lui-même un fichier signé par une autre clé que celle de l'application installée.
 */
object MiseAJour {
    /** « » (rien), « cherche » ou « charge » (téléchargement). */
    @Volatile private var etape = ""
    @Volatile private var pourcent = 0
    /** Appelé à chaque changement, avec un avis à montrer (vide : aucun). */
    @Volatile var change: ((String) -> Unit)? = null

    private fun Context.prefs() = getSharedPreferences("riftcom", Context.MODE_PRIVATE)
    @Suppress("DEPRECATION")
    private fun Context.code() = packageManager.getPackageInfo(packageName, 0).versionCode

    fun etat(c: Context): JSONObject {
        val p = c.prefs()
        val neuve = if (p.getInt("maj_code", 0) > c.code()) p.getString("maj_version", "")!! else ""
        return JSONObject().put("etape", etape).put("pourcent", pourcent).put("version", neuve).put("prevenir", p.getBoolean("maj", true))
    }

    fun prevenir(c: Context, oui: Boolean) = c.prefs().edit().putBoolean("maj", oui).apply()

    /** À chaque ouverture ou retour dans l'application. */
    fun ouverture(c: Context) {
        val p = c.prefs()
        val ecart = System.currentTimeMillis() - p.getLong("maj_le", 0)
        if (p.getBoolean("maj", true) && !c.packageName.endsWith(".essai") && ecart !in 0..HEURE) chercher(c, false)
    }

    /** `demande` : la personne attend une réponse, même s'il n'y a rien de neuf. */
    fun chercher(c: Context, demande: Boolean) = tache("cherche") {
        val avis = try {
            val d = decrire()
            c.prefs().edit().putInt("maj_code", d.getInt("code")).putString("maj_version", d.getString("version"))
                .putLong("maj_le", System.currentTimeMillis()).apply()
            if (d.getInt("code") > c.code()) "" else "Tu as la dernière version."
        } catch (e: Exception) {
            Journal.note("Recherche de mise à jour : ${e.message}")
            "Impossible de chercher une mise à jour : vérifie ta connexion."
        }
        if (demande) avis else ""
    }

    fun installer(c: Context) = tache("charge") {
        val outil = c.packageManager.packageInstaller
        var id = -1
        try {
            val d = decrire()
            val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(c.packageName)
                // La personne vient d'accepter dans Riftcom : Android 12 et plus peut s'en contenter (il reste libre de redemander).
                if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
            id = outil.createSession(p)
            outil.openSession(id).use { s ->
                val somme = MessageDigest.getInstance("SHA-256")
                s.openWrite("riftcom", 0, -1).use { vers ->
                    lire("riftcom-android.apk") { flux, taille ->
                        val bloc = ByteArray(64 * 1024)
                        var lu = 0L
                        while (true) {
                            val n = flux.read(bloc)
                            if (n < 0) break
                            lu += n
                            if (lu > TAILLE_MAX) throw IOException("fichier trop gros")
                            somme.update(bloc, 0, n)
                            vers.write(bloc, 0, n)
                            val fait = if (taille > 0) (lu * 100 / taille).toInt() else 0
                            if (fait != pourcent) { pourcent = fait; change?.invoke("") }
                        }
                    }
                    s.fsync(vers)
                }
                if (somme.digest().joinToString("") { "%02x".format(it) } != d.getString("sha256")) throw IOException("fichier incomplet")
                // Android complète cette réponse : elle doit être modifiable, et ne viser que notre récepteur.
                val drapeaux = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                c.prefs().edit().putBoolean("maj_lancee", true).commit()
                s.commit(PendingIntent.getBroadcast(c, 0, Intent(c, Installation::class.java), drapeaux).intentSender)
            }
            ""
        } catch (e: Exception) {
            Journal.note("Mise à jour : ${e.message}")
            if (id >= 0) runCatching { outil.abandonSession(id) }
            "Téléchargement impossible : réessaie dans un moment."
        }
    }

    /** Android ferme l'application pour la remplacer et ne la rouvre pas : une notification le propose. */
    fun faite(c: Context) {
        if (!c.prefs().getBoolean("maj_lancee", false)) return
        c.prefs().edit().remove("maj_lancee").apply()
        val n = c.getSystemService(NotificationManager::class.java)
        n.createNotificationChannel(NotificationChannel("maj", c.dit(R.string.canal_maj), NotificationManager.IMPORTANCE_DEFAULT))
        val ouvrir = PendingIntent.getActivity(c, 6, Intent(c, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        n.notify(3, Notification.Builder(c, "maj").setSmallIcon(R.drawable.ic_micro).setContentTitle(c.dit(R.string.maj_faite))
            .setContentText(c.dit(R.string.maj_rouvrir)).setAutoCancel(true).setContentIntent(ouvrir).build())
    }

    private fun tache(nom: String, travail: () -> String) {
        synchronized(this) {
            if (etape.isNotEmpty()) return
            etape = nom
            pourcent = 0
        }
        change?.invoke("")
        thread {
            val avis = travail()
            etape = ""
            change?.invoke(avis)
        }
    }

    private fun decrire(): JSONObject {
        var texte = ""
        lire("latest-android.json") { flux, _ ->
            val b = ByteArray(4096)
            var n = 0
            while (n < b.size) { val lu = flux.read(b, n, b.size - n); if (lu < 0) break; n += lu }
            texte = String(b, 0, n)
        }
        return JSONObject(texte)
    }

    private fun lire(nom: String, suite: (InputStream, Long) -> Unit) {
        val h = URL(SOURCE + nom).openConnection() as HttpURLConnection
        try {
            h.connectTimeout = 10_000
            h.readTimeout = 20_000
            h.useCaches = false
            h.setRequestProperty("User-Agent", "Riftcom") // sans cela, Android annonce le modèle du téléphone
            if (h.responseCode != 200) throw IOException("réponse ${h.responseCode}")
            h.inputStream.use { suite(it, h.contentLengthLong) }
        } finally { h.disconnect() }
    }
}

/** Réponse d'Android à une demande d'installation. */
class Installation : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        when (val r = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val demande = i.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
                runCatching { c.startActivity(demande.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> {}
            else -> {
                Journal.note("Installation refusée ($r) : ${i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
                MiseAJour.change?.invoke("Android a refusé l'installation : le détail est dans le journal.")
            }
        }
    }
}

/** L'application vient d'être remplacée par une version plus récente. */
class Remplacee : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) { if (i.action == Intent.ACTION_MY_PACKAGE_REPLACED) MiseAJour.faite(c) }
}
