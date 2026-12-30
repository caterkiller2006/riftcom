package org.riftcom.client

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import java.io.ByteArrayOutputStream
import kotlin.math.max

private const val MAX_OCTETS = 48 * 1024
private const val COTE = 256

/** Prépare un avatar comme sur PC : carré pris au centre, 256 pixels au plus, 48 Ko au plus. `null` si l'image est illisible. */
fun preparerAvatar(r: ContentResolver, uri: Uri): ByteArray? = runCatching {
    val image = charger(r, uri) ?: return null
    val cote = minOf(image.width, image.height)
    val carre = Bitmap.createBitmap(image, (image.width - cote) / 2, (image.height - cote) / 2, cote, cote)
    for (taille in intArrayOf(COTE, 192, 128, 96)) {
        val petit = Bitmap.createScaledBitmap(carre, minOf(taille, cote), minOf(taille, cote), true)
        for (qualite in intArrayOf(88, 75, 60)) {
            @Suppress("DEPRECATION")
            val format = if (Build.VERSION.SDK_INT >= 30) Bitmap.CompressFormat.WEBP_LOSSY else Bitmap.CompressFormat.WEBP
            val sortie = ByteArrayOutputStream()
            petit.compress(format, qualite, sortie)
            if (sortie.size() <= MAX_OCTETS) return sortie.toByteArray()
        }
    }
    null
}.getOrNull()

/** Réduit dès la lecture : une photo de 50 mégapixels ne doit pas remplir la mémoire. */
private fun charger(r: ContentResolver, uri: Uri): Bitmap? {
    if (Build.VERSION.SDK_INT >= 28) {
        // Applique aussi l'orientation de la photo.
        return ImageDecoder.decodeBitmap(ImageDecoder.createSource(r, uri)) { d, info, _ ->
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            d.setTargetSampleSize(max(1, minOf(info.size.width, info.size.height) / (COTE * 2)))
        }
    }
    val taille = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    r.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, taille) }
    val o = BitmapFactory.Options().apply { inSampleSize = max(1, minOf(taille.outWidth, taille.outHeight) / (COTE * 2)) }
    return r.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, o) }
}
