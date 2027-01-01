package org.riftcom.client

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothStatusCodes
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.MediaStore
import android.provider.Settings
import android.util.Base64
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsetsController
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import org.json.JSONArray
import org.json.JSONObject
import kotlin.concurrent.thread

const val CONVERSATION = "conversation"
private const val CHOIX_AVATAR = 7
private const val CHOIX_SON = 8
private const val PAGE = "https://riftcom.invalid/"

/** L'écran de l'application : une page embarquée (assets/ui) qui ne parle qu'à `Pont`. */
class MainActivity : Activity() {
    private lateinit var page: WebView
    private lateinit var cadre: FrameLayout
    private lateinit var serveurs: Serveurs
    @Volatile private var enCours = false
    private var enAttente: JSONObject? = null
    private var prete = false
    private var visible = false
    private var aOuvrir: String? = null
    /** Image choisie, en attente de cadrage dans la page. */
    @Volatile private var aCadrer: String? = null
    /** Son choisi et décodé, en attente de réglage dans la page. */
    @Volatile private var sonLu: JSONObject? = null

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        serveurs = Serveurs(this)
        if (VoixService.actif == null) VoixService.fidele = serveurs.fidele
        volumeControlStream = VoixService.volume
        VoixService.voieChange = { volumeControlStream = VoixService.volume }
        page = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            settings.textZoom = (resources.configuration.fontScale * 100).toInt().coerceIn(85, 130)
            addJavascriptInterface(Pont(), "Pont")
            webViewClient = Embarque()
            loadUrl(PAGE + "index.html")
        }
        cadre = FrameLayout(this).apply { addView(page) }
        setContentView(cadre)
        habiller()
        marges(cadre)
        aOuvrir = intent.getStringExtra(CONVERSATION)
        MiseAJour.change = { avis -> runOnUiThread { js("majChange(${JSONObject.quote(avis)})") } }
    }

    private fun clair() = when (serveurs.theme) {
        "clair" -> true
        "auto" -> resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK != Configuration.UI_MODE_NIGHT_YES
        else -> false
    }

    /** Couleurs autour de la page : barre d'état, barre de navigation et fond pendant le chargement. */
    @Suppress("DEPRECATION")
    private fun habiller() {
        val clair = clair()
        val surface = if (clair) Color.WHITE else Color.rgb(22, 25, 34)
        cadre.setBackgroundColor(surface)
        page.setBackgroundColor(if (clair) Color.rgb(244, 246, 250) else Color.rgb(15, 17, 23))
        if (Build.VERSION.SDK_INT < 35) {
            window.statusBarColor = surface
            window.navigationBarColor = surface
        }
        val noires = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        if (Build.VERSION.SDK_INT >= 30) {
            val barres = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (clair) barres else 0, barres)
        } else window.decorView.systemUiVisibility = if (clair) noires else 0
    }

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        habiller()
        js("apparence()")
    }

    @Deprecated("Suffisant ici : pas de dépendance à ajouter")
    override fun onActivityResult(code: Int, resultat: Int, d: Intent?) {
        super.onActivityResult(code, resultat, d)
        val uri = d?.data ?: return
        if (resultat != RESULT_OK) return
        if (code == CHOIX_SON) {
            js("sonEnLecture()")
            thread { sonLu = lireSon(applicationContext, uri); runOnUiThread { proposerSon() } }
        }
        if (code != CHOIX_AVATAR) return
        thread {
            aCadrer = lireImage(contentResolver, uri)
            runOnUiThread { if (aCadrer == null) js("avatarChange('Image illisible.')") else proposerCadrage() }
        }
    }

    /** Si Android a fermé l'écran pendant le choix de l'image, le cadrage attend que la page soit revenue. */
    private fun proposerCadrage() { if (prete && aCadrer != null) js("avatarChoisi()") }
    private fun proposerSon() { if (prete) sonLu?.let { sonLu = null; js("sonChoisi($it)") } }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        aOuvrir = i.getStringExtra(CONVERSATION)
        ouvrirConversation()
    }

    /** Conversation demandée depuis une notification : seulement quand la page est là pour la montrer. */
    private fun ouvrirConversation() {
        val cle = aOuvrir ?: return
        if (!prete || !visible) return
        aOuvrir = null
        js("ouvrirConversation(${JSONObject.quote(cle)})")
    }

    /** Ne sert que les fichiers de l'application : aucune requête ne peut sortir de la page. */
    private inner class Embarque : WebViewClient() {
        private val types = mapOf("html" to "text/html", "css" to "text/css", "js" to "text/javascript")
        override fun shouldInterceptRequest(v: WebView, r: WebResourceRequest): WebResourceResponse {
            val url = r.url.toString()
            val nom = url.removePrefix(PAGE)
            val type = types[nom.substringAfterLast('.')]
            val flux = if (url.startsWith(PAGE) && '/' !in nom && type != null) runCatching { assets.open("ui/$nom") }.getOrNull() else null
            return if (flux != null) WebResourceResponse(type, "utf-8", flux)
            else WebResourceResponse("text/plain", "utf-8", 404, "Absent", emptyMap(), "".byteInputStream())
        }
        override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest) = true
        override fun onPageFinished(v: WebView, url: String) { prete = true; if (visible) js("visible(true)"); ouvrirConversation(); proposerCadrage(); proposerSon() }
        // Android peut fermer le moteur d'affichage pour libérer de la mémoire : la voix continue, on refait seulement l'écran.
        override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean { prete = false; recreate(); return true }
    }

    /** Le téléphone gère-t-il Bluetooth LE Audio ? « oui », « non », ou vide si le Bluetooth est coupé : Android ne répond pas. */
    private fun leAudio(): String {
        if (Build.VERSION.SDK_INT < 33) return "non"
        val b = getSystemService(BluetoothManager::class.java)?.adapter ?: return "non"
        return when (runCatching { b.isLeAudioSupported }.getOrNull()) {
            BluetoothStatusCodes.FEATURE_SUPPORTED -> "oui"
            BluetoothStatusCodes.FEATURE_NOT_SUPPORTED -> "non"
            else -> ""
        }
    }

    private fun js(code: String) { if (prete) page.evaluateJavascript(code, null) }

    override fun onStart() { super.onStart(); visible = true; VoixService.ecranVisible = true; js("visible(true)"); ouvrirConversation(); MiseAJour.ouverture(applicationContext) }
    override fun onStop() {
        visible = false
        VoixService.ecranVisible = false
        js("visible(false)")
        if (VoixService.actif != null) { Moteur.maintenir(false); Moteur.regarder("") }
        super.onStop()
    }
    override fun onDestroy() { prete = false; if (isFinishing) MiseAJour.change = null; page.destroy(); super.onDestroy() }

    @Deprecated("Remplacé par OnBackInvokedCallback, absent des anciens Android")
    override fun onBackPressed() {
        if (!prete) return moveTaskToBack(true).let {}
        page.evaluateJavascript("retour()") { if (it != "true") moveTaskToBack(true) }
    }

    // --- Connexion ---

    private fun demander(d: JSONObject) {
        val manque = buildList {
            add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        }.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        // Les notifications refusées n'empêchent pas de parler : on ne les redemande pas à chaque connexion.
        if (Manifest.permission.RECORD_AUDIO !in manque) return connecter(d)
        enAttente = d
        requestPermissions(manque.toTypedArray(), 1)
    }

    override fun onRequestPermissionsResult(code: Int, p: Array<out String>, r: IntArray) {
        super.onRequestPermissionsResult(code, p, r)
        val d = enAttente ?: return
        enAttente = null
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) connecter(d)
        else repondre(erreur("Riftcom a besoin du micro. Autorise-le dans les réglages d'Android, à la page de l'application."))
    }

    private fun erreur(m: String) = JSONObject().put("result", "error").put("message", m)
    private fun repondre(r: JSONObject) = runOnUiThread { js("reponse($r)") }

    private fun connecter(d: JSONObject) {
        if (enCours) return
        enCours = true
        val dossier = filesDir.path
        val actuel = VoixService.actif
        if (actuel != null) stopService(Intent(this, VoixService::class.java))
        thread {
            // Une seule connexion à la fois : l'ancienne doit être fermée, sinon elle fermerait la nouvelle.
            val limite = SystemClock.elapsedRealtime() + 5000
            while (VoixService.actif != null && SystemClock.elapsedRealtime() < limite) Thread.sleep(20)
            Moteur.fermeture?.join()
            var id = d.optString("id")
            if (d.has("adresse")) id = serveurs.enregistrer(id, d.getString("adresse").trim(), d.getString("pseudo").trim())
            val s = serveurs.trouver(id)
            if (s == null) {
                enCours = false
                return@thread repondre(erreur("Ce serveur n'est plus enregistré."))
            }
            val saisi = d.optString("motDePasse")
            val motDePasse = saisi.ifEmpty { serveurs.motDePasse(id) }
            val r = JSONObject(Moteur.connecter(dossier, s.getString("adresse"), s.getString("pseudo"), motDePasse, d.optString("empreinte"), d.optString("mot")))
            r.put("id", id)
            val ok = r.getString("result") == "ok"
            if (ok) {
                if (d.has("retenir") && !d.getBoolean("retenir")) serveurs.retenir(id, null)
                else if (saisi.isNotEmpty()) serveurs.retenir(id, saisi)
                Moteur.modeMaintenir(serveurs.maintenir)
                Moteur.reductionBruit(serveurs.bruit)
            }
            runOnUiThread {
                // Android n'autorise le micro en arrière-plan que si le service démarre pendant que l'écran est visible.
                val lance = ok && !isDestroyed && runCatching { startForegroundService(Intent(this, VoixService::class.java)) }.isSuccess
                enCours = false
                if (ok && !lance) {
                    thread { Moteur.quitter() }
                    repondre(erreur("Android n'a pas laissé Riftcom démarrer. Garde l'application à l'écran pendant la connexion."))
                } else if (!ok) repondre(r)
                // Réussi : la page le voit d'elle-même dès que le service tourne.
            }
        }
    }

    // --- Ce que la page peut demander (appelé hors du fil de l'écran) ---

    @Suppress("unused")
    inner class Pont {
        @JavascriptInterface fun etat(): String {
            val fin = VoixService.fin
            if (fin != null) VoixService.fin = null
            val e = if (VoixService.actif != null) Moteur.lireEtat() else null
            if (e != null && e.getString("name").isNotEmpty()) serveurs.nommer(e.getString("server"), e.getString("name"), e.getString("icon"))
            return JSONObject().put("moteur", e ?: JSONObject.NULL).put("fin", fin ?: JSONObject.NULL).toString()
        }
        @JavascriptInterface fun serveurs() = this@MainActivity.serveurs.publics()
        @JavascriptInterface fun connecter(json: String) { val d = JSONObject(json); runOnUiThread { demander(d) } }
        @JavascriptInterface fun supprimer(id: String) = this@MainActivity.serveurs.supprimer(id)
        @JavascriptInterface fun quitter() { stopService(Intent(this@MainActivity, VoixService::class.java)) }
        @JavascriptInterface fun salon(id: Int, motDePasse: String) = Moteur.salon(id, motDePasse)
        @JavascriptInterface fun micro() {
            Moteur.lireEtat()?.let { VoixService.actif?.basculerMicro(it.getBoolean("muted") || it.getBoolean("deafened")) }
        }
        @JavascriptInterface fun casque() { Moteur.lireEtat()?.let { Moteur.couperCasque(!it.getBoolean("deafened")) } }
        @JavascriptInterface fun maintenir(oui: Boolean) {
            Moteur.maintenir(oui)
            if (oui) runOnUiThread { page.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY) }
        }
        @JavascriptInterface fun destinataires(json: String) = Moteur.destinataires(json)
        @JavascriptInterface fun fermerChuchotement() = Moteur.fermerChuchotement()
        @JavascriptInterface fun chuchoter(numero: Int) {
            Moteur.chuchoter(numero)
            if (numero != 0) runOnUiThread { page.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY) }
        }
        @JavascriptInterface fun ecrire(ou: String, message: String) = Moteur.ecrire(ou, message)
        @JavascriptInterface fun messages(ou: String) = Moteur.messages(ou)
        @JavascriptInterface fun regarder(ou: String) = Moteur.regarder(ou)
        @JavascriptInterface fun oublier(ou: String) = Moteur.oublier(ou)
        @JavascriptInterface fun accueilVu() = Moteur.accueilVu()
        @JavascriptInterface fun image(empreinte: String) = Moteur.image(filesDir.path, empreinte)
        @JavascriptInterface fun monAvatar() = Moteur.monAvatar(filesDir.path)
        @JavascriptInterface fun imageChoisie() = aCadrer.orEmpty().also { aCadrer = null }
        @JavascriptInterface fun garderAvatar(base64: String) = Moteur.changerAvatar(filesDir.path, Base64.decode(base64, Base64.DEFAULT))
        @JavascriptInterface fun retirerAvatar() { Moteur.changerAvatar(filesDir.path, ByteArray(0)) }
        @Suppress("DEPRECATION")
        @JavascriptInterface fun choisirAvatar() = runOnUiThread {
            // Le sélecteur d'Android ne donne accès qu'à l'image choisie : aucune autorisation sur la galerie.
            val i = if (Build.VERSION.SDK_INT >= 33) Intent(MediaStore.ACTION_PICK_IMAGES) else Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE)
            if (runCatching { startActivityForResult(i.setType("image/*"), CHOIX_AVATAR) }.isFailure) js("avatarChange('Image illisible.')")
        }
        @JavascriptInterface fun sons() = Moteur.sons(filesDir.path)
        @JavascriptInterface fun garderSons(json: String) = Moteur.garderSons(filesDir.path, json)
        @JavascriptInterface fun jouerSon(id: Int, pourMoi: Boolean) = Moteur.jouerSon(id, pourMoi)
        @JavascriptInterface fun arreterSon() = Moteur.arreterSon()
        @Suppress("DEPRECATION")
        @JavascriptInterface fun choisirSon() = runOnUiThread {
            // Comme pour l'avatar : accès au seul fichier choisi. Certains téléphones rangent les .ogg hors de « audio ».
            // Le sélecteur d'Android d'abord : des lecteurs de musique se proposent aussi, mais sans donner accès au fichier.
            val ouvert = listOf(Intent.ACTION_OPEN_DOCUMENT, Intent.ACTION_GET_CONTENT).any {
                val i = Intent(it).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("audio/*", "application/ogg"))
                runCatching { startActivityForResult(i, CHOIX_SON) }.isSuccess
            }
            if (!ouvert) js("sonChoisi({error:'Son illisible.'})")
        }
        @JavascriptInterface fun choisirTheme(t: String) { this@MainActivity.serveurs.theme = t; runOnUiThread { habiller() } }
        @JavascriptInterface fun choisirLangue(l: String) { this@MainActivity.serveurs.langue = l }
        @JavascriptInterface fun montrerBanniere(oui: Boolean) { this@MainActivity.serveurs.banniere = oui }
        @JavascriptInterface fun ouvrirLien(url: String) = runOnUiThread {
            val u = Uri.parse(url)
            if (u.scheme == "https" || u.scheme == "http") runCatching { startActivity(Intent(Intent.ACTION_VIEW, u).addCategory(Intent.CATEGORY_BROWSABLE)) }
        }
        @JavascriptInterface fun volume(id: Int, pourcent: Int) = Moteur.volume(id, pourcent)
        @JavascriptInterface fun couperPersonne(id: Int, oui: Boolean) = Moteur.couperPersonne(id, oui)
        @JavascriptInterface fun reglages(): String = JSONObject().put("maintenir", this@MainActivity.serveurs.maintenir)
            .put("bruit", this@MainActivity.serveurs.bruit).put("theme", this@MainActivity.serveurs.theme).put("clair", clair())
            .put("langue", this@MainActivity.serveurs.langue).put("banniere", this@MainActivity.serveurs.banniere)
            .put("fidele", this@MainActivity.serveurs.fidele).put("leAudio", leAudio()).put("version", packageManager.getPackageInfo(packageName, 0).versionName).toString()
        @JavascriptInterface fun modeMaintenir(oui: Boolean) { this@MainActivity.serveurs.maintenir = oui; Moteur.modeMaintenir(oui) }
        @JavascriptInterface fun reductionBruit(oui: Boolean) { this@MainActivity.serveurs.bruit = oui; Moteur.reductionBruit(oui) }
        @JavascriptInterface fun sonFidele(oui: Boolean) {
            this@MainActivity.serveurs.fidele = oui
            runOnUiThread {
                VoixService.actif?.changerFidelite(oui) ?: run { VoixService.fidele = oui }
            }
        }
        @JavascriptInterface fun sorties(): String {
            val v = VoixService.actif ?: return "[]"
            return JSONArray(v.sorties().map {
                JSONObject().put("id", it.id).put("nom", v.nom(it)).put("choisie", it.id == v.sortieChoisie).put("genre", when (it.type) {
                    AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "haut"
                    AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "ecouteur"
                    AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET -> "filaire"
                    else -> "sansfil"
                })
            }).toString()
        }
        @JavascriptInterface fun choisirSortie(id: Int) {
            runOnUiThread { VoixService.actif?.let { v -> v.sorties().firstOrNull { it.id == id }?.let(v::choisir) } }
        }
        @JavascriptInterface fun maj() = MiseAJour.etat(applicationContext).toString()
        @JavascriptInterface fun chercherMaj() = MiseAJour.chercher(applicationContext, true)
        @JavascriptInterface fun installerMaj() = MiseAJour.installer(applicationContext)
        @JavascriptInterface fun prevenirMaj(oui: Boolean) = MiseAJour.prevenir(applicationContext, oui)
        @JavascriptInterface fun journal() = Journal.tout()
        @JavascriptInterface fun copierJournal() {
            runOnUiThread { getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Riftcom", Journal.tout())) }
        }
        @JavascriptInterface fun ouvrirReglages(quoi: String) = runOnUiThread {
            startActivity(if (quoi == "notifications") Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
                else Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
    }
}
