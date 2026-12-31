package org.riftcom.client

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.util.Base64
import java.io.ByteArrayOutputStream
import kotlin.math.max

/** Assez pour recadrer sur une petite partie : l'avatar final fait 256 pixels. */
private const val COTE = 1024

/** L'image choisie, réduite, en URL « data: » pour le cadrage fait par la page. `null` si elle est illisible. */
fun lireImage(r: ContentResolver, uri: Uri): String? = runCatching {
    val image = charger(r, uri) ?: return null
    @Suppress("DEPRECATION")
    val format = if (Build.VERSION.SDK_INT >= 30) Bitmap.CompressFormat.WEBP_LOSSY else Bitmap.CompressFormat.WEBP
    val sortie = ByteArrayOutputStream()
    image.compress(format, 92, sortie)
    "data:image/webp;base64," + Base64.encodeToString(sortie.toByteArray(), Base64.NO_WRAP)
}.getOrNull()

/** Réduit dès la lecture : une photo de 50 mégapixels ne doit pas remplir la mémoire. */
private fun charger(r: ContentResolver, uri: Uri): Bitmap? {
    if (Build.VERSION.SDK_INT >= 28) {
        // Applique aussi l'orientation de la photo.
        return ImageDecoder.decodeBitmap(ImageDecoder.createSource(r, uri)) { d, info, _ ->
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            d.setTargetSampleSize(max(1, max(info.size.width, info.size.height) / COTE))
        }
    }
    val taille = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    r.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, taille) }
    val o = BitmapFactory.Options().apply { inSampleSize = max(1, max(taille.outWidth, taille.outHeight) / COTE) }
    return r.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, o) }
}
