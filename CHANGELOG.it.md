# Registro delle modifiche

Numerazione: `0.<tappa>.<correzione>`. Il numero di **protocollo** di rete è indipendente: un client e un server si capiscono solo se coincide.
Quando il protocollo cambia, **aggiorna il server prima dei client**. La guida completa è nel `README`.

## 0.37.0 — cancellazione dell'eco con gli altoparlanti (protocollo 10, invariato)

- **Cancellazione dell'eco** (Impostazioni, disattivata per impostazione predefinita): se ascolti dagli altoparlanti, il tuo microfono non rimanda più agli altri le voci e i suoni riprodotti da Riftcom.
- Non agisce sull'audio dei giochi o di altri programmi. Con le cuffie, lasciala disattivata.
- Il server non cambia.

## 0.36.3 — fine della ripresa di un server Docker (protocollo 10, invariato)

- **Server Docker**: alla fine di `riftcom-docker adopt`, lo script ti lascia verificare, poi propone di eliminare il vecchio contenitore se tutto funziona, o di rimetterlo in funzione. I dati non vengono mai cancellati.
- Nulla cambia nelle applicazioni Windows.

## 0.36.2 — Docker Compose installato dallo script (protocollo 10, invariato)

- **Server Docker**: quando manca Docker Compose, rispondere «y» ora lo installa davvero. La risposta veniva ignorata.
- Nulla cambia nelle applicazioni Windows.

## 0.36.1 — script per Docker (protocollo 10, invariato)

- **Server Docker**: un solo script, `install-docker.sh`, installa, aggiorna, ferma, avvia e configura i server. In seguito si chiama `riftcom-docker`.
- **Docker Compose** è ora necessario. Se manca, lo script propone di installarlo su Debian, Ubuntu e Mint.
- **Server già avviato a mano**: `riftcom-docker adopt <contenitore>` lo riprende con i suoi dati.
- Nulla cambia nelle applicazioni Windows.

## 0.36.0 — inquadratura delle immagini e ruolo mostrato (protocollo 10, invariato)

- **Inquadratura**: un avatar o l'icona di un server si inquadra prima dell'invio, come il banner.
- **Immagine intera**: un avatar, un'icona o un banner si può ridurre fino a vederlo per intero. Lo spazio vuoto è riempito dall'immagine stessa, sfocata.
- **Avatar nelle Impostazioni**: si sceglie senza essere connessi.
- **Ruolo mostrato**: quando più ruoli hanno la stessa priorità, viene mostrato quello che dà più permessi, poi il primo in ordine alfabetico. Non dipende più dall'ordine di assegnazione. **Il server deve essere aggiornato.**

## 0.35.0 — suoni lunghi nel soundboard (protocollo 10, invariato)

- **Nuovo permesso** `long_sounds` (*Suoni lunghi*): i ruoli che lo hanno inviano suoni fino a 5 minuti, per esempio un inno prima di una gara. Senza, il limite resta di 30 secondi. I ruoli con tutti i permessi lo hanno già.
- **Aggiorna prima il server**, poi i client che inviano questi suoni. Chi ascolta non deve fare nulla.

## 0.34.3 — nuove versioni annunciate prima (protocollo 10, invariato)

- **Nuova versione**: il client e l'applicazione server la cercano a ogni apertura (al massimo una volta all'ora), poi una volta al giorno finché restano aperti. Prima, l'avviso poteva arrivare il giorno dopo.

## 0.34.2 — risposta visibile al controllo manuale (protocollo 10, invariato)

- **Controllo manuale degli aggiornamenti** (client e applicazione server): una nuova versione viene annunciata in una finestra dell'applicazione. Prima, il banner appariva in alto, fuori dalla vista. Il controllo automatico mantiene il suo banner discreto.

## 0.34.1 — schede più chiare, doppio clic (protocollo 10, invariato)

- Schede: microfono e cuffie disattivati si vedono su ogni scheda, anche se non è quella visualizzata.
- Doppio clic su una persona: apre i suoi messaggi privati.
- Interfaccia in inglese, spagnolo, italiano e tedesco: i permessi dei ruoli, le scorciatoie combinate e i dettagli dei canali ora sono tradotti.

## 0.34.0 — server Linux (protocollo 10, invariato)

- **Server Linux** per VPS, Raspberry Pi o PC (x86_64 e ARM a 64 bit), da installare con un solo script. Funziona come servizio, si riavvia con la macchina e può ospitare più server.
- **Immagine Docker**, con un esempio pronto all'uso per due server.
- **`riftcom-server`**: una sola cartella dei dati (`--data`), impostazioni tramite variabili d'ambiente, password in un file e arresto pulito.
- I file sono gli stessi di Windows: un server può passare dall'uno all'altro conservando la sua impronta.
- Nulla cambia nelle applicazioni Windows. L'API REST per Linux arriverà più avanti.

## 0.33.1 — schede e server ordinabili (protocollo 10, invariato)

- **Schede**: trascina una scheda per spostarla. Il tasto «scheda successiva» segue questo nuovo ordine.
- **Server Hub**: trascina una riga per cambiare l'ordine dei tuoi server. Viene ricordato da un avvio all'altro.
- Sul lato server non cambia nulla.

## 0.33.0 — personalizzazione e più server (protocollo 10, invariato)

- **Personalizzazione**: dai al tuo server un nome, un'icona e un banner, nella nuova scheda *Server* dell'Admin Node. Tutti li vedono subito, al posto dell'indirizzo.
- **Il client ricorda** l'icona e il nome di ogni server: il Server Hub li mostra anche offline. Quando un server cambia icona, la nuova sostituisce la vecchia.
- **Numero di posti** regolabile da 2 a 512, con posti riservati se vuoi.
- **Nuovi permessi** `edit_server` (personalizzare) e `reserved_slot` (usare i posti riservati). I ruoli con tutti i permessi li hanno già.
- **Più server** nella stessa applicazione, ognuno con la propria porta, password, canali, ruoli e bannati. Il tuo server attuale non cambia: diventa il primo dell'elenco.
- **Server pieno**: una chiave di privilegio non va più persa se tutti i posti sono occupati.
- Aggiorna il **server** e poi i client. Le versioni precedenti si connettono ancora, senza vedere la personalizzazione.

## 0.32.0 — schede, più server insieme (protocollo 10, invariato)

- **Schede**: apri altre connessioni con il pulsante **+**, fino a otto, verso altri server o verso lo stesso. Ogni scheda ha il suo canale e la sua chat.
- **Microfono automatico**: parla solo nella scheda attiva e tace nelle altre, che continui a sentire a un volume regolabile. Un clic o un tasto, anche in gioco, passa dall'una all'altra.
- **Indicatori** nelle altre schede: qualcuno parla, ti sussurra o ti ha scritto.
- **Nuovo permesso** `double_connection`: connettersi due volte allo stesso server, in due canali. Un piccolo **2** indica la seconda connessione. I ruoli con tutti i permessi lo hanno già.
- Dopo un'interruzione, ogni scheda riprende il suo posto senza lasciare un «fantasma».
- Aggiorna prima il **server** per la connessione doppia. I server diversi funzionano subito.

## 0.31.0 — soundboard (protocollo 10, invariato)

- **Soundboard**: una griglia di suoni da lanciare con un clic o un tasto, anche in gioco. Scegli il numero di righe e colonne e, per ogni casella, nome, colore, file (30 secondi al massimo), volume e destinazione: il tuo canale o un profilo Whisper.
- **Nuovo permesso** `soundboard`: il menu appare solo per i ruoli che lo hanno. I ruoli con tutti i permessi lo hanno già.
- **Microfono disattivato durante il suono**, regolabile per ogni casella. *Ascolta solo io* permette di provare senza disturbare, e *Stop* ferma tutto.
- **Condivisione**: esporta la tua griglia con i suoni o importa quella di qualcun altro. I tasti non vengono condivisi.
- Aggiorna prima il **server**: senza, il permesso non esiste e il menu resta nascosto. I client più vecchi sentono i suoni senza aggiornamento.

## 0.30.0 — messaggio di benvenuto e suoni (protocollo 10, invariato)

- **Messaggio di benvenuto**: scrivi nell'Admin Node un testo mostrato a ogni connessione, nella chat o in una finestra. `{pseudo}` diventa il nickname della persona.
- **Nuovo permesso** `edit_welcome` per scegliere quali ruoli possono modificarlo. I ruoli con tutti i permessi lo hanno già.
- **Suoni** quando entri in un canale, quando qualcuno arriva o se ne va, alla disconnessione e, se vuoi, per i messaggi privati. Quattro stili, volume a parte e i tuoi file se preferisci.
- **Niente raffiche**: cinquanta persone spostate in una volta producono un solo suono. Con le cuffie disattivate, nessun suono.
- Aggiorna il **server** e poi i client per avere il messaggio di benvenuto. I client più vecchi si connettono ancora, senza vederlo.
- **Icona bianca corretta**: dopo una disinstallazione e una nuova installazione, la barra delle applicazioni mostra di nuovo l'icona di Riftcom. In quel caso va fissata di nuovo; un aggiornamento con un clic la mantiene.
- **Installer**: sopra una versione precedente, ora propone di installare direttamente la nuova, senza disinstallare. Impostazioni e icona fissata vengono conservate.

## 0.29.1 — volume per persona (protocollo 10, invariato)

- **Volume per persona più efficace**: al 200% la persona si sente circa due volte più forte (+10 dB invece di +6).
- **Niente più saturazione**: un limitatore trattiene i picchi invece di tagliarli, anche quando più persone parlano forte insieme.
- **Volume ricordato** per ogni persona e ogni server, anche dopo una riconnessione, un riavvio o un cambio di nickname. Una persona impostata allo 0% è segnalata nell'elenco.
- Annunci forzati: si sentono almeno al 100% e mantengono un volume che hai aumentato.

## 0.29.0 — sussurri visibili e finestre piccole (protocollo 10, invariato)

- **Si vede chi ti sussurra**: il suo avatar è circondato dal colore del suo ruolo, con un altoparlante accanto al nome, o un megafono per un annuncio forzato. Lo vedono solo i destinatari del sussurro.
- **Aggiungere un canale con il clic destro** dalla finestra principale: nell'elenco dei canali (*Nuovo canale…*) o su un canale (*Aggiungi un sottocanale…*), per chi può gestire i canali.
- **Admin Node** appare ormai solo per le persone che hanno permessi di amministrazione.
- **Finestre piccole**: la chat mantiene sempre una larghezza utilizzabile, le colonne si restringono da sole e poi riprendono la larghezza scelta; niente più testi sovrapposti né pulsante *Invia* che scompare.

## 0.28.1 — manutenzione (protocollo 10, invariato)

- **Applicazione server**: i pulsanti in fondo al pannello di controllo sono allineati e raggruppati; *Esci* è separato.
- Chiavi API: il campo del nome della chiave, schiacciato e quasi invisibile, ha ritrovato il suo spazio.

## 0.28.0 — aggiornamento del server con un clic (protocollo 10, invariato)

- **Applicazione server: l'aggiornamento si installa dal pannello di controllo.** Il banner propone *Aggiorna*: il download avviene mentre il server funziona, poi l'applicazione si installa e si riavvia insieme al server.
- **Nessuno viene disconnesso senza la tua conferma**: il banner indica quante persone sono connesse e attende che tu faccia clic su *Installa e riavvia*. Se non c'è nessuno, l'installazione è immediata. I client si riconnettono poi da soli.
- Stessa protezione del client: un installer con firma o versione non corrispondente viene rifiutato.
- Per l'applicazione server, questa versione si installa ancora a mano; le successive richiederanno un clic.

## 0.27.1 — manutenzione (protocollo 10, invariato)

- Prima versione proposta dall'aggiornamento con un clic ai client 0.27.0. Nell'uso non cambia nulla.
- I test del server sono isolati da un'eventuale vecchia installazione di OpenVox sullo stesso PC.

## 0.27.0 — aggiornamento con un clic (protocollo 10, invariato)

- **Client Windows: l'aggiornamento si installa dall'applicazione.** Il banner propone *Aggiorna*: il download avviene in background, poi l'applicazione si chiude, si installa e si riavvia. Se sei connesso a un server, attende che tu faccia clic su *Installa e riavvia*.
- **Aggiornamenti firmati**: un installer con firma o versione non corrispondente viene rifiutato. In caso di errore, il pulsante apre la pagina di download, come prima.
- Questa versione va ancora installata a mano; le successive richiederanno un clic. L'applicazione server continua soltanto ad avvisare.

## 0.26.0 — spagnolo, italiano e tedesco (protocollo 10, invariato)

- **Tre nuove lingue** per il client e l'applicazione server: spagnolo, italiano e tedesco (Impostazioni → Lingua). Sono traduzioni automatiche: una revisione da parte di madrelingua è benvenuta.
- Il README e questo registro sono disponibili in queste lingue; gli installer propongono la pagina nella lingua di Windows (anche la procedura guidata dell'installer è in queste lingue). Anche il menu dell'icona è tradotto.
- Per confermare il cambio di un'impronta digitale viene accettata la parola mostrata nella lingua attuale (REEMPLAZAR, SOSTITUISCI, ERSETZEN…), oltre a REMPLACER e REPLACE.

## 0.25.6 — avviso di versione (protocollo 10, invariato)

- Il controllo «una volta al giorno» non viene più segnato come eseguito quando GitHub non ha risposto o non era ancora stata pubblicata alcuna versione: un errore non blocca più l'avviso per 23 ore. Il client ricontrolla inoltre ogni ora.

## 0.25.5 — applicazione server (protocollo 10, invariato)

- **L'applicazione server avvisa delle nuove versioni**: banner nel pannello di controllo (Scarica / Ignora questa versione / Più tardi), controllato al massimo una volta al giorno (il server ricontrolla ogni ora perché resta aperto a lungo), casella e pulsante «Controlla ora».

## 0.25.4 — presentazione su GitHub (protocollo 10, invariato)

- README: logo, badge, schermate (in francese e inglese) e un elenco di funzionalità in cima alla pagina GitHub; questo blocco non è incluso nelle pagine installate con l'applicazione.

## 0.25.3 — documentazione (protocollo 10, invariato)

- `deploy/windows`: guida e script di installazione resi generici (nessun riferimento a un particolare host o server).

## 0.25.2 — script di distribuzione (protocollo 10, invariato)

- **`deploy/windows`**: lo script di installazione cercava ancora il vecchio prefisso della chiave (`OVX-`) e quindi non mostrava mai la chiave di privilegio amministratore del primo avvio (`RFC-…`); corretto. Il registro viene messo da parte oltre i 5 MB. La guida è aggiornata (rimossa la sezione sul vecchio protocollo, rimandi all'applicazione server e alla pagina delle versioni).

## 0.25.1 — repository GitHub (protocollo 10, invariato)

- L'avviso di nuova versione interroga ora il repository `caterkiller2006/riftcom`. `.gitignore` esclude anche i collegamenti `.lnk`.

## 0.25.0 — pubblicazione (protocollo 10, invariato)

- **Progetto pronto per GitHub**: licenza MPL-2.0 (`LICENSE`), `SECURITY.md`, `CONTRIBUTING.md`, modelli per le segnalazioni, `.gitignore` (che tiene fuori chiavi e impostazioni locali).
- **GitHub Actions**: test a ogni modifica (`ci.yml`); per ogni tag `vX.Y.Z` vengono costruiti e pubblicati gli installer Windows del client e dell'applicazione server (`release.yml`).
- **Client: avviso di nuova versione** — banner all'interno dell'applicazione (Scarica / Ignora questa versione / Più tardi), controllato al massimo una volta al giorno, regolabile e verificabile su richiesta nelle Impostazioni. L'aggiornamento automatico con un clic arriverà in seguito.

## 0.24.3 — installer (protocollo 10, invariato)

- **L'icona fissata nella barra delle applicazioni sopravvive agli aggiornamenti** (client e applicazione server): l'installer mette da parte il collegamento fissato prima di disinstallare la vecchia versione, poi lo rimette. La protezione vale a partire dal *prossimo* aggiornamento (il disinstallatore della vecchia versione deve conoscerla).

## 0.24.2 — correzioni e miglioramenti (protocollo 10, invariato)

**Applicazione server**
- **Una chiave API = una propria identità**: il suo **nome diventa il suo nickname** sul server e ne scegli il **ruolo** alla creazione (il ruolo «api» non è più obbligatorio). Più API si distinguono nei registri e nell'elenco degli utenti connessi.
  Un punto indica se la connessione di ciascuna chiave funziona. Per diritti particolari, crea prima un ruolo nell'Admin Node.
- **Le chiamate all'API sono nel registro del server**, con il nome della chiave.
- **Registri su disco con rotazione** (`logs\`, 5 MB per file, al massimo 6 file, cioè 30 MB) e un pulsante **Apri la cartella dei registri**.
- Le chiavi API create in precedenza continuano a funzionare (ruolo «api»; si riconnettono con il loro nome come nickname).

**Client**
- **Connessione diretta**: pulsante *Salva questo server nel Server Hub…*, che apre l'Hub con il modulo compilato.
- **La barra audio in basso (microfono, cuffie, soglia, volume, disconnessione) resta visibile in tutte le pagine**: Whisper, Server Hub e Admin Node.
- **Elenco dei canali**: gli utenti sono ordinati in base al peso del loro ruolo più alto (un amministratore sopra un pilota), poi in ordine alfabetico.
- **Server Hub**: puoi connetterti a un altro server senza tornare al client vocale; un avviso indica che ti disconnette da quello attuale.

## 0.24.1 — correzione (protocollo 10, invariato)

- **Menu compresso: logo e icone corretti** (il logo non è più deformato, le icone sono centrate nella loro evidenziazione; il badge dei messaggi privati è mantenuto).
- **Inglese: confermare un'impronta digitale cambiata** accettava solo «REMPLACER» anche se la schermata chiedeva «REPLACE»: ora vengono accettate entrambe.
- **Documentazione**: README e registro delle modifiche riscritti, in francese e in inglese. Gli installer li copiano accanto al programma (pagine HTML) e propongono di aprirli al termine dell'installazione.

## 0.24.0 — tappa 24 (protocollo 10, invariato)

**Disposizione regolabile**
- Il menu sinistro può essere **ridotto a icone**; il pannello destro (ispettore) può essere **nascosto**.
- **I divisori si possono trascinare con il mouse** (menu, elenco dei canali, ispettore); doppio clic = dimensione originale; frecce della tastiera; le scelte vengono ricordate.

## 0.23.1 — correzione (protocollo 10, invariato)

- **Corretto: i colori dei ruoli, i rientri e i punti erano scomparsi** nell'Admin Node e altrove (un effetto collaterale tecnico dei temi).
- **Nome e colore del ruolo di amministratore modificabili**: un ruolo con tutti i permessi può rinominare e ricolorare qualsiasi ruolo, compreso il proprio («Ammiraglio», «Capo supremo»…).
  Priorità e diritti restano bloccati; il server rifiuta tutto il resto.
- Aggiorna il server per usufruire della ridenominazione dei ruoli.

## 0.23.0 — tappa 23 (protocollo 10, invariato)

**Temi**
- Quattro temi integrati (**Riftcom sombre**, **Cendre**, **Indigo**, **Clair**), scelti nelle Impostazioni con anteprima immediata.
- **Temi personalizzati**: una cartella con un file `theme.css`, senza strumenti e senza ricompilazione; pulsante «Cartella dei temi» nelle Impostazioni. Guida nel README.
- **Colori dei ruoli sempre leggibili**: il testo di un ruolo quasi nero (o quasi bianco, o pastello) viene schiarito o scurito in base al tema; il punto mantiene il colore reale.

## 0.22.0 — tappa 22 (protocollo 10, invariato)

- **Selezionare più persone**: Ctrl + clic (aggiungi / rimuovi) e Maiusc + clic (intervallo).
- **Sussurri**: aggiungere una selezione o un canale (i suoi occupanti) a un profilo, o creare un profilo con queste persone (al massimo 16 destinatari).
- **Ruoli in blocco**: dare o togliere un ruolo a una selezione, agli occupanti di un canale o a una singola persona, con un riepilogo.

## 0.21.0 — tappa 21 (protocollo 10, invariato)

- **API REST integrata nell'applicazione server**: scheda «API REST (HTTPS)» nel pannello di controllo (attivazione, porta, accesso alla rete, chiavi API create e revocate con un clic,
  impronta digitale del certificato). Si riavvia con il server e si assegna da sola il ruolo `api`. `riftcom-api` resta disponibile come programma autonomo.

## 0.20.0 — tappa 20 (protocollo 10, invariato)

- **Messaggi privati**: viene mostrato l'avatar dell'altra persona.
- **Tasti**: i nomi seguono il vero layout della tastiera (AZERTY compreso: «&», «é», «!»…); si possono usare più tasti (Pausa, Bloc Num, tasti multimediali…).
- **Password ricordata**: niente più errori silenziosi (il Gestore credenziali di Windows viene riletto dopo il salvataggio e i problemi vengono spiegati).
- **Riduzione del rumore** (opzione nelle Impostazioni, calcolo locale, disattivata per impostazione predefinita).

## 0.19.0 — tappa 19 (protocollo 10, invariato)

- **API REST su HTTPS: `riftcom-api`**: canali, utenti, ruoli, chiavi di privilegio, esportazione / importazione; chiavi API revocabili; il server ricontrolla ogni azione.
- **Condivisione dei profili di sussurro**: esportazione e importazione (senza i tasti).

## 0.18.0 — tappa 18 (protocollo 10)

- **Il progetto diventa Riftcom**: nuovo nome, nuove icone. I dati della precedente installazione vengono **copiati** al primo avvio (identità, server noti, impostazioni;
  lato server: chiave, canali, ruoli, identità). Gli installer disinstallano OpenVox senza toccare i dati.
- **Scorciatoie combinate** (fino a 4 tasti) per push-to-talk e sussurri; nuove scorciatoie **Disattiva il microfono** e **Disattiva l'audio**.
- **Un amministratore può darsi dei ruoli** di priorità inferiore alla sua.
- **Chiavi di privilegio dall'applicazione** (Admin Node › Chiavi e importazione/esportazione).
- **Esportazione / importazione dei canali in JSON**, unione o sostituzione, tutto o niente.
- **`riftcom-ctl`**: strumento da riga di comando per automatizzare un server; ruolo `api` per impostazione predefinita.
- Protocollo 10: ricompila insieme server e client.

## 0.17.0 — tappa 17 (protocollo 9)

- **Ruoli riletti da `riftcom_identities.json`**: una modifica manuale viene applicata subito, senza riavvio, anche alle persone connesse.
- **Un amministratore può aggiungere un ruolo a un altro amministratore** (mai toglierlo).
- **Silenziato**: microfono barrato in rosso. **«X ti ha disattivato»**: vieni avvisato quando qualcuno ti disattiva dalla sua parte.
- **Livello del microfono** regolabile (da 0 a 300 %), con anteprima dal vivo.
- Protocollo 9.

## 0.16.1 — correzioni (protocollo 8, invariato)

- Server Windows: corretto il falso avviso «il firewall non lascia passare la porta».
- Server Windows: il selettore della lingua non torna più alla lingua precedente.

## 0.16.0 — tappa 16 (protocollo 8, invariato)

- **Server Hub**: password facoltativa per ogni server (conservata nel Gestore credenziali di Windows, mai nelle impostazioni); **server preferito** e connessione automatica all'avvio.
- Server Windows: l'elenco dei ruoli si aggiorna dal vivo; meno allarmi dell'antivirus (niente più PowerShell né comandi codificati).

## 0.15.0 — tappa 15 (protocollo 8, invariato)

- **Traduzione francese / inglese** del client e dell'applicazione server (automatica, francese o inglese), estendibile con un file di dizionario. Nickname, nomi di canali e ruoli e messaggi non vengono mai tradotti.
- Icona dedicata al server. Installer in francese e in inglese.

## 0.14.0 — tappa 14 (protocollo 8, invariato)

- **Riftcom Server per Windows**: niente console, icona nell'area di notifica, procedura guidata al primo avvio, pannello di controllo, regola del firewall automatica, installer.
  I dati di un'installazione basata su script (`C:\Riftcom\data`) vengono ripresi.
- Client: «Riduci nell'area di notifica».

## 0.13.0 — tappa 13 (protocollo 8)

- **Area di notifica**: il client può essere ridotto senza disconnettersi (voce, push-to-talk e sussurri continuano a funzionare).
- **Server Hub**: elenco dei tuoi server.
- **Ban**: elenco e «Revoca il ban» nell'Admin Node.

## 0.12.0 — tappa 12 (protocollo 7)

- **Spostare un intero ruolo** in un canale.
- **Cambiare il proprio nickname** (il nickname della schermata di connessione mantiene la priorità, a meno che ne sia imposto uno).
- **Avatar** (immagini ritagliate e ridotte, conservate solo nella memoria del server).

## 0.11.0 — tappa 11 (protocollo 6)

- **Spostamenti forzati** (una o più persone, anche in un canale chiuso o pieno) e **silenzio imposto** (una persona, un canale, un ruolo); selezione multipla e trascinamento.
- Nuovi permessi `move_users` e `mute_users` da concedere nell'Admin Node su un server esistente.

## 0.10.0 — tappa 10 (protocollo 5)

- **Admin Node**: gestione dei canali ed editor grafico di ruoli e permessi, con salvaguardie lato server.
- Password dei canali memorizzate sotto forma di hash.

## 0.9.0 — tappa 9 (protocollo 4)

- Destinatari dei sussurri ricordati tramite **identificatore** (rinominare non rompe più nulla).
- **Messaggi privati** in schede, senza che il server conservi nulla.
- Numeri di versione visualizzati (client e server).

## Prima

Tappe da 1 a 8: protocollo e relay UDP cifrato, client da console, password, canali e chat, applicazione desktop, push-to-talk, riconnessione automatica, identità, ruoli e permessi,
sussurri e annunci forzati, avviso di versione incompatibile, distribuzione su Windows.
