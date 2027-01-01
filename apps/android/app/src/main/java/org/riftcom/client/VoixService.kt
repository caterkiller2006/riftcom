package org.riftcom.client

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.net.ConnectivityManager
import android.net.Network
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import org.json.JSONArray
import kotlin.concurrent.thread

private const val FREQ = 48_000
private const val BLE_HEADSET = 26 // AudioDeviceInfo.TYPE_BLE_HEADSET, connu à partir d'Android 12
private val internes = setOf(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_BUILTIN_EARPIECE)
private const val TRAME = FREQ / 50 // 20 ms

/** Garde le son et la connexion vivants écran éteint, avec la notification permanente qu'Android exige. */
class VoixService : Service() {
    companion object {
        const val MICRO = "micro"
        const val QUITTER = "quitter"
        const val PARLER = "parler"
        /** Une prise de parole lancée depuis la notification s'arrête seule : on ne peut pas oublier le micro ouvert. */
        private const val PAROLE_MAX_MS = 60_000L
        @Volatile var actif: VoixService? = null
            private set
        /** Raison de la dernière fin de connexion, à montrer une fois à l'écran. */
        @Volatile var fin: String? = null
        /** L'application est à l'écran : elle montre elle-même les messages privés. */
        @Volatile var ecranVisible = false
        /** Réglage « Son haute qualité ». */
        @Volatile var fidele = false
        /**
         * Le son passe par la voie de la musique au lieu de celle d'un appel. Jamais en Bluetooth : le micro du casque n'y est
         * pas utilisable. Un casque LE Audio a déjà une meilleure qualité, micro compris, par la voie d'un appel.
         */
        @Volatile var musique = false
            private set
        /** Ce que règlent les touches de volume. */
        val volume get() = if (musique) AudioManager.STREAM_MUSIC else AudioManager.STREAM_VOICE_CALL
        /** Appelée quand la voie change, pour que l'écran règle le bon volume. */
        var voieChange: (() -> Unit)? = null
        private val locales = setOf(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_WIRED_HEADSET,
            AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET)
    }

    private val audio by lazy { getSystemService(AudioManager::class.java) }
    private val reseaux by lazy { getSystemService(ConnectivityManager::class.java) }
    private val notifications by lazy { getSystemService(NotificationManager::class.java) }
    @Volatile private var tourne = false
    /** Un appel téléphonique (ou une autre application) a pris le son : on n'écoute ni n'émet. */
    @Volatile private var enPause = false
    private var fils = listOf<Thread>()
    private var reveil: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var affiche = ""
    private var reconnexions = 0
    private var statut = "online"
    @Volatile var sortieChoisie = -1
        private set
    /** Sortie à imposer à la piste sur la voie de la musique. */
    @Volatile private var preferee: AudioDeviceInfo? = null
    @Volatile private var piste: AudioTrack? = null
    private var finParole = 0L
    /** Messages déjà signalés, par conversation. */
    private val signales = mutableMapOf<String, Int>()
    private val suivi = Minuterie(500) { suivre() }

    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(voix())
        .setOnAudioFocusChangeListener { quoi ->
            // Seule une prise de son passagère (appel) met en pause : après une perte définitive (vidéo lancée ailleurs),
            // Android ne rend jamais la main, et la conversation doit continuer.
            enPause = quoi == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT
            if (enPause) { Moteur.maintenir(false); Moteur.arreterSon() }
            Journal.note(when (quoi) {
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> "En pause : appel ou autre application"
                AudioManager.AUDIOFOCUS_GAIN -> "Son rendu à Riftcom"
                else -> "Une autre application joue du son"
            })
            if (quoi == AudioManager.AUDIOFOCUS_GAIN) {
                sorties().firstOrNull { it.id == sortieChoisie }?.let(::choisir) ?: choisirSortieParDefaut()
            }
        }.build()

    private val surReseau = object : ConnectivityManager.NetworkCallback() {
        private var actuel: Network? = null
        override fun onAvailable(n: Network) {
            if (actuel != null && actuel != n) {
                Journal.note("Changement de réseau")
                Moteur.reseauChange()
            }
            actuel = n
        }
        override fun onLost(n: Network) = Journal.note("Réseau perdu")
    }

    private val ecran = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) =
            Journal.note(if (i.action == Intent.ACTION_SCREEN_OFF) "Écran éteint" else "Écran allumé")
    }

    /** Un casque branché en cours de route prend le son ; débranché, il le rend. */
    private val casques = object : AudioDeviceCallback() {
        private var inventaire = true // Android commence par annoncer ce qui est déjà là
        override fun onAudioDevicesAdded(d: Array<AudioDeviceInfo>) {
            if (inventaire) { inventaire = false; return }
            val connus = sorties()
            val casque = d.firstOrNull { n -> n.isSink && connus.any { it.id == n.id } && n.type !in internes }
            if (casque != null) choisir(casque)
        }
        override fun onAudioDevicesRemoved(d: Array<AudioDeviceInfo>) {
            if (d.any { it.id == sortieChoisie }) choisirSortieParDefaut()
        }
    }

    private fun attributsMusique() = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()

    private fun voix() = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()

    override fun onBind(i: Intent?): IBinder? = null

    override fun onStartCommand(i: Intent?, drapeaux: Int, id: Int): Int {
        when (i?.action) {
            MICRO -> if (tourne) Moteur.lireEtat()?.let { basculerMicro(it.getBoolean("muted") || it.getBoolean("deafened")) }
            QUITTER -> terminer(null)
            PARLER -> if (tourne && !enPause) Moteur.lireEtat()?.let { parler(!it.getBoolean("held")) }
            else -> demarrer()
        }
        return START_NOT_STICKY
    }

    private fun parler(oui: Boolean) {
        Moteur.maintenir(oui)
        Journal.note(if (oui) "Parole ouverte depuis la notification" else "Parole fermée")
        finParole = if (oui) SystemClock.elapsedRealtime() + PAROLE_MAX_MS else 0
        suivre()
    }

    fun basculerMicro(coupe: Boolean) {
        if (coupe) Moteur.couperCasque(false)
        Moteur.couperMicro(!coupe)
        suivre()
    }

    private fun demarrer() {
        val n = notification(dit(R.string.connecte), false, false, false)
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            } else startForeground(1, n)
        } catch (e: RuntimeException) {
            return terminer("Android a refusé de garder Riftcom actif : ${e.message}")
        }
        if (tourne) return
        tourne = true
        actif = this
        fin = null
        reveil = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "riftcom:voix").apply { acquire() }
        @Suppress("DEPRECATION")
        val mode = if (Build.VERSION.SDK_INT >= 29) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
        wifi = applicationContext.getSystemService(WifiManager::class.java).createWifiLock(mode, "riftcom:voix").apply { acquire() }
        audio.requestAudioFocus(focus)
        choisirSortieParDefaut()
        audio.registerAudioDeviceCallback(casques, null)
        reseaux.registerDefaultNetworkCallback(surReseau)
        registerReceiver(ecran, IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_SCREEN_ON) })
        fils = listOf(thread(name = "micro") { capter() }, thread(name = "lecture") { jouer() })
        suivi.demarrer()
        Journal.note("Connecté (${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE})")
    }

    @Suppress("MissingPermission") // demandée par MainActivity avant la connexion
    private fun capter() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val min = AudioRecord.getMinBufferSize(FREQ, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val rec = try {
            // VOICE_COMMUNICATION : Android applique l'anti-écho et le réglage de niveau d'un appel.
            AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, FREQ, AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT, maxOf(min, TRAME * 2 * 4))
        } catch (e: RuntimeException) {
            return Journal.note("Micro indisponible : ${e.message}")
        }
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            return Journal.note("Micro indisponible")
        }
        val echo = if (AcousticEchoCanceler.isAvailable()) AcousticEchoCanceler.create(rec.audioSessionId) else null
        echo?.enabled = true
        Journal.note("Anti-écho du téléphone : " + if (echo?.enabled == true) "actif" else "absent")
        try {
            rec.startRecording()
            val pcm = ShortArray(TRAME)
            var reglePour: Boolean? = null
            while (tourne) {
                if (reglePour != musique) {
                    reglePour = musique
                    rec.preferredDevice = if (musique) microLocal() else null
                }
                val n = rec.read(pcm, 0, pcm.size)
                if (n < 0) { Journal.note("Micro interrompu (erreur $n)"); break }
                if (n > 0 && !enPause) Moteur.micro(pcm, n)
            }
        } catch (e: IllegalStateException) {
            Journal.note("Micro interrompu : ${e.message}")
        } finally {
            echo?.release()
            rec.release()
        }
    }

    /** Voie de la musique : le micro du casque filaire s'il y en a un, sinon celui du téléphone. */
    private fun microLocal(): AudioDeviceInfo? {
        val micros = audio.getDevices(AudioManager.GET_DEVICES_INPUTS)
        return intArrayOf(AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_BUILTIN_MIC)
            .asSequence().mapNotNull { type -> micros.firstOrNull { it.type == type } }.firstOrNull()
    }

    private fun jouer() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        // Une piste ne change pas de voie : on en refait une quand le réglage change.
        while (tourne && jouer(musique)) { /* la suivante */ }
    }

    /** Vrai s'il faut une nouvelle piste, faux si la lecture est finie ou impossible. */
    private fun jouer(parMusique: Boolean): Boolean {
        val min = AudioTrack.getMinBufferSize(FREQ, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val sortie = try {
            AudioTrack.Builder().setAudioAttributes(if (parMusique) attributsMusique() else voix())
                .setAudioFormat(AudioFormat.Builder().setSampleRate(FREQ).setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                .setBufferSizeInBytes(maxOf(min, TRAME * 2 * 2)).setTransferMode(AudioTrack.MODE_STREAM)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY).build()
        } catch (e: RuntimeException) {
            Journal.note("Sortie du son indisponible : ${e.message}")
            return false
        }
        try {
            if (parMusique) sortie.preferredDevice = preferee
            piste = sortie
            sortie.play()
            val pcm = ShortArray(TRAME / 2)
            while (tourne && parMusique == musique) {
                Moteur.lire(pcm)
                if (enPause) pcm.fill(0)
                val n = sortie.write(pcm, 0, pcm.size)
                if (n < 0) { Journal.note("Lecture interrompue (erreur $n)"); return false }
            }
            Journal.note("Trous dans la lecture : ${sortie.underrunCount}")
            return tourne
        } catch (e: IllegalStateException) {
            Journal.note("Lecture interrompue : ${e.message}")
            return false
        } finally {
            piste = null
            sortie.release()
        }
    }

    // --- Sortie du son : écouteur, haut-parleur, casque, Bluetooth ---

    /** Applique le réglage tout de suite, sans couper la connexion. */
    fun changerFidelite(oui: Boolean) {
        fidele = oui
        if (tourne) sorties().firstOrNull { it.id == sortieChoisie }?.let(::choisir)
    }

    /** Rend la main à Android. */
    private fun fermerVoieAppel() {
        if (Build.VERSION.SDK_INT >= 31) audio.clearCommunicationDevice()
        else @Suppress("DEPRECATION") {
            audio.isBluetoothScoOn = false
            audio.stopBluetoothSco()
            audio.isSpeakerphoneOn = false
        }
        audio.mode = AudioManager.MODE_NORMAL
    }

    fun sorties(): List<AudioDeviceInfo> =
        if (Build.VERSION.SDK_INT >= 31) audio.availableCommunicationDevices
        else audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).filter {
            it.type == AudioDeviceInfo.TYPE_BUILTIN_EARPIECE || it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER ||
                it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO
        }

    fun nom(d: AudioDeviceInfo) = when (d.type) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "Haut-parleur"
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "Écouteur (à l'oreille)"
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET -> "Casque filaire"
        else -> "${d.productName} (sans fil)"
    }

    fun choisir(d: AudioDeviceInfo) {
        val parMusique = fidele && d.type in locales
        preferee = if (parMusique) d else null
        if (parMusique != musique) { musique = parMusique; voieChange?.invoke() }
        if (parMusique) {
            fermerVoieAppel()
            piste?.preferredDevice = d
            sortieChoisie = d.id
            return Journal.note("Sortie : ${nom(d)}, haute qualité")
        }
        audio.mode = AudioManager.MODE_IN_COMMUNICATION
        if (Build.VERSION.SDK_INT >= 31) {
            if (!audio.setCommunicationDevice(d)) return Journal.note("Sortie refusée : ${nom(d)}")
        } else {
            @Suppress("DEPRECATION")
            if (d.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO) {
                audio.isSpeakerphoneOn = false
                audio.startBluetoothSco()
                audio.isBluetoothScoOn = true
            } else {
                audio.isBluetoothScoOn = false
                audio.stopBluetoothSco()
                audio.isSpeakerphoneOn = d.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER
            }
        }
        sortieChoisie = d.id
        Journal.note("Sortie : ${nom(d)}" + when (d.type) {
            BLE_HEADSET -> ", Bluetooth LE Audio"
            AudioDeviceInfo.TYPE_BLUETOOTH_SCO -> ", Bluetooth classique (qualité d'un appel)"
            else -> ""
        })
    }

    /** Un casque branché l'emporte ; sinon le haut-parleur, plus attendu ici que l'écouteur d'un appel. */
    private fun choisirSortieParDefaut() {
        val s = sorties()
        (s.firstOrNull { it.type !in internes } ?: s.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER })?.let(::choisir)
    }

    // --- Notification et suivi ---

    private fun suivre() {
        if (!tourne) return
        val e = Moteur.lireEtat() ?: return
        val s = e.getString("status")
        if (s == "ended") return terminer(e.getString("detail").ifEmpty { "Connexion terminée." })
        if (s != statut) Journal.note(if (s == "online") "De nouveau en ligne" else "Reconnexion… ${e.getString("detail")}")
        statut = s
        val r = e.getInt("reconnections")
        if (r != reconnexions) Journal.note("Reconnexions : $r")
        reconnexions = r
        signalerMessages(e.getJSONArray("privates"))
        val coupe = e.getBoolean("muted") || e.getBoolean("deafened")
        val ptt = e.getBoolean("ptt")
        val parle = ptt && e.getBoolean("held")
        if (!parle) finParole = 0
        else if (finParole != 0L && SystemClock.elapsedRealtime() > finParole) return parler(false)
        val texte = if (s != "online") dit(R.string.reconnexion) else e.salonActuel().first + " · " +
            dit(if (coupe) R.string.micro_coupe else if (parle) R.string.tu_parles_fort else if (ptt) R.string.toucher_ici else R.string.micro_actif)
        if (texte == affiche) return
        affiche = texte
        notifications.notify(1, notification(texte, coupe, ptt, parle))
    }

    private fun notification(texte: String, coupe: Boolean, ptt: Boolean, parle: Boolean): Notification {
        // Importance normale, sans son : certaines marques cachent les notifications « silencieuses » de l'écran verrouillé.
        // L'importance d'un canal ne se change plus après coup, d'où un nouveau nom.
        notifications.deleteNotificationChannel("voix")
        notifications.createNotificationChannel(
            NotificationChannel("appel", dit(R.string.canal_appel), NotificationManager.IMPORTANCE_DEFAULT)
                .apply { lockscreenVisibility = Notification.VISIBILITY_PUBLIC; setSound(null, null); enableVibration(false) })
        val fixe = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val icone = Icon.createWithResource(this, R.drawable.ic_micro)
        fun ordre(code: Int, action: String) = PendingIntent.getService(this, code, Intent(this, VoixService::class.java).setAction(action), fixe)
        // Sans téléphone verrouillé, ParlerActivity renvoie d'elle-même vers l'écran principal.
        val ouvrir = PendingIntent.getActivity(this, 1, Intent(this, if (ptt && !coupe) ParlerActivity::class.java else MainActivity::class.java), fixe)
        val b = Notification.Builder(this, "appel").setOnlyAlertOnce(true).setSmallIcon(R.drawable.ic_micro).setContentTitle("Riftcom").setContentText(texte)
            .setOngoing(true).setShowWhen(false).setCategory(Notification.CATEGORY_CALL).setVisibility(Notification.VISIBILITY_PUBLIC).setContentIntent(ouvrir)
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (ptt && !coupe) {
            // Un bouton de notification ne sait pas être maintenu : un appui ouvre le micro, un autre le referme.
            b.addAction(Notification.Action.Builder(icone, dit(if (parle) R.string.arreter else R.string.parler), ordre(2, PARLER)).build())
        }
        b.addAction(Notification.Action.Builder(icone, dit(if (coupe) R.string.activer_micro else R.string.couper_micro), ordre(3, MICRO)).build())
        b.addAction(Notification.Action.Builder(icone, dit(R.string.quitter), ordre(4, QUITTER)).build())
        return b.build()
    }

    private fun signalerMessages(liste: JSONArray) {
        val presentes = mutableSetOf<String>()
        for (i in 0 until liste.length()) {
            val c = liste.getJSONObject(i)
            val cle = c.getString("key")
            presentes += cle
            val recus = c.getInt("received")
            val nouveau = recus > (signales[cle] ?: 0)
            signales[cle] = recus
            if (c.getInt("unread") == 0) notifications.cancel(cle, 2)
            else if (nouveau && !ecranVisible) notifications.notify(cle, 2, message(cle, c.getString("nick"), c.getString("last"), c.getInt("unread")))
        }
        (signales.keys - presentes).forEach { notifications.cancel(it, 2); signales -= it }
    }

    private fun message(cle: String, pseudo: String, texte: String, nombre: Int): Notification {
        notifications.createNotificationChannel(NotificationChannel("prive", dit(R.string.canal_prive), NotificationManager.IMPORTANCE_HIGH))
        val ouvrir = PendingIntent.getActivity(this, 5, Intent(this, MainActivity::class.java).setAction(cle).putExtra(CONVERSATION, cle),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        fun base() = Notification.Builder(this, "prive").setSmallIcon(R.drawable.ic_message).setCategory(Notification.CATEGORY_MESSAGE)
            .setAutoCancel(true).setContentIntent(ouvrir)
        // Écran verrouillé, contenu masqué selon le choix fait dans Android : ni pseudo ni texte dans cette version.
        val discrete = base().setContentTitle("Riftcom").setContentText(dit(R.string.nouveau_message)).build()
        return base().setContentTitle(if (nombre > 1) "$pseudo ($nombre)" else pseudo).setContentText(texte)
            .setStyle(Notification.BigTextStyle().bigText(texte)).setVisibility(Notification.VISIBILITY_PRIVATE).setPublicVersion(discrete).build()
    }

    private fun terminer(raison: String?) {
        fin = raison
        raison?.let(Journal::note)
        stopSelf()
    }

    override fun onDestroy() {
        suivi.arreter()
        val etaitActif = tourne
        signales.keys.forEach { notifications.cancel(it, 2) } // les conversations s'effacent avec la connexion
        tourne = false
        actif = null
        if (etaitActif) {
            runCatching { reseaux.unregisterNetworkCallback(surReseau) }
            runCatching { unregisterReceiver(ecran) }
            audio.abandonAudioFocusRequest(focus)
            audio.unregisterAudioDeviceCallback(casques)
            fermerVoieAppel()
            musique = false
            wifi?.release()
            reveil?.release()
            Journal.note("Déconnecté")
        }
        val aAttendre = fils
        Moteur.fermeture = thread { aAttendre.forEach { it.join(1000) }; Moteur.quitter() }
        super.onDestroy()
    }
}
