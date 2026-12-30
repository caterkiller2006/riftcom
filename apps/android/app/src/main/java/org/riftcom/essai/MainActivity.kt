package org.riftcom.essai

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.text.InputType
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import org.json.JSONObject
import java.util.Locale
import kotlin.concurrent.thread

/** Écran unique de l'essai : se connecter, puis salons, micro, sortie et mesures. */
class MainActivity : Activity() {
    private val reglages by lazy { getSharedPreferences("essai", MODE_PRIVATE) }
    private val suivi = Minuterie(250) { suivre() }
    private var enCours = false
    private var connecte: Boolean? = null
    private var dessin = ""

    private lateinit var serveur: EditText
    private lateinit var pseudo: EditText
    private lateinit var secret: EditText
    private lateinit var entrer: Button
    private lateinit var etat: android.widget.TextView
    private lateinit var mesures: android.widget.TextView
    private lateinit var salons: LinearLayout
    private lateinit var micro: Button
    private lateinit var casque: Button
    private lateinit var mode: Button
    private lateinit var parler: Button

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        volumeControlStream = AudioManager.STREAM_VOICE_CALL
    }

    override fun onStart() { super.onStart(); suivi.demarrer() }
    override fun onStop() { suivi.arreter(); if (VoixService.actif != null) Moteur.maintenir(false); super.onStop() }

    private fun suivre() {
        val la = VoixService.actif != null
        if (la != connecte) {
            connecte = la
            dessin = ""
            if (la) ecranSalons() else ecranConnexion()
            enCours = false
        }
        VoixService.fin?.let {
            VoixService.fin = null
            enCours = false
            if (!la) entrer.text = "Se connecter"
            alerte("Connexion terminée", it)
        }
        if (la) Moteur.lireEtat()?.let(::afficher)
    }

    // --- Connexion ---

    private fun champ(nom: String, valeur: String, type: Int) = EditText(this).apply {
        hint = nom; setText(valeur); inputType = type; textSize = 16f; setTextColor(CLAIR); setHintTextColor(GRIS); isSingleLine = true
        layoutParams = LinearLayout.LayoutParams(-1, dp(52)).apply { topMargin = dp(8) }
    }

    private fun ecranConnexion() {
        val col = colonne(this, 20)
        col.addView(texte(this, "Riftcom · essai", 24f, Color.WHITE))
        col.addView(texte(this, "Version d'essai du son et de l'écran verrouillé.", 14f, GRIS))
        val web = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        serveur = champ("Adresse du serveur", reglages.getString("serveur", "")!!, web)
        pseudo = champ("Pseudo", reglages.getString("pseudo", "")!!, InputType.TYPE_CLASS_TEXT)
        secret = champ("Mot de passe (non enregistré)", "", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD)
        entrer = bouton(this, "Se connecter", BLEU) { demander() }
        listOf(serveur, pseudo, secret, entrer, bouton(this, "Journal de l'essai") { journal() }).forEach(col::addView)
        poser(ScrollView(this).apply { addView(col) })
    }

    private fun poser(v: View) { setContentView(v); marges(v); v.requestApplyInsets() }

    private fun demander() {
        val manque = buildList {
            add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        }.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (manque.isEmpty()) connecter("") else requestPermissions(manque.toTypedArray(), 1)
    }

    override fun onRequestPermissionsResult(code: Int, p: Array<out String>, r: IntArray) {
        super.onRequestPermissionsResult(code, p, r)
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) connecter("")
        else if (r.isNotEmpty()) alerte("Micro refusé", "Sans le micro, l'essai n'a pas d'intérêt. Tu peux l'autoriser dans les réglages d'Android, à la page de Riftcom essai.")
    }

    private fun connecter(empreinte: String) {
        if (enCours || connecte == true) return
        val (s, n, m) = listOf(serveur, pseudo, secret).map { it.text.toString() }
        if (s.isBlank() || n.isBlank()) return alerte("Il manque quelque chose", "Indique l'adresse du serveur et un pseudo.")
        reglages.edit().putString("serveur", s).putString("pseudo", n).apply()
        enCours = true
        entrer.text = "Connexion…"
        val dossier = filesDir.path
        thread {
            Moteur.fermeture?.join()
            val r = JSONObject(Moteur.connecter(dossier, s, n, m, empreinte))
            runOnUiThread { reponse(r) }
        }
    }

    private fun reponse(r: JSONObject) {
        if (r.getString("result") == "ok") {
            // Android n'autorise le micro en arrière-plan que si le service démarre pendant que l'écran est visible.
            val lance = !isDestroyed && runCatching { startForegroundService(Intent(this, VoixService::class.java)) }.isSuccess
            if (!lance) {
                enCours = false
                entrer.text = "Se connecter"
                thread { Moteur.quitter() }
            }
            return
        }
        enCours = false
        if (isDestroyed) return
        entrer.text = "Se connecter"
        val e = r.optString("fingerprint")
        when (r.getString("result")) {
            "unknown" -> AlertDialog.Builder(this).setTitle("Première connexion")
                .setMessage("Compare cette empreinte avec celle donnée par l'administrateur du serveur :\n\n$e")
                .setPositiveButton("C'est la même") { _, _ -> connecter(e) }.setNegativeButton("Annuler", null).show()
            "changed" -> alerte("L'identité du serveur a changé",
                "Empreinte mémorisée :\n${r.getString("expected")}\n\nEmpreinte présentée :\n$e\n\nQuelqu'un se fait peut-être passer pour lui : cette version d'essai refuse la connexion.")
            else -> alerte("Connexion impossible", r.getString("message"))
        }
    }

    // --- Une fois connecté ---

    private fun ecranSalons() {
        val col = colonne(this, 12)
        etat = texte(this, "", 18f, Color.WHITE)
        mesures = texte(this, "", 13f, GRIS)
        salons = colonne(this)
        micro = bouton(this, "") { Moteur.lireEtat()?.let { VoixService.actif?.basculerMicro(it.getBoolean("muted") || it.getBoolean("deafened")) } }
        casque = bouton(this, "") { Moteur.lireEtat()?.let { Moteur.couperCasque(!it.getBoolean("deafened")) } }
        mode = bouton(this, "") { Moteur.lireEtat()?.let { Moteur.modeMaintenir(!it.getBoolean("ptt")) } }
        parler = bouton(this, "Maintenir pour parler", BLEU) {}
        parler.minHeight = dp(76)
        maintenirPourParler(parler) { tenu -> parler.background = fond(this, if (tenu) VERT else BLEU); parler.text = if (tenu) "Tu parles" else "Maintenir pour parler" }
        col.addView(etat)
        col.addView(mesures)
        col.addView(ScrollView(this).apply { addView(salons) }, LinearLayout.LayoutParams(-1, 0, 1f))
        col.addView(parler)
        col.addView(rangee(micro, casque))
        col.addView(rangee(mode, bouton(this, "Sortie du son") { sorties() }))
        col.addView(rangee(bouton(this, "Journal") { journal() }, bouton(this, "Quitter", ROUGE) {
            startService(Intent(this, VoixService::class.java).setAction(VoixService.QUITTER))
        }))
        col.addView(bouton(this, "Aide pour l'écran verrouillé") { aideVerrouillage() })
        poser(col)
    }

    private fun aideVerrouillage() {
        AlertDialog.Builder(this).setTitle("Écran verrouillé").setMessage(
            "Rien ne s'affiche ? Ouvre « Notifications » et autorise Riftcom sur l'écran verrouillé.\n\n" +
                "Le grand bouton demande de déverrouiller ? Sur Xiaomi et Redmi, ouvre « Application », puis « Autres autorisations », " +
                "et autorise l'affichage sur l'écran de verrouillage. Les noms changent un peu selon les marques.")
            .setPositiveButton("Notifications") { _, _ ->
                startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
            }
            .setNeutralButton("Application") { _, _ ->
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
            }.setNegativeButton("Fermer", null).show()
    }

    private fun rangee(vararg b: Button) = LinearLayout(this).apply {
        b.forEachIndexed { i, v ->
            addView(v, LinearLayout.LayoutParams(0, -2, 1f).apply { topMargin = dp(8); if (i > 0) leftMargin = dp(8) })
        }
    }

    private fun afficher(e: JSONObject) {
        val coupe = e.getBoolean("muted") || e.getBoolean("deafened")
        val (nom, _) = e.salonActuel()
        etat.text = if (e.getString("status") == "online") nom else "Reconnexion… ${e.getString("detail")}"
        val niveau = "▮".repeat((e.getDouble("level") * 60).toInt().coerceIn(0, 12)).padEnd(12, '▯')
        mesures.text = String.format(Locale.FRANCE, "%d ms · pertes %.1f %% · reconnexions %d\nMicro %s%s", e.getInt("rtt"),
            e.getDouble("loss"), e.getInt("reconnections"), niveau, if (e.getBoolean("talking")) "  on t'entend" else "")
        micro.text = if (coupe) "Micro coupé" else "Micro actif"
        micro.background = fond(this, if (coupe) ROUGE else VERT)
        casque.text = if (e.getBoolean("deafened")) "Casque coupé" else "Casque actif"
        casque.background = fond(this, if (e.getBoolean("deafened")) ROUGE else SURFACE)
        mode.text = if (e.getBoolean("ptt")) "Mode : maintenir" else "Mode : voix"
        parler.visibility = if (e.getBoolean("ptt") && !coupe) View.VISIBLE else View.GONE

        // La liste n'est refaite que si elle change : sinon un appui pourrait tomber sur une ligne remplacée.
        val liste = e.getJSONArray("channels")
        val cle = "${e.getInt("channel")}$liste"
        if (cle == dessin) return
        dessin = cle
        salons.removeAllViews()
        for (i in 0 until liste.length()) {
            val s = liste.getJSONObject(i)
            val ici = s.getInt("id") == e.getInt("channel")
            val gens = s.getJSONArray("users")
            salons.addView(texte(this, s.getString("name"), 16f, if (ici) Color.rgb(56, 189, 248) else CLAIR).apply {
                setPadding(dp(8 + 16 * s.getInt("depth")), dp(10), dp(8), dp(10))
                setOnClickListener { if (!ici) rejoindre(s) }
            })
            for (j in 0 until gens.length()) {
                val g = gens.getJSONObject(j)
                salons.addView(texte(this, (if (g.getBoolean("speaking")) "●  " else "○  ") + g.getString("nick"), 15f,
                    if (g.getBoolean("speaking")) Color.rgb(52, 211, 153) else GRIS).apply { setPadding(dp(24 + 16 * s.getInt("depth")), dp(4), dp(8), dp(4)) })
            }
        }
    }

    private fun rejoindre(s: JSONObject) {
        val mdp = champ("Mot de passe du salon, s'il en a un", "", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD)
        val boite = colonne(this, 20).apply { addView(mdp) }
        AlertDialog.Builder(this).setTitle("Rejoindre « ${s.getString("name")} » ?").setView(boite)
            .setPositiveButton("Rejoindre") { _, _ -> Moteur.salon(s.getInt("id"), mdp.text.toString()) }.setNegativeButton("Annuler", null).show()
    }

    private fun sorties() {
        val v = VoixService.actif ?: return
        val l = v.sorties()
        AlertDialog.Builder(this).setTitle("Écouter sur").setItems(l.map(v::nom).toTypedArray()) { _, i -> v.choisir(l[i]) }.show()
    }

    private fun journal() {
        val t = Journal.tout().ifEmpty { "Rien pour le moment." }
        AlertDialog.Builder(this).setTitle("Journal de l'essai").setMessage(t).setPositiveButton("Fermer", null)
            .setNeutralButton("Copier") { _, _ -> getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Riftcom", t)) }.show()
    }

    private fun alerte(titre: String, t: String) { AlertDialog.Builder(this).setTitle(titre).setMessage(t).setPositiveButton("OK", null).show() }
}
