package org.riftcom.client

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
        val parlent = (0 until gens.length()).map { gens.getJSONObject(it) }.filter { it.getBoolean("speaking") }.map { it.getString("nick") }
        return s.getString("name") to parlent
    }
    return "" to emptyList()
}

/** Répète `f` sur le fil de l'écran tant que `demarrer` n'est pas suivi d'`arreter`. */
class Minuterie(private val ms: Long, private val f: () -> Unit) : Runnable {
    private val main = Handler(Looper.getMainLooper())
    fun demarrer() { arreter(); main.post(this) }
    fun arreter() = main.removeCallbacks(this)
    override fun run() { main.postDelayed(this, ms); f() }
}
