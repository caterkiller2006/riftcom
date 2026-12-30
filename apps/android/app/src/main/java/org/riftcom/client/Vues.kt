package org.riftcom.client

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

val BLEU = Color.rgb(37, 99, 235)
val VIOLET = Color.rgb(91, 33, 182)
val VIOLET_VIF = Color.rgb(109, 40, 217)
val VERT = Color.rgb(4, 120, 87)
val ROUGE = Color.rgb(159, 18, 57)
val SURFACE = Color.rgb(30, 34, 46)
val GRIS = Color.rgb(148, 163, 184)
val CLAIR = Color.rgb(226, 232, 240)

fun Context.dp(n: Int) = (n * resources.displayMetrics.density).toInt()
fun fond(c: Context, couleur: Int) = GradientDrawable().apply { setColor(couleur); cornerRadius = c.dp(12).toFloat() }
fun colonne(c: Context, marge: Int = 0) = LinearLayout(c).apply { orientation = LinearLayout.VERTICAL; val m = c.dp(marge); setPadding(m, m, m, m) }
fun texte(c: Context, t: String, taille: Float, couleur: Int) = TextView(c).apply { text = t; textSize = taille; setTextColor(couleur) }

fun bouton(c: Context, t: String, couleur: Int = SURFACE, f: () -> Unit) = Button(c).apply {
    text = t; isAllCaps = false; textSize = 15f; setTextColor(Color.WHITE); stateListAnimator = null
    background = fond(c, couleur); minHeight = c.dp(48)
    layoutParams = LinearLayout.LayoutParams(-1, -2).apply { topMargin = c.dp(8) }
    setOnClickListener { f() }
}

/** Depuis Android 15, l'application passe sous la barre d'état, la barre de navigation et le clavier : on s'en écarte. */
fun marges(v: View) {
    val (g, h, d, b) = listOf(v.paddingLeft, v.paddingTop, v.paddingRight, v.paddingBottom)
    v.setOnApplyWindowInsetsListener { _, i ->
        if (Build.VERSION.SDK_INT >= 30) {
            val s = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
            v.setPadding(g + s.left, h + s.top, d + s.right, b + s.bottom)
        } else {
            @Suppress("DEPRECATION")
            v.setPadding(g + i.systemWindowInsetLeft, h + i.systemWindowInsetTop, d + i.systemWindowInsetRight, b + i.systemWindowInsetBottom)
        }
        i
    }
}
