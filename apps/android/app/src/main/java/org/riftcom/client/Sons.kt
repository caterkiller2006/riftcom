package org.riftcom.client

import android.content.Context
import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import android.os.SystemClock
import android.provider.OpenableColumns
import org.json.JSONObject
import java.io.BufferedOutputStream
import java.io.File
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Même limite que `MAX_LONG_SECONDS` du moteur, qui la vérifie aussi. */
private const val SECONDES_MAX = 300
private class TropLong : Exception()

/** Ajoute le fichier audio choisi aux sons du téléphone : `{sound, seconds, file}`, ou `{error}`. Bloquant. */
fun lireSon(c: Context, uri: Uri): JSONObject {
    val pcm = File(c.cacheDir, "son.pcm")
    return try {
        val frequence = BufferedOutputStream(pcm.outputStream()).use { decoder(c, uri, it) }
        JSONObject(Moteur.ajouterSon(c.filesDir.path, pcm.path, frequence)).put("file", nomDe(c, uri))
    } catch (e: TropLong) {
        JSONObject().put("error", "Ce son est trop long (${SECONDES_MAX / 60} minutes au plus).")
    } catch (e: Exception) {
        // Fichier abîmé, protégé, ou format que ce téléphone ne connaît pas.
        Journal.note("Son illisible : ${e.javaClass.simpleName}")
        JSONObject().put("error", "Son illisible.")
    } finally {
        pcm.delete()
    }
}

private fun nomDe(c: Context, uri: Uri): String = runCatching {
    c.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
}.getOrNull().orEmpty()

/** Décode la première piste audio en 16 bits mono, et renvoie sa fréquence. */
private fun decoder(c: Context, uri: Uri, sortie: OutputStream): Int {
    val source = MediaExtractor()
    var codec: MediaCodec? = null
    try {
        source.setDataSource(c, uri, null)
        val piste = (0 until source.trackCount).first { source.getTrackFormat(it).getString(MediaFormat.KEY_MIME).orEmpty().startsWith("audio/") }
        val format = source.getTrackFormat(piste)
        // Annoncée par le fichier : évite de décoder un album entier pour rien. Le vrai compte est fait plus bas.
        if (format.containsKey(MediaFormat.KEY_DURATION) && format.getLong(MediaFormat.KEY_DURATION) > (SECONDES_MAX + 1) * 1_000_000L) throw TropLong()
        source.selectTrack(piste)
        codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
        codec.configure(format, null, null, 0)
        codec.start()
        var lu = format
        var total = 0L
        var fini = false
        val info = MediaCodec.BufferInfo()
        var avance = SystemClock.elapsedRealtime()
        while (true) {
            if (!fini) {
                val i = codec.dequeueInputBuffer(10_000)
                if (i >= 0) {
                    val n = source.readSampleData(codec.getInputBuffer(i)!!, 0)
                    fini = n < 0
                    if (fini) codec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                    else { codec.queueInputBuffer(i, 0, n, source.sampleTime, 0); source.advance() }
                }
            }
            val o = codec.dequeueOutputBuffer(info, 10_000)
            if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) lu = codec.outputFormat
            if (o >= 0) {
                avance = SystemClock.elapsedRealtime()
                val b = codec.getOutputBuffer(o)!!
                b.position(info.offset).limit(info.offset + info.size)
                total += enMono(b.order(ByteOrder.LITTLE_ENDIAN), lu, sortie)
                codec.releaseOutputBuffer(o, false)
                if (total > SECONDES_MAX.toLong() * lu.getInteger(MediaFormat.KEY_SAMPLE_RATE)) throw TropLong()
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
            } else check(SystemClock.elapsedRealtime() - avance < 10_000) { "décodeur bloqué" }
        }
        return lu.getInteger(MediaFormat.KEY_SAMPLE_RATE)
    } finally {
        runCatching { codec?.stop() }
        codec?.release()
        source.release()
    }
}

/** Renvoie le nombre d'échantillons écrits. */
private fun enMono(b: ByteBuffer, f: MediaFormat, sortie: OutputStream): Int {
    val voies = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
    val codage = if (f.containsKey(MediaFormat.KEY_PCM_ENCODING)) f.getInteger(MediaFormat.KEY_PCM_ENCODING) else AudioFormat.ENCODING_PCM_16BIT
    val (octets, valeur) = when (codage) {
        AudioFormat.ENCODING_PCM_16BIT -> 2 to { b.short.toFloat() }
        AudioFormat.ENCODING_PCM_FLOAT -> 4 to { b.float * 32768f }
        AudioFormat.ENCODING_PCM_8BIT -> 1 to { ((b.get().toInt() and 255) - 128) * 256f }
        21 -> 3 to { b.get(); b.short.toFloat() } // ENCODING_PCM_24BIT_PACKED (Android 12) : l'octet de poids faible vient d'abord
        22 -> 4 to { b.short; b.short.toFloat() } // ENCODING_PCM_32BIT
        else -> error("codage $codage")
    }
    val n = b.remaining() / (octets * voies)
    val mono = ByteArray(n * 2)
    for (i in 0 until n) {
        var s = 0f
        repeat(voies) { s += valeur() }
        val v = (s / voies).toInt().coerceIn(-32768, 32767)
        mono[2 * i] = v.toByte()
        mono[2 * i + 1] = (v shr 8).toByte()
    }
    sortie.write(mono)
    return n
}
