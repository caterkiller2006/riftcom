package org.riftcom.client

import android.annotation.SuppressLint
import android.app.Activity
import android.app.KeyguardManager
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** Le grand bouton « Maintenir », utilisable sans déverrouiller le téléphone. */
class ParlerActivity : Activity() {
    private lateinit var titre: TextView
    private lateinit var bouton: Button
    private lateinit var violet: Button
    /** Destinataire affiché sur le bouton violet, et celui à qui l'on chuchote doigt posé (0 : personne). */
    private var numero = 0
    private var tenu = 0
    private val suivi = Minuterie(250) { suivre() }

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        if (Build.VERSION.SDK_INT >= 27) setShowWhenLocked(true)
        else @Suppress("DEPRECATION") window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED)
        if (!getSystemService(KeyguardManager::class.java).isKeyguardLocked) {
            startActivity(Intent(this, MainActivity::class.java))
            return finish()
        }
        Journal.note("Grand bouton ouvert" + if (getSystemService(KeyguardManager::class.java).isKeyguardLocked) " sur écran verrouillé" else "")
        volumeControlStream = AudioManager.STREAM_VOICE_CALL
        val col = colonne(this, 24).apply { gravity = Gravity.CENTER_HORIZONTAL; setBackgroundColor(Color.rgb(11, 14, 20)) }
        titre = texte(this, "", 22f, Color.WHITE).apply { gravity = Gravity.CENTER }
        bouton = Button(this).apply { isAllCaps = false; textSize = 20f; setTextColor(Color.WHITE); stateListAnimator = null }
        maintenirPourParler(bouton) { oui -> Moteur.maintenir(oui); peindre(oui) }
        violet = bouton(this, "", VIOLET) {}.apply { visibility = View.INVISIBLE; minHeight = dp(64); textSize = 17f; maxLines = 1; ellipsize = TextUtils.TruncateAt.END }
        maintenirPourParler(violet) { oui ->
            tenu = if (oui) numero else 0
            Moteur.chuchoter(tenu)
            violet.background = fond(this, if (oui) VIOLET_VIF else VIOLET)
        }
        peindre(false)
        val vide = { View(this) }
        col.addView(titre, LinearLayout.LayoutParams(-1, -2))
        col.addView(vide(), LinearLayout.LayoutParams(1, 0, 1f))
        col.addView(bouton, LinearLayout.LayoutParams(dp(240), dp(240)))
        col.addView(vide(), LinearLayout.LayoutParams(1, 0, 1f))
        col.addView(violet)
        col.addView(texte(this, dit(R.string.reste_verrouille), 14f, GRIS).apply { gravity = Gravity.CENTER; setPadding(0, dp(12), 0, 0) })
        col.addView(bouton(this, dit(R.string.fermer)) { finish() })
        setContentView(col)
        marges(col)
    }

    private fun peindre(tenu: Boolean) {
        bouton.text = dit(if (tenu) R.string.tu_parles else R.string.maintenir)
        bouton.background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(if (tenu) VERT else BLEU) }
    }

    private fun violetRepos() { if (::violet.isInitialized) violet.background = fond(this, VIOLET) }

    private fun suivre() {
        val e = Moteur.lireEtat()
        if (VoixService.actif == null || e == null) return finish()
        // Sous un doigt posé, le bouton ne change ni de nom ni de destinataire.
        if (tenu == 0) {
            val a = e.chuchoterA(this)
            numero = if (a.isEmpty()) 0 else e.getJSONObject("whisper").getInt("slot")
            violet.text = a
            violet.visibility = if (numero == 0) View.INVISIBLE else View.VISIBLE
        }
        val quiChuchote = e.quiChuchote()
        val (salon, parlent) = e.salonActuel()
        titre.text = if (e.getString("status") != "online") dit(R.string.reconnexion)
            else if (tenu != 0) dit(R.string.tu_chuchotes)
            else if (quiChuchote != null) dit(R.string.te_chuchote, quiChuchote)
            else salon + if (parlent.isEmpty()) "" else "\n" + dit(if (parlent.size > 1) R.string.parlent else R.string.parle, parlent.joinToString(", "))
    }

    override fun onStart() { super.onStart(); if (!isFinishing) suivi.demarrer() }
    override fun onStop() { suivi.arreter(); tenu = 0; violetRepos(); Moteur.maintenir(false); super.onStop() }
}

/** Émet tant que le doigt est posé ; le moindre doute (doigt perdu, écran quitté) referme le micro. */
@SuppressLint("ClickableViewAccessibility")
fun maintenirPourParler(b: Button, tenir: (Boolean) -> Unit) = b.setOnTouchListener { v, ev ->
    when (ev.actionMasked) {
        MotionEvent.ACTION_DOWN -> {
            v.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
            v.parent.requestDisallowInterceptTouchEvent(true)
            tenir(true)
        }
        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> tenir(false)
    }
    true
}
