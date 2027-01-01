<!-- gh:start -->
<p align="center"><img src="docs/images/logo.png" width="112" alt="Logo di Riftcom"></p>
<h1 align="center">Riftcom</h1>
<p align="center"><strong>Chat vocale gratuita, leggera e self-hosted.</strong><br>Un'alternativa a TeamSpeak 3, scritta in Rust.</p>
<p align="center">
  <a href="https://github.com/caterkiller2006/riftcom/releases/latest"><img src="https://img.shields.io/github/v/release/caterkiller2006/riftcom?label=versione&color=2f7fd6" alt="Ultima versione"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licenza-MPL--2.0-2f7fd6" alt="Licenza MPL-2.0"></a>
  <a href="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml"><img src="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml/badge.svg" alt="Test"></a>
  <img src="https://img.shields.io/badge/Windows-client%20%2B%20server-2f7fd6" alt="Windows">
  <img src="https://img.shields.io/badge/Linux-server-2f7fd6" alt="Linux">
  <img src="https://img.shields.io/badge/Android-client-2f7fd6" alt="Android">
</p>
<p align="center"><a href="README.md">Français</a> · <a href="README.en.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.it.md">Italiano</a> · <a href="README.de.md">Deutsch</a> · <a href="CHANGELOG.it.md">Registro delle modifiche</a></p>

<p align="center"><img src="docs/images/en-client.png" alt="Il client vocale: canali, utenti ordinati per ruolo, ispettore" width="880"></p>

**Perché Riftcom?** Un server tutto tuo, senza abbonamenti né account di terze parti, in un unico eseguibile.

- 🔒 **Comunicazioni cifrate** tra ogni client e il server (ChaCha20-Poly1305), con identità del server verificata tramite impronta digitale.
- 🎙️ **Voce Opus** con rilevamento della voce o push-to-talk, riduzione del rumore, cancellazione dell'eco e guadagno del microfono.
- 🗣️ **Sussurri** con scorciatoia da tastiera (a persone, canali o ruoli) e **annunci forzati**.
- 🛡️ **Ruoli e permessi** modificabili a caldo, amministrazione dal client (*Admin Node*), ban, canali protetti.
- 🗂️ **Più server contemporaneamente**, ognuno nella sua scheda, con il microfono che segue la scheda visualizzata.
- 🎵 **Soundboard**: i tuoi suoni con un clic o un tasto, verso il tuo canale o un profilo di sussurro.
- 🖼️ **Server personalizzabile**: nome, icona, banner e messaggio di benvenuto.
- 🐧 **Server Windows o Linux**, con uno script di installazione o Docker (PC e ARM a 64 bit).
- 📱 **App Android**: voce a schermo spento, chat, messaggi privati, soundboard e pulsante *Tieni premuto* sulla schermata di blocco.
- 🔌 **API REST** (HTTPS) e riga di comando per l'automazione.
- 🎨 **Temi** (Riftcom scuro, Cendre, Indigo, Clair…), interfaccia in **francese, inglese, spagnolo, italiano e tedesco**.

| | |
|---|---|
| <img src="docs/images/en-whisper.png" alt="Profili di sussurro"><br><sub>Sussurri con scorciatoia da tastiera</sub> | <img src="docs/images/en-hub.png" alt="Server Hub"><br><sub>Server Hub: i tuoi server, a un clic</sub> |
| <img src="docs/images/en-soundboard.png" alt="Soundboard"><br><sub>Soundboard: i tuoi suoni, con un clic o un tasto</sub> | <img src="docs/images/en-server.png" alt="Admin Node"><br><sub>Il tuo server, a modo tuo: nome, icona, banner</sub> |
| <img src="docs/images/en-admin.png" alt="Admin Node"><br><sub>Admin Node: ruoli e permessi</sub> | <img src="docs/images/en-theme-clair.png" alt="Tema chiaro"><br><sub>Temi: qui «Clair» (chiaro)</sub> |

**Download**: gli installer per Windows (client e applicazione server) sono nella pagina [Releases](https://github.com/caterkiller2006/riftcom/releases/latest).
Windows mostrerà un avviso di SmartScreen (gli installer non sono ancora firmati): «Ulteriori informazioni», poi «Esegui comunque».

Il server Linux si installa con uno script o Docker: vedi [Installare un server su Linux](#installare-un-server-su-linux).

**Android**: [scarica l'app](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) (Android 8 o successivo), poi segui [questi passaggi](#installare-il-client-su-android).
<!-- gh:end -->

# Riftcom

Riftcom è un'alternativa **gratuita, leggera e self-hosted** a TeamSpeak 3: canali vocali, chat, messaggi privati, sussurri, annunci,
ruoli e permessi, tutto cifrato. È scritto in Rust e rilasciato con licenza MPL-2.0.

Questo documento è rivolto a chi **usa** Riftcom e a chi lo **ospita**. Le modifiche di ogni versione sono elencate in `CHANGELOG`.

*Nota: l'applicazione è disponibile in francese, inglese, spagnolo, italiano e tedesco. Le traduzioni in spagnolo, italiano e tedesco sono automatiche: una revisione da parte di madrelingua è benvenuta. I contenuti degli utenti (nickname, nomi di canali e ruoli, messaggi della chat) non vengono mai tradotti.*

## Indice

1. [Cosa include](#cosa-include)
2. [Avvio rapido](#avvio-rapido)
3. [Usare il client](#usare-il-client)
4. [Ospitare un server](#ospitare-un-server)
5. [Automazione: `riftcom-ctl` e API REST](#automazione-riftcom-ctl-e-api-rest)
6. [Personalizzazione: temi e disposizione](#personalizzazione-temi-e-disposizione)
7. [File da salvare](#file-da-salvare)
8. [Sicurezza](#sicurezza)
9. [Versioni e aggiornamenti](#versioni-e-aggiornamenti)
10. [Risoluzione dei problemi](#risoluzione-dei-problemi)
11. [Compilare dal codice sorgente](#compilare-dal-codice-sorgente)

## Cosa include

| Programma | Scopo |
|---|---|
| **Riftcom** (client) | L'applicazione desktop: connettersi, parlare, chattare, amministrare. |
| **Riftcom per Android** | Il client sul telefono: canali, voce, chat e messaggi privati, anche a schermo spento. |
| **Riftcom Server** | Il server per Windows come applicazione: icona nell'area di notifica, procedura guidata al primo avvio, pannello di controllo, regola del firewall automatica, API REST integrata. |
| **Server Linux** | Lo stesso server per un VPS, un Raspberry Pi o un PC Linux: servizio systemd o immagine Docker (x86_64 e ARM a 64 bit). |
| `riftcom-server` | Lo stesso server da riga di comando (Windows, Linux), per script e macchine senza schermo. |
| `riftcom-ctl` | Strumento da riga di comando per automatizzare un server (esportazione e importazione dei canali, chiavi di privilegio). |
| `riftcom-api` | Servizio REST (HTTPS) autonomo, per un server senza l'applicazione o su un'altra macchina. |
| `riftcom-client` | Client da riga di comando senza audio avanzato: utile per i test. |

## Avvio rapido

### Installare e avviare un server (Windows)

1. Installa **Riftcom Server** (non servono diritti di amministratore) e avvialo.
2. La **procedura guidata** chiede una password (oppure «server aperto»), la porta UDP (9987 per impostazione predefinita) e se il server deve avviarsi con Windows.
3. **Windows chiede il permesso di aprire la porta nel firewall: accetta.** Rifiutato? Il server funziona, ma nessuno può raggiungerlo dall'esterno:
   usa il pulsante «Ripara la regola del firewall» nel pannello di controllo.
4. Se il server si trova dietro un router, **inoltra la porta UDP scelta** al computer del server.
5. La procedura mostra l'**impronta digitale** del server (da comunicare ai tuoi utenti) e una **chiave di privilegio amministratore** monouso: annotala, la inserirai nel client.

Nell'uso quotidiano: icona vicino all'orologio, clic sinistro = finestra, clic destro = Apri / Cambia porta… / Esci. Il pulsante di chiusura della finestra **non arresta** il server
(«Esci» sì: gli utenti vengono disconnessi). Porta e password si cambiano dal pannello di controllo (Impostazioni, Applica): il server
si riavvia, i client si riconnettono da soli e, se la nuova porta non può avviarsi, viene mantenuta l'impostazione precedente.

### Installare un server su Linux

Poi si imposta tutto dal client (Admin Node), tranne la porta e la password. L'API REST non è ancora fornita nella versione Linux.

**Con systemd** (Debian, Ubuntu, Fedora…):

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install.sh
    sudo bash install.sh

Lo script chiede un nome, una porta e una password, poi mostra l'**impronta** del server e la **chiave di amministratore** monouso. Il server funziona con un account proprio, senza diritti di amministratore, e si riavvia con la macchina. Apri la **porta UDP** nel firewall (e presso il fornitore di hosting, se ne ha uno).

    sudo riftcom-admin add            (un server in più, con la sua porta e i suoi dati)
    sudo riftcom-admin list
    sudo riftcom-admin key principale (nuova chiave di amministratore per il server «principale»)
    sudo riftcom-admin log principale
    sudo riftcom-admin update         (ultima versione; torna la precedente se un server non si riavvia)

Cambiare la porta: `/etc/riftcom/<nome>.env`; la password: `/etc/riftcom/<nome>.password`; poi `sudo systemctl restart riftcom-server@<nome>`.

**Con Docker**: servono Docker **e il suo modulo Compose** (`docker compose version` deve rispondere). Se manca, lo script propone di installarlo su Debian, Ubuntu e Mint; altrove, vedi [la pagina di Docker](https://docs.docker.com/compose/install/linux/).

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install-docker.sh
    sudo bash install-docker.sh

Lo script chiede un nome, una porta e una password, poi mostra l'**impronta digitale** e la **chiave di amministratore** monouso. In seguito:

    sudo riftcom-docker update                (ultima versione; torna la precedente se un server non si avvia)
    sudo riftcom-docker list                  (elenco dei server)
    sudo riftcom-docker stop principale       (fermare)
    sudo riftcom-docker start principale      (avviare)
    sudo riftcom-docker restart all           (riavviare tutti i server)
    sudo riftcom-docker log principale        (seguire il registro)
    sudo riftcom-docker key principale        (nuova chiave di amministratore)
    sudo riftcom-docker password principale   (cambiare la password)
    sudo riftcom-docker port principale 9990  (cambiare la porta UDP)
    sudo riftcom-docker add                   (un server in più)

Le impostazioni sono in `/opt/riftcom/<nome>` e i dati in un volume Docker che né un aggiornamento né una rimozione cancellano.

**Server già avviato a mano** con `docker run`: `sudo riftcom-docker adopt <contenitore>` lo riprende con i suoi dati, la sua porta e la sua password. Poi verifica dall'applicazione: lo script propone di eliminare il vecchio contenitore se tutto funziona, o di rimetterlo in funzione.

**Senza lo script**: parti da [`compose.yaml`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/compose.yaml) e dal suo [`.env.example`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/.env.example). Per aggiornare, nella loro cartella:

    docker compose pull
    docker compose up -d

Attenzione: Docker apre da solo le sue porte, senza passare dalle regole di `ufw`.

**Impostazioni** tramite variabili: `RIFTCOM_PORT`, `RIFTCOM_PASSWORD` o `RIFTCOM_PASSWORD_FILE` (file che contiene la password), `RIFTCOM_NO_PASSWORD=1` (server aperto), `RIFTCOM_LOG_CHAT=1`, `RIFTCOM_DATA` (cartella dei dati).

**Passare da Windows**: installa il server Linux, arresta entrambi, poi copia i file `riftcom_*` dalla cartella dei dati di Windows in quella di Linux, sostituendo i suoi. Il server conserva impronta, canali, ruoli e bannati. Con systemd, restituisci poi i file all'account del server: `sudo chown -R riftcom:riftcom /var/lib/riftcom/<nome>`. Non lasciare in funzione entrambi con la stessa chiave.

### Più server sullo stesso computer

Nell'applicazione server, *Nuovo server* ne aggiunge uno, con il suo nome e la sua porta UDP. Ognuno ha la propria password, i propri posti, canali, ruoli, bannati, registro e chiave di privilegio: essere amministratore o bannato su uno non cambia nulla sull'altro. Puoi partire dai canali e dai ruoli di un server esistente; le persone e i loro ruoli non vengono copiati.

Ogni server si imposta, si arresta e si avvia separatamente. Ricorda di inoltrare **ogni porta UDP** sul tuo router. *Rimuovi questo server…* lo fa sparire dall'applicazione, ma conserva la sua cartella. L'aggiornamento riguarda tutti i server insieme.

### Connettersi con il client

1. Installa **Riftcom**, avvialo e consenti l'accesso al microfono se Windows lo chiede (Impostazioni > Privacy > Microfono > «Consenti alle app desktop di accedere al microfono»).
2. Inserisci l'**indirizzo** del server (`mio-server.com` oppure `192.168.1.42:9987`), il tuo **nickname** e la **password** del server.
3. **Prima connessione**: l'applicazione mostra l'**impronta digitale** del server. **Confrontala con quella che ti ha dato l'amministratore**, poi conferma: viene memorizzata.
   Se in seguito cambia, Riftcom ti avvisa e **non la accetta mai automaticamente**.
4. Per diventare amministratore (o ricevere un ruolo): inserisci la **chiave di privilegio** nell'apposito campo. Funziona una sola volta.

### Installare il client su Android

Servono Android 8 o successivo e un processore a 64 bit (quasi tutti i telefoni dal 2017).

1. Sul telefono, scarica [`riftcom-android.apk`](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk), poi apri il file.
2. Android chiede di **consentire al browser di installare app**: accetta, poi torna indietro. Play Protect può anche avvisare che non conosce l'app: non proviene dal Play Store.
3. Aggiungi il tuo server con il suo indirizzo, poi **confronta l'impronta digitale** mostrata con quella fornita dall'amministratore. Consenti il microfono e le notifiche.

La voce continua a schermo spento. Con *Tieni premuto per parlare*, la notifica di Riftcom apre un grande pulsante, anche sulla schermata di blocco. L'amministrazione del server resta sul PC.

**Suoni**: se il tuo ruolo ha il permesso `soundboard`, la scheda *Suoni* riproduce i file audio del telefono. Tocca una casella per inviarla, toccala di nuovo per fermarla; *Solo per me* non la invia a nessuno. *Modifica* regola il nome, il colore, il volume e chi lo sente: il tuo canale, oppure un canale, un ruolo o una persona a cui sussurrarlo. Questi suoni sono indipendenti da quelli del PC.

**Sussurrare**: tocca una persona o un canale, poi *Sussurra*. Sopra il microfono appare una barra viola: tienila premuta per parlare; il **+** aggiunge persone, canali o ruoli. Quando qualcuno ti sussurra, ti propone di rispondere. Il tuo ruolo deve avere il permesso `whisper`.

Il telefono ha una propria identità: per il server è una persona in più, a cui assegnare i ruoli.

Una scorciatoia del telefono sui **tasti del volume** (torcia o fotocamera con doppia pressione) può non rispondere mentre Riftcom è connesso: Honor e Huawei, per esempio, riservano allora quei tasti alla regolazione dell'audio, come durante una chiamata o con la musica. Torna a funzionare appena esci dal server.

**Aggiornamenti**: l'app chiede a GitHub, all'apertura e al massimo una volta all'ora, se c'è una nuova versione. La segnala in *I miei server* e *Impostazioni*, e non installa nulla senza il tuo consenso. Ha una numerazione propria: vedi il suo [registro delle modifiche](https://github.com/caterkiller2006/riftcom/blob/main/apps/android/CHANGELOG.md) (in francese).

### Server da riga di comando

    set RIFTCOM_PASSWORD=mysecret             (PowerShell: $env:RIFTCOM_PASSWORD="mysecret")
    riftcom-server                            (oppure --no-password per un server aperto; --help per tutto)
    riftcom-server token commissioner         (crea una chiave di privilegio monouso per il ruolo «commissioner»)

Il registro mostra arrivi, partenze, cambi di canale, disattivazione di microfono o cuffie, rifiuti e blocchi (orari in UTC). Il contenuto della chat vi compare solo se avvii il server
con `--log-chat`, e il contenuto dei messaggi privati non vi compare mai.

## Usare il client

### Canali, chat e stato

Clicca su un canale per entrarvi; clic destro per altre azioni. La chat è quella del canale in cui ti trovi. I pulsanti in basso disattivano il microfono e le cuffie (il server
lo vede: accanto al tuo nome compare un'icona). Se un canale è protetto da password, questa viene chiesta all'ingresso (un lucchetto lo indica).
Il **volume di ogni persona** (da 0 a 200%) si regola nell'ispettore, a destra, e viene ricordato su questo computer. Al 200% la si sente circa due volte più forte.

**Suoni degli eventi** (Impostazioni → *Suoni*): ingresso in un canale, arrivo o uscita di qualcuno nel tuo canale, disconnessione e messaggio privato (disattivato all'inizio). Quattro stili a scelta, un volume a parte e il tuo file al posto di qualsiasi suono (5 secondi al massimo). Un gruppo spostato in una volta produce un solo suono, e nulla suona con le cuffie disattivate.
Se qualcuno **ti disattiva dalla sua parte**, vieni avvisato (icona e messaggio); lo sai solo tu, il server non conserva nulla.

**Soundboard** (menu *Soundboard*): una griglia di pulsanti, da 1 × 1 a 8 × 8. Ogni casella ha un nome, un colore, un suono (WAV, MP3… 30 secondi al massimo, o 5 minuti con il permesso `long_sounds`), un volume, un tasto che funziona anche in gioco e la sua **destinazione**: il tuo canale o uno dei tuoi profili Whisper. Il microfono è disattivato durante il suono, a meno che tu non tolga la spunta sulla casella. Un clic su una casella invia il suono; il tasto è facoltativo. *Ascolta solo io* non lo invia a nessuno; *Stop* ferma tutto. Un solo suono alla volta. Con *Modifica* configuri le caselle e puoi esportare o importare la griglia, suoni compresi ma **senza i tasti**. Il menu appare solo se il tuo ruolo ha il permesso `soundboard`. Con il microfono disattivato o silenziato da un amministratore, non puoi inviare nulla.

**Più connessioni insieme**: il pulsante **+**, accanto al nome del server, apre una nuova scheda, verso un altro server o verso lo stesso. Otto schede al massimo. Ogni scheda ha il suo canale e la sua chat. **Il tuo microfono parla solo nella scheda attiva** (quella con il microfono verde); continui a sentire le altre, al volume che scegli in alto a destra. I sussurri e gli annunci mantengono il loro volume normale. Trascina una scheda per cambiare l'ordine. Per cambiare scheda, fai clic su di essa o scegli un tasto (Impostazioni → *Scorciatoie da tastiera*), che funziona anche in gioco. Sussurri e soundboard partono dalla scheda attiva; disattivare il microfono o le cuffie riguarda solo quella. Nelle altre, un altoparlante segnala che qualcuno parla, un punto blu un nuovo messaggio. Microfono e cuffie si disattivano scheda per scheda: l'icona barrata si vede su ogni scheda interessata.

Per connetterti **due volte allo stesso server**, il tuo ruolo deve avere il permesso `double_connection`. Due connessioni al massimo per server. Gli altri ti vedono allora due volte, con un piccolo **2** sulla seconda riga; non senti te stesso. Ogni connessione occupa un posto sul server. Un ban o un silenziamento vale per entrambe; un'espulsione o uno spostamento, solo per la riga interessata. Il server non distingue un computer da due: con questo permesso, la stessa identità può essere usata anche su due computer.

### Modalità di trasmissione, microfono e scorciatoie (Impostazioni)

- **Rilevamento della voce** (soglia regolabile con una barra di livello) oppure **push-to-talk**: un tasto, una combinazione di tasti (fino a 4) o un pulsante del mouse (da 3 a 5).
  Funziona anche con un gioco in primo piano. Se il gioco è eseguito «come amministratore», esegui anche Riftcom come amministratore.
- **Livello del microfono** (da 0 a 300 %) e **riduzione del rumore** (calcolata sul tuo computer, disattivata per impostazione predefinita): anteprima dal vivo durante la regolazione, «Annulla» ripristina lo stato precedente.
- **Cancellazione dell'eco** (disattivata per impostazione predefinita): se ascolti dagli altoparlanti, toglie dal tuo microfono le voci e i suoni riprodotti da Riftcom. Non agisce sull'audio dei giochi o di altri programmi; con le cuffie, lasciala disattivata.
- **Scorciatoie per disattivare il microfono e l'audio (cuffie)**, con un tasto o una combinazione. Una stessa combinazione può servire per una sola azione; i nomi dei tasti seguono il layout della tua tastiera (AZERTY compreso).
- **Riconnessione automatica**: se il server smette di rispondere per 8 secondi, Riftcom riprova da solo (con attese crescenti), ti rimette nel tuo canale con lo stato di microfono e cuffie e si ferma se
  la password o l'identità del server sono cambiate. Il pulsante «Annulla» del banner giallo interrompe i tentativi.

### Nickname, avatar e identità

Clicca sul tuo nome (in basso) per **cambiare nickname** e su «Cambia avatar» nell'ispettore per sceglierne uno (PNG, JPEG o WebP) e inquadrarlo. Si sceglie anche nelle Impostazioni, persino senza essere connessi. L'avatar viene conservato **solo nella memoria del server**
e scompare quando te ne vai. Il nickname digitato nella schermata di connessione ha la precedenza a ogni connessione, a meno che un amministratore te ne abbia imposto uno.

La tua **identità** è una chiave creata al primo avvio: `identity.key`. Porta con sé i tuoi ruoli e dimostra chi sei: **fanne una copia di sicurezza, non condividerla mai**, e copiala per cambiare computer.
Ruoli, ban e nickname imposti sono legati ad essa: cambiare nickname, indirizzo o PC senza di essa non aggira nulla.

### Sussurri e annunci forzati

Menu **Whisper**. Un **profilo** collega un **tasto** (a tua scelta) a dei **destinatari**: utenti, canali o ruoli. Finché tieni premuto il tasto, la tua voce va
a loro **al posto del** tuo canale; torna al canale appena rilasci. Puoi avere 8 profili, ciascuno con un tasto diverso (e diverso da quello del push-to-talk).
- I destinatari sono ricordati tramite **identificatore**: nickname cambiato, canale rinominato, riconnessione… il profilo li segue. Un destinatario assente appare attenuato ma viene conservato. Sono specifici di ogni server.
- Serve il permesso `whisper`. Un **annuncio forzato** richiede inoltre `whisper_forced`: si sente **anche con le cuffie disattivate**, anche se la persona ha disattivato il tuo trasmettitore dalla sua parte,
  e appare come un **banner all'interno dell'applicazione** («Annuncio — Direttore di gara Marc»), mai come una finestra sopra un gioco. Il volume locale di chi parla viene ignorato: l'annuncio si sente almeno al 100%.
- Quando qualcuno ti sussurra, il suo avatar è **circondato dal colore del suo ruolo** nell'elenco e accanto al nome appare un altoparlante (un megafono per un annuncio forzato). Lo vedono solo i destinatari.
- **Scorciatoie**: clic destro su un utente, un ruolo o un canale → «Sussurra a…» per aggiungerlo a un profilo o creare un profilo. **Ctrl + clic** aggiunge una persona alla selezione, **Maiusc + clic** seleziona un intervallo:
  clic destro sulla selezione (o su un canale, per «le persone presenti») per aggiungere tutti in una volta (al massimo 16 destinatari per profilo).
- **Condividere i tuoi profili**: sezione «Condividi i miei profili» del menu Whisper. Il file esportato contiene i nomi, l'opzione «annuncio forzato» e i destinatari **del server attuale**, **mai i tasti**;
  il tuo amico lo importa, sceglie i propri tasti e nulla viene sovrascritto (un nome già usato diventa «Nome (2)»). Utile tra persone dello stesso server.

### Messaggi privati

Doppio clic su un utente, o clic destro → «Invia un messaggio privato…». Ogni conversazione ha la propria **scheda**. Il server **inoltra senza conservare nulla** e non scrive mai il contenuto nel suo registro;
la cronologia vive solo nell'applicazione per la durata della sessione (scompare alla chiusura della scheda, alla disconnessione o al cambio di server).
Per essere onesti: la cifratura va da ogni client al server, **non è end-to-end**: non usarla per nulla che debba restare segreto neppure all'amministratore del server.

### Server Hub

L'elenco dei tuoi server (nome, indirizzo, nickname facoltativo). Per un server si può **ricordare la password**: viene conservata nel **Gestore credenziali di Windows**, mai nelle impostazioni di Riftcom.
Un **server preferito** (stella) può essere raggiunto automaticamente all'avvio. Se il Gestore rifiuta o non trova la password, l'applicazione lo spiega e te la lascia digitare di nuovo.

- **Aggiungere un server dalla schermata di connessione diretta**: il pulsante *Salva questo server nel Server Hub…* apre l'Hub con il modulo già compilato (indirizzo, nickname, password digitata).
  Non viene salvato nulla finché non confermi; la password, se la conservi, va nel Gestore credenziali di Windows.
- **Cambiare server dall'Hub**: «Connetti» è disponibile anche quando sei connesso altrove. Riftcom ti avvisa che ti disconnetterà dal server attuale, poi cambia in un solo passaggio.
- **Ordinare**: trascina una riga verso l'alto o verso il basso. L'ordine viene ricordato.
- **Nome e icona**: l'Hub, le schede e l'elenco dei canali mostrano quelli del server, anche offline per l'Hub. Se dai tu un nome a un server, viene mostrato il tuo. Il banner si nasconde nelle Impostazioni.

### Area di notifica

«Riduci nell'area di notifica» (o, se lo imposti così, il pulsante di chiusura della finestra) nasconde la finestra **senza disconnetterti**: voce, push-to-talk e sussurri continuano a funzionare. Clic destro sull'icona: Apri / Esci.

### Lingua

Impostazioni → Lingua: automatica (lingua di Windows), francese, inglese, spagnolo, italiano o tedesco. Nickname, nomi di canali e ruoli e messaggi **non vengono mai** tradotti.
Altre lingue si aggiungono con un semplice file di dizionario (`ui/lang/`, vedi il README corrispondente nel codice sorgente).

## Ospitare un server

### Ruoli e permessi

Un **ruolo** raggruppa dei permessi e ha una **priorità** (da 1 a 1000; più è alta, più è potente). Regola d'oro: **puoi agire solo su persone o ruoli con una priorità strettamente inferiore alla tua**, e puoi concedere solo
permessi che possiedi tu stesso. Il server decide tutto: l'interfaccia gli invia solo richieste.

| Permesso | Consente |
|---|---|
| `kick` / `ban` | espellere / bandire un'identità |
| `rename_users` | imporre un nickname, rimuovere un avatar |
| `manage_groups` | creare e modificare ruoli, assegnarli, creare chiavi di privilegio |
| `manage_channels` | creare, spostare, eliminare canali, importare / esportare l'elenco |
| `whisper` / `whisper_forced` | sussurrare / fare annunci forzati |
| `bypass_channel_access` | entrare nei canali riservati ad alcuni ruoli |
| `move_users` / `mute_users` | spostare forzatamente / silenziare |
| `edit_welcome` | modificare il messaggio di benvenuto |
| `soundboard` | usare il soundboard: mostrare il suo menu e inviare suoni |
| `long_sounds` | inviare con il soundboard suoni di oltre 30 secondi, 5 minuti al massimo |
| `double_connection` | aprire una seconda connessione allo stesso server, in un'altra scheda |
| `edit_server` | personalizzare il server: nome, icona, banner, numero di posti |
| `reserved_slot` | entrare quando restano solo posti riservati |
| `*` | tutti i permessi, compresi quelli aggiunti in seguito |

- **Diventare amministratore**: la chiave di privilegio del primo avvio. Per dare un ruolo a un'altra persona: Admin Node → *Chiavi e importazione/esportazione*, oppure `riftcom-server token <ruolo>`,
  oppure, una volta assegnato il ruolo, dall'ispettore o con un clic destro. Una chiave (`RFC-…`) è monouso e viene mostrata una sola volta.
- **Darsi dei ruoli**: un amministratore può darsi ruoli di priorità inferiore (piloti, squadra A…) e toglierseli, il che gli permette di usarli nelle liste di sussurro. Non può togliersi il proprio ruolo di amministratore
  né togliere un ruolo a un altro amministratore (aggiungerlo sì).
- **Ruolo mostrato**: accanto a un nickname compare il ruolo con la priorità più alta. A parità, quello che dà più permessi, poi il primo in ordine alfabetico.
- **Nome e colore del ruolo di amministratore**: un amministratore con tutti i permessi può rinominare e ricolorare **qualsiasi** ruolo, compreso il proprio («Ammiraglio», «Capo supremo»…). Priorità e diritti restano bloccati.
- **Colori leggibili**: se il colore di un ruolo è troppo vicino allo sfondo del tema (quasi nero su scuro, pastello su chiaro), il **testo** del suo nome viene schiarito o scurito automaticamente; il punto mantiene il colore reale.
- Esiste sempre almeno un ruolo con tutti i diritti. Eliminare un ruolo lo toglie subito a chi lo aveva, e un ruolo ancora riservato a un canale non può essere eliminato.

### Admin Node (nel client)

La voce **Admin Node** appare solo per chi ha `manage_channels` (scheda *Canali*), `manage_groups` (scheda *Ruoli e permessi*), `ban` (scheda *Bannati*), `edit_welcome` (scheda *Messaggio di benvenuto*), `edit_server` (scheda *Server*). Per aggiungere un canale senza aprirlo: **clic destro** nell'elenco dei canali → «Nuovo canale…», oppure su un canale → «Aggiungi un sottocanale…» (`manage_channels`).
- **Canali**: creare (alla radice o sotto un altro canale, fino a 8 livelli), rinominare, impostare posti e bitrate, spostare su / giù, annidare sotto un canale o estrarre, eliminare, scegliere il **canale di arrivo**,
  riservare a dei ruoli, impostare o rimuovere una password. Le password dei canali sono **memorizzate sotto forma di hash**: nessuno può rileggerle, nemmeno un amministratore. Il numero di un canale eliminato non viene mai riutilizzato.
  Non si può eliminare il canale di arrivo né un canale che ha sottocanali; eliminando un canale, i suoi occupanti vengono mandati nel canale di arrivo.
- **Ruoli**: creare, modificare (nome visualizzato, colore, priorità, permessi), eliminare. Pulsanti «Silenzia / Restituisci la parola» per silenziare i membri di un ruolo.
- **Ban**: elenco (nickname, motivo, autore, data) e «Revoca il ban».
- **Chiavi e importazione/esportazione**: creare una chiave di privilegio per un ruolo; esportare o importare l'elenco dei canali in JSON (vedi sotto).
- **Messaggio di benvenuto** (`edit_welcome`): testo mostrato a ogni persona alla connessione, nella chat o in una finestra da chiudere. `{pseudo}` viene sostituito dal nickname della persona; un testo vuoto rimuove il messaggio. 880 byte al massimo. Non viene mostrato di nuovo dopo una riconnessione automatica.
- **Server** (`edit_server`): il **nome**, l'**icona** e il **banner** che vedono le persone connesse, e il numero di **posti** (da 2 a 512). Alcuni posti possono essere **riservati**: quando restano solo quelli, entrano solo i ruoli con `reserved_slot`. Una doppia connessione e una chiave API occupano un posto ciascuna; ridurre il numero di posti non espelle nessuno. Le immagini vengono ridotte prima dell'invio. Per il banner scegli la parte da mostrare (una cornice cinque volte più larga che alta, idealmente 1200 × 240). Il banner può aprire una pagina web: il suo indirizzo viene mostrato per intero e confermato prima.

### Moderazione: spostare e silenziare

- **Spostare** (`move_users`): seleziona una o più persone (Ctrl / Maiusc + clic), poi «Sposta…», oppure trascinale su un canale, oppure clic destro su un canale → «Sposta qui» / «Sposta un ruolo qui».
  Lo spostamento è **forzato**: password, ruolo richiesto e numero di posti vengono ignorati. Ogni persona viene avvisata.
- **Silenziare** (`mute_users`): una persona, tutti gli occupanti di un canale o tutti i membri connessi di un ruolo. Sentono gli altri e sanno perché non vengono uditi. Il silenzio segue l'**identità**
  (riconnettersi non lo revoca) ma non sopravvive al riavvio del server.
- **Dare o togliere un ruolo a più persone** (`manage_groups`): negli stessi punti (clic destro sulla selezione, su un canale o su una persona). Il server ricontrolla ogni richiesta e ti dice quante persone sono state interessate.
- In ogni caso, le persone di rango pari o superiore vengono ignorate, e il riepilogo lo segnala.

### File del server e modifica manuale

Cartella dei dati: `%APPDATA%\Riftcom Server` (installazione dell'applicazione) oppure `C:\Riftcom\data` (vecchi script). Su Linux: `/var/lib/riftcom/<nome>`, o il volume `/data` con Docker.
- `riftcom_channels.json` — canali (sottocanali in `children`, `max_users`, `bitrate_kbps`, `default_channel`, protezione con `access.password` e `access.groups`).
  Ogni campo sconosciuto viene rifiutato per individuare i refusi; una password scritta in chiaro a mano viene comunque accettata e sottoposta a hash al primo salvataggio dell'applicazione.
- `riftcom_groups.json` — ruoli, priorità, permessi (modificabili dall'Admin Node).
- `riftcom_welcome.json` — messaggio di benvenuto (modificabile dall'Admin Node).
- `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` — nome, posti, link e immagini del server (modificabili dall'Admin Node).
- `riftcom_identities.json` — chi ha quali ruoli, nickname imposti, ban. Può essere modificato **mentre il server è in esecuzione**: viene riletto a ogni modifica, le persone connesse vengono aggiornate subito
  e un JSON non valido lascia lo stato precedente (il registro lo segnala).
- `riftcom_tokens.json` — chiavi di privilegio in sospeso (mai memorizzate in chiaro).
- `server_settings.json` — porta, password del server (**in chiaro**: non condividerla).
- `logs\riftcom_server.log` — il registro del server dell'applicazione, con la data (UTC) su ogni riga. Vedi «Registri» più sotto.
- `servers\2`, `servers\3`… — gli altri server dell'applicazione, con gli stessi file in ogni cartella. Un server rimosso è conservato in `servers\removed-…`.

### Registri

L'applicazione server scrive il proprio registro in `logs\` (nella cartella dei dati). Il pulsante **Apri la cartella dei registri** del pannello di controllo porta direttamente lì.
**La rotazione è automatica**: quando `riftcom_server.log` raggiunge 5 MB diventa `riftcom_server.log.1` (i precedenti scalano); si conservano al massimo 5 archivi e i più vecchi vengono eliminati.
I registri non superano quindi mai i **30 MB** (6 file). Il contenuto della chat e dei messaggi privati non vi compare. Le chiamate all'API sono annotate con il nome della chiave.

### Esportazione / importazione dei canali in JSON

Admin Node → *Chiavi e importazione/esportazione* (permesso `manage_channels`). Il formato è quello di `riftcom_channels.json`, con queste comodità:
- `id` è facoltativo; i canali vengono riconosciuti dal loro **percorso di nomi** (`Gara › Pit A`); un campo mancante assume il valore predefinito; `"default": true` indica il canale di arrivo;
- `access.password` può essere scritta in chiaro (il server ne calcola l'hash); **senza** password nel file, quella precedente viene **mantenuta**; l'esportazione include le password (con hash) solo su richiesta, e una tale esportazione è un segreto;
- i ruoli di accesso (`access.groups`) sono sempre quelli del file e devono esistere;
- **Unisci** crea e aggiorna senza eliminare nulla; **Sostituisci** elimina anche i canali assenti dal file;
- **tutto o niente**: un solo errore e non viene modificato nulla, il messaggio indica dove. Un file pesa al massimo 96 KB.

## Automazione: `riftcom-ctl` e API REST

Per un account «programma» si crea un ruolo (il ruolo `api` esiste per impostazione predefinita su un server nuovo, con il solo permesso `manage_channels`; aggiungi ciò che ti serve) e gli si dà una chiave di privilegio.
**Ogni azione viene ricontrollata dal server** in base ai diritti del ruolo: l'API non ha alcun potere proprio.

### `riftcom-ctl` (riga di comando)

    riftcom-ctl srv.example.com:9987 --password SECRET --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-BBBB-... whoami
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels export channels.json
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels import channels.json --replace
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... token create commissioner

Lo strumento conserva la propria identità in `riftcom_api.key` (proteggila come una password: porta con sé il ruolo). **L'impronta digitale del server va fornita la prima volta** (`--fingerprint`) e non viene mai accettata
automaticamente se cambia. La password può anche arrivare dalla variabile `RIFTCOM_PASSWORD`. Codice di uscita 0 = successo.

### API REST (HTTPS)

**Nell'applicazione server per Windows (consigliato)**: pannello di controllo → scheda **API REST (HTTPS)**.
1. Seleziona *Attiva l'API* (porta TCP 8443 per impostazione predefinita; *Raggiungibile dalla rete* la apre a tutta la rete, altrimenti solo questo computer può usarla), poi *Applica*.
2. L'applicazione si connette da sola al server locale. **Ogni chiave ha la propria connessione**: il suo **nome diventa il suo nickname** sul server e il **ruolo** che scegli ne stabilisce i diritti.
3. *Crea una chiave* per ogni programma chiamante: dagli un nome (ad esempio `sms`) e scegli il suo ruolo (`api` per impostazione predefinita: gestione dei canali e nient'altro). Viene mostrata **una sola volta** (ne viene conservata solo l'impronta digitale) e si può revocare con un clic.
   Per diritti particolari, **crea prima un ruolo** nell'Admin Node (`api_sms`, ad esempio): comparirà poi nell'elenco. Il registro del server riporterà «API “sms” GET /v1/channels -> 200», e l'elenco degli utenti connessi mostrerà «sms» con il suo ruolo.
   Un punto verde accanto a ogni chiave indica che la sua connessione al server funziona; altrimenti viene mostrato il motivo (ruolo eliminato, connessione persa…).
4. Viene mostrata l'**impronta digitale del certificato HTTPS**: i client devono verificarla o fissarla.

Rete aperta: apri anche la porta TCP nel firewall di Windows (l'applicazione gestisce solo la regola UDP della voce). Se la porta TCP è già occupata, viene mantenuta l'impostazione precedente e l'errore viene spiegato.

**Autonomo (`riftcom-api`)**:

    riftcom-server token api                      (chiave di privilegio per la prima connessione del servizio)
    riftcom-api key new my-site                   (chiave API per un programma chiamante, mostrata una sola volta)
    riftcom-api myserver.com:9987 --password SECRET --token RFC-XXXX-... --fingerprint AAAA-BBBB-... --self-signed --listen 127.0.0.1:8443

HTTPS è integrato: `--cert` / `--key` per un certificato esistente (ad esempio Let's Encrypt), oppure `--self-signed` (viene mostrata l'impronta SHA-256: fissala con `curl --pinnedpubkey` o `--cacert riftcom_api_cert.pem`).
Per impostazione predefinita il servizio ascolta solo su `127.0.0.1`; niente HTTP in chiaro. Se la connessione al server Riftcom viene persa, il servizio si arresta: riavvialo con un'attività pianificata.

**Autenticazione**: `Authorization: Bearer RFA-…` a ogni richiesta (altrimenti 401). Una chiave per programma, revocabile; il registro indica quale chiave ha fatto cosa, mai il contenuto delle richieste.

**Percorsi** (JSON; `{id}` = numero del canale; un utente è indicato dal numero di sessione o dall'identificatore esadecimale stabile di 16 caratteri):

| Metodo e percorso | Scopo |
|---|---|
| `GET /v1/me` | i ruoli e i permessi del servizio, versione del server |
| `GET /v1/channels`, `GET /v1/channels/{id}` | canali (albero tramite `parent`, ruoli di accesso, occupanti) |
| `POST /v1/channels` | creare: `name`, `parent` (numero o `null`), `max_users`, `bitrate_kbps`, `password`, `groups` |
| `PATCH /v1/channels/{id}` | modificare (campi facoltativi; `password: null` rimuove la protezione) |
| `POST /v1/channels/{id}/move` | `{ "parent": n \| null, "index": k }` |
| `POST /v1/channels/{id}/default` | canale di arrivo |
| `DELETE /v1/channels/{id}` | eliminare |
| `GET /v1/channels/export[?passwords=true]`, `POST /v1/channels/import[?replace=true]` | elenco JSON completo (stesse regole dell'Admin Node: tutto o niente) |
| `GET /v1/users` | utenti connessi, con i loro ruoli |
| `POST /v1/users/{u}/roles` `{ "role": … }`, `DELETE /v1/users/{u}/roles/{role}` | dare / togliere un ruolo |
| `POST /v1/users/{u}/move` `{ "channel": n }` | spostare |
| `GET /v1/roles`, `POST /v1/roles`, `PATCH /v1/roles/{name}`, `DELETE /v1/roles/{name}` | ruoli (`permissions` visibile con `manage_groups`) |
| `POST /v1/tokens` `{ "role": … }` | chiave di privilegio monouso |

Le «categorie» sono canali che ne contengono altri. Codici: 200/201 successo; 400 richiesta malformata; 401 chiave non valida; 403 diritti insufficienti; 404 sconosciuto; 409 esiste già;
422 valore rifiutato dal server (il messaggio spiega perché); 503/504 server irraggiungibile. I comandi vengono eseguiti **uno alla volta**. Le password dei canali non vengono mai restituite.

    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" https://127.0.0.1:8443/v1/channels
    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
         -d '{"name":"Pit A","parent":7,"max_users":4,"groups":["commissioner"]}' https://127.0.0.1:8443/v1/channels

*Limite noto*: le liste di sussurro sono impostazioni specifiche di ogni client, il server non le conosce: l'API non può né leggerle né modificarle (si condividono tramite esportazione / importazione, vedi sopra).

## Personalizzazione: temi e disposizione

### Disposizione

- **Menu sinistro ridotto a icone**: pulsante «Comprimi il menu» in fondo al menu (lo stesso pulsante lo riapre).
- **Pannello destro (ispettore) nascondibile**: pulsante a destra della barra superiore.
- **Ridimensionare con il mouse**: trascina il bordo tra menu e contenuto, tra elenco dei canali e chat, e tra chat e ispettore. **Doppio clic**: dimensione originale.
  Da tastiera: seleziona un divisore (Tab), poi le frecce sinistra / destra (Maiusc: passo maggiore). Trascinando il menu sotto i 130 px, si riduce a icone.

Queste scelte vengono ricordate sul computer.

### Temi

Impostazioni → **Tema**, con anteprima immediata («Annulla» torna al tema salvato). Sono forniti quattro temi: **Riftcom sombre** (originale), **Cendre** (grigio tenue, blu acciaio), **Indigo** (antracite, accento indaco) e **Clair** (chiaro). I nomi dei temi non vengono tradotti.
I colori di stato (verde connesso, ambra avviso, rosso errore) mantengono il loro significato in ogni tema.

**Creare un tema** (basta un editor di testo: nessuno strumento, nessuna compilazione):

1. Impostazioni → **Cartella dei temi** (oppure, a mano, la cartella `themes` accanto a `settings.json`, in `%APPDATA%\Riftcom`).
2. Creaci dentro una cartella (lettere minuscole, cifre, `-` o `_`; ad esempio `mio-tema`) contenente:
   - `theme.css` — i colori (usa come modello `themes/riftcom-sombre/theme.css`, fornito con l'applicazione);
   - `theme.json` (facoltativo): `{ "name": "Il mio tema", "author": "Io", "scheme": "dark" }` (`scheme`: `dark` oppure `light`, per caselle di controllo, menu e barre di scorrimento nativi).
3. Riapri le Impostazioni: il tema compare nell'elenco.

`theme.css` ridefinisce variabili in `:root`. Un colore si scrive come **tre numeri «R G B»** separati da spazi (`--accent: 88 101 242;`). Ogni variabile non ridefinita mantiene il valore del tema originale.

| Variabile | Scopo |
|---|---|
| `--bg-base`, `--bg-surface`, `--bg-elevated`, `--bg-hover` | sfondo della pagina, di pannelli e barre, degli elementi in rilievo (campi, schede), al passaggio del mouse |
| `--border-subtle`, `--border-strong` | bordi sottili / marcati |
| `--text-1`, `--text-2`, `--text-2b`, `--text-3`, `--text-4`, `--text-5` | testo, dal più forte al più discreto; `--level-off`: barra di livello spenta |
| `--accent` | pulsanti pieni; `--accent-soft`: tinte (sfondi chiari, bordi, aloni); `--accent-text`, `--accent-text-hi`: testo di accento; `--on-accent`: testo sopra l'accento |
| `--ok`, `--err`, `--warn`, `--violet` (e la variante `-hi`) | tonalità di testo degli stati (verde, rosso, ambra, viola) |
| `--font-sans`, `--font-mono` | caratteri |
| `--nav-w`, `--list-w`, `--insp-w` | larghezze iniziali di menu, elenco dei canali e ispettore |

`theme.css` può contenere anche qualsiasi regola CSS per andare oltre (vedi l'ultima regola del tema Indigo, che rende pieno il pulsante di navigazione attivo).

**Sicurezza**: un tema è CSS, mai codice: non può eseguire script né connettersi a Internet. Può però cambiare l'aspetto di qualsiasi elemento:
**installa solo temi di persone di cui ti fidi**.

## File da salvare

| File | Dove | Perché |
|---|---|---|
| `identity.key` | `%APPDATA%\Riftcom` (client) | la tua identità e i tuoi ruoli. **Non condividerla mai.** Per cambiare PC, copiala. |
| `riftcom_server.key` | cartella dei dati del server | l'identità del server: senza di essa, ogni client vede un'**impronta digitale diversa** e le identità (ruoli, ban) non vengono più riconosciute. **Fanne una copia, non condividerla mai.** |
| `riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_welcome.json`, `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` | cartella dei dati del server | canali, ruoli, chi ha cosa, ban, messaggio di benvenuto, nome e immagini del server. |
| `riftcom_api_<nome>_<…>.key` | cartella dei dati del server | identità di ogni chiave API dell'applicazione server (porta con sé il suo ruolo: è segreta; viene eliminata quando la chiave viene rimossa). `riftcom_api.key` è quella usata da `riftcom-ctl` / `riftcom-api` autonomo. |
| `settings.json`, `known_servers.txt`, `volumes.json`, `sounds\`, `soundboard.json`, `soundboard\` | `%APPDATA%\Riftcom` (client) | impostazioni, impronte digitali attendibili e volume scelto per ogni persona; suoni personali; griglia e suoni del soundboard. Nessuna password vi è memorizzata. |

La disinstallazione **non elimina mai** queste cartelle.

## Sicurezza

**Cosa è protetto**
- Voce, nickname e password sono **cifrati e autenticati** (ChaCha20-Poly1305), con chiavi per sessione e **forward secrecy**: una registrazione del traffico resta illeggibile anche se la chiave del server dovesse trapelare in seguito.
- L'**impersonificazione del server** viene rilevata grazie all'impronta digitale fissata; la password viene inviata solo dopo la verifica.
- I pacchetti falsificati, rinviati o di origine sconosciuta vengono ignorati. Tentativi di password: indirizzo bloccato per 60 secondi dopo 5 errori. Il server non risponde mai ai pacchetti non validi e le sue risposte sono più piccole delle richieste (nessuna amplificazione).
- Nessuna password del server viene scritta nelle impostazioni del client; quelle che scegli di ricordare vanno nel Gestore credenziali di Windows. Le password dei canali sono sottoposte a hash (PBKDF2-SHA256).

**Cosa non è (ancora) protetto**
- Un osservatore della rete può intuire *quando* qualcuno parla e le dimensioni dei pacchetti (inerente a Opus a bitrate variabile).
- Alla primissima connessione, se l'impronta digitale non viene confrontata, un attaccante attivo presente in quel preciso momento può inserirsi: **confronta sempre l'impronta digitale**.
- I messaggi privati non sono cifrati end-to-end (vedi sopra).
- Il decodificatore Opus è `unsafe-libopus` (la libopus ufficiale tradotta in Rust: stesso flusso audio, nulla da installare). È previsto il passaggio alla libopus originale prima di una diffusione ampia.
- L'applicazione server conserva la password del server **in chiaro** in `server_settings.json`: proteggi quella cartella.

## Versioni e aggiornamenti

- Numerazione `0.<tappa>.<correzione>`. Il **protocollo di rete** ha un proprio numero (oggi 10): un client e un server si capiscono solo se coincide.
- Di fronte a un'altra versione, l'applicazione mostra «server troppo vecchio: aggiornalo» o «server più recente: aggiorna il tuo client» invece di restare in silenzio.
- **Aggiorna sempre il server prima dei client.** La versione del client è mostrata sotto il logo (al passaggio del mouse: versione del protocollo), quella del server nell'intestazione.
- Per aggiornare, fai clic su *Aggiorna* nel client (dalla 0.27.0) o nell'applicazione server (dalla 0.28.0), oppure esegui il nuovo installer: i tuoi dati non vengono toccati.
- **Avviso di nuova versione**: all'avvio (al massimo una volta all'ora), poi una volta al giorno finché resta aperto, il client chiede a GitHub qual è l'ultima versione pubblicata.
  Se è più recente, un **banner all'interno dell'applicazione** (mai una finestra sopra il tuo gioco) propone *Aggiorna*, *Ignora questa versione* o *Più tardi*.
  Su Windows, *Aggiorna* scarica l'installer, ne verifica la firma, poi chiude, installa e riavvia l'applicazione. Se sei connesso a un server, nulla viene interrotto finché non fai clic su *Installa e riavvia*. In caso di errore, il pulsante *Scarica* apre la pagina della versione.
  Non viene inviata alcuna informazione su di te e nulla viene installato senza il tuo consenso. Impostazioni → *Avvisami quando è disponibile una nuova versione* per disattivarlo, o *Controlla ora* per provarlo su richiesta. La risposta si apre in una finestra dell'applicazione.
- **Anche l'applicazione server avvisa**: un banner in cima al pannello di controllo (*Aggiorna* / *Ignora questa versione* / *Più tardi*). Una volta scaricato e verificato l'installer, mostra **quante persone sono connesse** e attende la tua conferma prima di interrompere il server; se non c'è nessuno, installa subito. Il server si riavvia da solo, poi i client si riconnettono. Poiché il server funziona per settimane senza essere aperto, ricontrolla ogni ora se è passato un giorno dall'ultima chiamata a GitHub. La casella è nelle impostazioni del pannello e si applica subito, senza riavviare il server. Il server da riga di comando non controlla nulla.
- Vieni da **OpenVox** (il vecchio nome del progetto)? Al primo avvio, Riftcom **copia** (senza eliminare nulla) identità, impostazioni, server noti e, lato server, chiave, canali, ruoli e identità: impronta digitale e ruoli vengono mantenuti.
  Gli installer disinstallano OpenVox. Quando tutto funziona, puoi eliminare a mano `%APPDATA%\OpenVox` e `%APPDATA%\OpenVox Server` (prima conserva `identity.key` e `openvox_server.key`).

## Risoluzione dei problemi

- **Nessuno riesce a connettersi al server**: firewall (regola UDP di Riftcom Server; pulsante «Ripara la regola»), inoltro delle porte del router, porta corretta, password corretta. Il registro del server dice perché un client viene rifiutato.
- **«Non sento nulla» / «nessuno mi sente»**: scegli il dispositivo giusto nelle Impostazioni, verifica che Windows consenta il microfono e che la soglia della voce non sia troppo alta (la barra verde deve superare il segno arancione).
- **Il push-to-talk non funziona in un gioco**: esegui Riftcom come amministratore se lo è il gioco.
- **L'antivirus segnala l'installer del server** («Trojan» o simili): è un *falso positivo*, comune per un programma nuovo non firmato che apre il firewall, parte con Windows e non ha finestra. Riftcom non usa né PowerShell né comandi codificati.
  Puoi segnalare il file a Microsoft (<https://www.microsoft.com/wdsi/filesubmission>, «Software developer») o escludere `%LOCALAPPDATA%\Riftcom Server`. La vera soluzione è firmare l'eseguibile.
- **La password ricordata non funziona**: l'applicazione ti dice se il Gestore credenziali di Windows la rifiuta o non trova nulla; digita di nuovo la password.
- **«Impronta digitale diversa»**: il server è cambiato (reinstallato senza il suo `riftcom_server.key`) oppure qualcuno sta intercettando. Accetta solo dopo aver verificato con l'amministratore; devi digitare `SOSTITUISCI` per confermare.

## Compilare dal codice sorgente

Requisiti (Windows): Rust, strumenti di compilazione C++ di Visual Studio, `cargo install tauri-cli --locked` (WebView2 è incluso in Windows 11).

    cargo test                                        (test dell'intero progetto)
    cargo build --release -p riftcom-server           (server da riga di comando)
    docker build -t riftcom-server .                  (immagine Docker del server)
    cd apps\desktop        && cargo tauri build       (installer del client: src-tauri\target\release\bundle\nsis\)
    cd apps\server-desktop && cargo tauri build       (installer del server)

Struttura: `crates/protocol` (messaggi, cifratura), `crates/server`, `crates/client`, `crates/app` (motore dell'applicazione desktop, senza interfaccia), `crates/api` (`riftcom-api`),
`apps/desktop` e `apps/server-desktop` (applicazioni Tauri 2, interfaccia web in `ui/`). Ogni applicazione ha la propria cartella `target`.
Per aggiungere un tema integrato: crea `apps/desktop/ui/themes/<id>/` (stessi file) e aggiungilo a `ui/themes/themes.js`; ricompilare `ui/tailwind.css` (`npm run build:css`) serve solo se si aggiungono nuove classi Tailwind.
Le intestazioni di rete e le etichette di cifratura conservano volutamente il vecchio nome interno «OpenVox»: cambiarle romperebbe le identità esistenti.
