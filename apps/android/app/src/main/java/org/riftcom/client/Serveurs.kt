package org.riftcom.client

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Chiffre avec une clé gardée par le coffre d'Android : elle ne quitte jamais le téléphone, même l'application ne peut pas la lire. */
object Coffre {
    private const val NOM = "riftcom-mots-de-passe"

    private fun cle(): SecretKey {
        val coffre = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (coffre.getKey(NOM, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder(NOM, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build())
        }.generateKey()
    }

    /** `null` si le coffre est en panne : le mot de passe n'est alors pas retenu, jamais écrit en clair. */
    fun fermer(clair: String): String? = runCatching {
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, cle()) }
        Base64.encodeToString(c.iv + c.doFinal(clair.toByteArray()), Base64.NO_WRAP)
    }.getOrNull()

    fun ouvrir(chiffre: String): String? = runCatching {
        val b = Base64.decode(chiffre, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, cle(), GCMParameterSpec(128, b, 0, 12)) }
        String(c.doFinal(b, 12, b.size - 12))
    }.getOrNull()
}

/** Les serveurs enregistrés. Le mot de passe n'y est que chiffré et ne va jamais vers la page. */
class Serveurs(c: Context) {
    private val prefs = c.getSharedPreferences("riftcom", Context.MODE_PRIVATE)
    private val liste = JSONArray(prefs.getString("serveurs", "[]"))

    init {
        // Reprend le serveur de l'application d'essai.
        val essai = c.getSharedPreferences("essai", Context.MODE_PRIVATE)
        val adresse = essai.getString("serveur", "")!!.trim()
        if (liste.length() == 0 && adresse.isNotEmpty()) enregistrer("", adresse, essai.getString("pseudo", "")!!.trim())
        essai.edit().clear().apply()
    }

    @Synchronized fun trouver(id: String) = (0 until liste.length()).map(liste::getJSONObject).firstOrNull { it.getString("id") == id }

    @Synchronized fun publics(): String = JSONArray().apply {
        for (i in 0 until liste.length()) {
            val s = liste.getJSONObject(i)
            put(JSONObject().put("id", s.getString("id")).put("nom", s.optString("nom")).put("adresse", s.getString("adresse"))
                .put("icone", s.optString("icone")).put("pseudo", s.getString("pseudo")).put("retenu", s.has("secret")))
        }
    }.toString()

    /** Ajoute ou modifie ; changer d'adresse oublie le mot de passe : il n'est pas à envoyer à un autre serveur. */
    @Synchronized fun enregistrer(id: String, adresse: String, pseudo: String): String {
        val s = trouver(id) ?: JSONObject().put("id", UUID.randomUUID().toString()).also(liste::put)
        if (s.optString("adresse") != adresse) { s.remove("secret"); s.remove("nom"); s.remove("icone") }
        s.put("adresse", adresse).put("pseudo", pseudo)
        ecrire()
        return s.getString("id")
    }

    @Synchronized fun retenir(id: String, motDePasse: String?) {
        val s = trouver(id) ?: return
        val chiffre = motDePasse?.takeIf { it.isNotEmpty() }?.let(Coffre::fermer)
        if (chiffre == null) s.remove("secret") else s.put("secret", chiffre)
        ecrire()
    }

    @Synchronized fun motDePasse(id: String) = trouver(id)?.optString("secret")?.takeIf { it.isNotEmpty() }?.let(Coffre::ouvrir) ?: ""

    @Synchronized fun nommer(adresse: String, nom: String, icone: String) {
        val s = (0 until liste.length()).map(liste::getJSONObject).firstOrNull { it.getString("adresse") == adresse } ?: return
        if (s.optString("nom") == nom && s.optString("icone") == icone) return
        s.put("nom", nom).put("icone", icone)
        ecrire()
    }

    @Synchronized fun supprimer(id: String) {
        val i = (0 until liste.length()).firstOrNull { liste.getJSONObject(it).getString("id") == id } ?: return
        liste.remove(i)
        ecrire()
    }

    private fun ecrire() = prefs.edit().putString("serveurs", liste.toString()).apply()

    /** « auto », « sombre » ou « clair ». */
    var theme: String
        get() = prefs.getString("theme", "sombre")!!
        set(v) = prefs.edit().putString("theme", v).apply()
    var langue: String
        get() = prefs.getString("langue", "auto")!!
        set(v) = prefs.edit().putString("langue", v).apply()
    var banniere: Boolean
        get() = prefs.getBoolean("banniere", true)
        set(v) = prefs.edit().putBoolean("banniere", v).apply()
    var maintenir: Boolean
        get() = prefs.getBoolean("maintenir", false)
        set(v) = prefs.edit().putBoolean("maintenir", v).apply()
    var bruit: Boolean
        get() = prefs.getBoolean("bruit", true)
        set(v) = prefs.edit().putBoolean("bruit", v).apply()
    /** Son par la voie de la musique ; désactivé au départ : sans casque, l'anti-écho y est moins sûr. */
    var fidele: Boolean
        get() = prefs.getBoolean("fidele", false)
        set(v) = prefs.edit().putBoolean("fidele", v).apply()
}
