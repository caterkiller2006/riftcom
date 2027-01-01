package org.riftcom.client

import android.content.Context
import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Le moteur Rust (crates/mobile). Les noms doivent rester ceux de `jni_api.rs`. */
object Moteur {
    init { System.loadLibrary("riftcom_mobile") }

    /** Bloquant : jamais sur le fil de l'écran. */
    @JvmStatic external fun connecter(dossier: String, serveur: String, pseudo: String, motDePasse: String, empreinte: String, mot: String): String
    /** Bloquant aussi (ferme proprement la connexion). */
    @JvmStatic external fun quitter()
    @JvmStatic external fun etat(): String
    @JvmStatic external fun micro(pcm: ShortArray, n: Int)
    @JvmStatic external fun lire(pcm: ShortArray)
    @JvmStatic external fun salon(id: Int, motDePasse: String)
    @JvmStatic external fun reseauChange()
    @JvmStatic external fun couperMicro(oui: Boolean)
    @JvmStatic external fun couperCasque(oui: Boolean)
    @JvmStatic external fun modeMaintenir(oui: Boolean)
    @JvmStatic external fun maintenir(oui: Boolean)
    /** Tableau JSON : « p:personne », « c:salon », « r:rôle ». */
    @JvmStatic external fun destinataires(json: String)
    @JvmStatic external fun fermerChuchotement()
    /** `numero` : `whisper.slot` de l'état ; 0 quand le doigt se lève. */
    @JvmStatic external fun chuchoter(numero: Int)
    @JvmStatic external fun volume(personne: Int, pourcent: Int)
    @JvmStatic external fun couperPersonne(personne: Int, oui: Boolean)
    /** `ou` : « salon » ou l'identifiant d'une personne. Renvoie la raison d'un refus, vide si le message est parti. */
    @JvmStatic external fun ecrire(ou: String, message: String): String
    @JvmStatic external fun messages(ou: String): String
    @JvmStatic external fun regarder(ou: String)
    @JvmStatic external fun oublier(ou: String)
    @JvmStatic external fun accueilVu()
    @JvmStatic external fun image(dossier: String, empreinte: String): String
    @JvmStatic external fun monAvatar(dossier: String): String
    /** Tableau vide : retire l'avatar. Renvoie la raison d'un refus. */
    @JvmStatic external fun changerAvatar(dossier: String, image: ByteArray): String
    @JvmStatic external fun reductionBruit(oui: Boolean)
    /** Soundboard : la liste des sons, en JSON. */
    @JvmStatic external fun sons(dossier: String): String
    @JvmStatic external fun garderSons(dossier: String, json: String): String
    /** `pcm` : fichier 16 bits mono. Renvoie `{sound, seconds}` ou `{error}`. */
    @JvmStatic external fun ajouterSon(dossier: String, pcm: String, frequence: Int): String
    /** Renvoie la raison d'un refus, vide si le son est parti. */
    @JvmStatic external fun jouerSon(id: Int, pourMoi: Boolean): String
    @JvmStatic external fun arreterSon()

    /** Fermeture en cours : à attendre avant de se reconnecter, sinon elle fermerait la nouvelle connexion. */
    @Volatile var fermeture: Thread? = null

    fun lireEtat(): JSONObject? = etat().takeIf { it.isNotEmpty() }?.let(::JSONObject)
}

/** Ce qui s'est passé pendant l'essai (en mémoire seulement) : aucun message, mot de passe ni adresse. */
object Journal {
    private val lignes = ArrayDeque<String>()
    @Synchronized fun note(texte: String) {
        lignes.addLast(SimpleDateFormat("HH:mm:ss", Locale.FRANCE).format(Date()) + "  " + texte)
        if (lignes.size > 300) lignes.removeFirst()
    }
    @Synchronized fun tout() = lignes.joinToString("\n")
}

/** Nom du salon où l'on est, et qui y parle. */
fun JSONObject.salonActuel(): Pair<String, List<String>> {
    val salons = getJSONArray("channels")
    for (i in 0 until salons.length()) {
        val s = salons.getJSONObject(i)
        if (s.getInt("id") != getInt("channel")) continue
        val gens = s.getJSONArray("users")
        val parlent = (0 until gens.length()).map { gens.getJSONObject(it) }.filter { it.getBoolean("speaking") && it.getString("whisper").isEmpty() }.map { it.getString("nick") }
        return s.getString("name") to parlent
    }
    return "" to emptyList()
}

/** Texte du bouton violet, le même que dans la page ; vide s'il n'y a personne à qui chuchoter. */
fun JSONObject.chuchoterA(c: Context): String {
    val w = optJSONObject("whisper") ?: return ""
    val a = w.getJSONArray("to")
    val noms = (0 until a.length()).joinToString(", ") {
        val d = a.getJSONObject(it)
        val nom = d.getString("name")
        when (d.getString("kind")) { "c" -> "« $nom »"; "r" -> "@$nom"; else -> nom }
    }
    return if (a.length() == 0) "" else if (w.getBoolean("reply")) c.dit(R.string.repondre_a, noms)
        else if (a.length() == 1 || noms.length <= 20) c.dit(R.string.chuchoter_a, noms) else c.dit(R.string.chuchoter_a_n, a.length())
}

/** Pseudo de la personne qui me chuchote à l'instant. */
fun JSONObject.quiChuchote(): String? {
    val salons = getJSONArray("channels")
    for (i in 0 until salons.length()) {
        val gens = salons.getJSONObject(i).getJSONArray("users")
        for (j in 0 until gens.length()) gens.getJSONObject(j).let { if (it.getString("whisper") == "oui" && !it.getBoolean("cut")) return it.getString("nick") }
    }
    return null
}

/** Répète `f` sur le fil de l'écran tant que `demarrer` n'est pas suivi d'`arreter`. */
class Minuterie(private val ms: Long, private val f: () -> Unit) : Runnable {
    private val main = Handler(Looper.getMainLooper())
    fun demarrer() { arreter(); main.post(this) }
    fun arreter() = main.removeCallbacks(this)
    override fun run() { main.postDelayed(this, ms); f() }
}
