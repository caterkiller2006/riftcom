<!-- gh:start -->
<p align="center"><img src="docs/images/logo.png" width="112" alt="Riftcom-Logo"></p>
<h1 align="center">Riftcom</h1>
<p align="center"><strong>Kostenloser, schlanker, selbst gehosteter Sprach-Chat.</strong><br>Eine Alternative zu TeamSpeak 3, geschrieben in Rust.</p>
<p align="center">
  <a href="https://github.com/caterkiller2006/riftcom/releases/latest"><img src="https://img.shields.io/github/v/release/caterkiller2006/riftcom?label=Version&color=2f7fd6" alt="Neueste Version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Lizenz-MPL--2.0-2f7fd6" alt="MPL-2.0-Lizenz"></a>
  <a href="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml"><img src="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml/badge.svg" alt="Tests"></a>
  <img src="https://img.shields.io/badge/Windows-Client%20%2B%20Server-2f7fd6" alt="Windows">
  <img src="https://img.shields.io/badge/Linux-Server-2f7fd6" alt="Linux">
  <img src="https://img.shields.io/badge/Android-Client-2f7fd6" alt="Android">
</p>
<p align="center"><a href="README.md">Français</a> · <a href="README.en.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.it.md">Italiano</a> · <a href="README.de.md">Deutsch</a> · <a href="CHANGELOG.de.md">Änderungsprotokoll</a></p>

<p align="center"><img src="docs/images/en-client.png" alt="Der Sprach-Client: Kanäle, nach Rolle sortierte Benutzer, Inspektor" width="880"></p>

**Warum Riftcom?** Ein eigener Server, ohne Abo und ohne Konto bei Dritten, in einer einzigen ausführbaren Datei.

- 🔒 **Verschlüsselte Kommunikation** zwischen jedem Client und dem Server (ChaCha20-Poly1305), Serveridentität per Fingerabdruck geprüft.
- 🎙️ **Opus-Sprache** mit Spracherkennung oder Push-to-Talk, Rauschunterdrückung, Echounterdrückung und Mikrofonverstärkung.
- 🗣️ **Flüstern** per Tastenkürzel (an Personen, Kanäle oder Rollen) und **erzwungene Durchsagen**.
- 🛡️ **Rollen und Berechtigungen** im laufenden Betrieb bearbeitbar, Administration im Client (*Admin Node*), Sperren, geschützte Kanäle.
- 🗂️ **Mehrere Server gleichzeitig**, jeder in seinem Tab, und das Mikrofon folgt dem angezeigten Tab.
- 🎵 **Soundboard**: deine Sounds per Klick oder Taste, an deinen Kanal oder ein Flüsterprofil.
- 🖼️ **Anpassbarer Server**: Name, Symbol, Banner und Begrüßungsnachricht.
- 🐧 **Windows- oder Linux-Server**, mit Installationsskript oder Docker (PC und 64-Bit-ARM).
- 📱 **Android-App**: Sprache bei ausgeschaltetem Bildschirm, Chat, Privatnachrichten, Soundboard und eine *Halten*-Taste auf dem Sperrbildschirm.
- 🔌 **REST-API** (HTTPS) und Kommandozeile zur Automatisierung.
- 🎨 **Designs** (Riftcom dunkel, Cendre, Indigo, Clair …), Oberfläche in **Französisch, Englisch, Spanisch, Italienisch und Deutsch**.

| | |
|---|---|
| <img src="docs/images/en-whisper.png" alt="Flüsterprofile"><br><sub>Flüstern per Tastenkürzel</sub> | <img src="docs/images/en-hub.png" alt="Server Hub"><br><sub>Server Hub: deine Server, einen Klick entfernt</sub> |
| <img src="docs/images/en-soundboard.png" alt="Soundboard"><br><sub>Soundboard: deine Sounds per Klick oder Taste</sub> | <img src="docs/images/en-server.png" alt="Admin Node"><br><sub>Dein Server, dein Stil: Name, Symbol, Banner</sub> |
| <img src="docs/images/en-admin.png" alt="Admin Node"><br><sub>Admin Node: Rollen und Berechtigungen</sub> | <img src="docs/images/en-theme-clair.png" alt="Helles Design"><br><sub>Designs: hier „Clair“ (hell)</sub> |

**Download**: Die Windows-Installer (Client und Server-Anwendung) findest du auf der Seite [Releases](https://github.com/caterkiller2006/riftcom/releases/latest).
Windows zeigt eine SmartScreen-Warnung an (die Installer sind noch nicht signiert): „Weitere Informationen“, dann „Trotzdem ausführen“.

Der Linux-Server wird mit einem Skript oder Docker installiert: siehe [Einen Server unter Linux installieren](#einen-server-unter-linux-installieren).

**Android**: [Lade die App herunter](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) (Android 8 oder neuer) und folge dann [diesen Schritten](#den-client-unter-android-installieren).
<!-- gh:end -->

# Riftcom

Riftcom ist eine **kostenlose, schlanke, selbst hostbare** Alternative zu TeamSpeak 3: Sprachkanäle, Chat, Privatnachrichten, Flüstern, Durchsagen,
Rollen und Berechtigungen, alles verschlüsselt. Es ist in Rust geschrieben und steht unter der MPL-2.0-Lizenz.

Dieses Dokument richtet sich an Menschen, die Riftcom **benutzen**, und an solche, die es **betreiben**. Was sich in jeder Version geändert hat, steht im `CHANGELOG`.

*Hinweis: Die Anwendung selbst gibt es auf Französisch, Englisch, Spanisch, Italienisch und Deutsch. Die spanische, italienische und deutsche Übersetzung sind maschinell erstellt: Eine Durchsicht durch Muttersprachler ist willkommen. Inhalte der Benutzer (Spitznamen, Kanal- und Rollennamen, Chatnachrichten) werden nie übersetzt.*

## Inhalt

1. [Was enthalten ist](#was-enthalten-ist)
2. [Schnellstart](#schnellstart)
3. [Den Client benutzen](#den-client-benutzen)
4. [Einen Server betreiben](#einen-server-betreiben)
5. [Automatisierung: `riftcom-ctl` und REST-API](#automatisierung-riftcom-ctl-und-rest-api)
6. [Anpassen: Designs und Layout](#anpassen-designs-und-layout)
7. [Zu sichernde Dateien](#zu-sichernde-dateien)
8. [Sicherheit](#sicherheit)
9. [Versionen und Updates](#versionen-und-updates)
10. [Fehlerbehebung](#fehlerbehebung)
11. [Aus dem Quellcode bauen](#aus-dem-quellcode-bauen)

## Was enthalten ist

| Programm | Zweck |
|---|---|
| **Riftcom** (Client) | Die Desktop-Anwendung: verbinden, sprechen, chatten, administrieren. |
| **Riftcom für Android** | Der Client auf dem Telefon: Kanäle, Sprache, Chat und Privatnachrichten, auch bei ausgeschaltetem Bildschirm. |
| **Riftcom Server** | Der Windows-Server als Anwendung: Symbol im Infobereich, Einrichtungsassistent, Dashboard, automatische Firewall-Regel, integrierte REST-API. |
| **Linux-Server** | Derselbe Server für einen VPS, einen Raspberry Pi oder einen Linux-PC: systemd-Dienst oder Docker-Image (x86_64 und 64-Bit-ARM). |
| `riftcom-server` | Derselbe Server auf der Kommandozeile (Windows, Linux), für Skripte und Rechner ohne Bildschirm. |
| `riftcom-ctl` | Kommandozeilenwerkzeug zur Automatisierung eines Servers (Kanäle exportieren und importieren, Privilegschlüssel). |
| `riftcom-api` | Eigenständiger REST-Dienst (HTTPS), für einen Server ohne die Anwendung oder auf einem anderen Rechner. |
| `riftcom-client` | Kommandozeilen-Client ohne erweiterte Audiofunktionen: nützlich zum Testen. |

## Schnellstart

### Einen Server installieren und starten (Windows)

1. Installiere **Riftcom Server** (keine Administratorrechte nötig) und starte ihn.
2. Der **Assistent** fragt nach einem Passwort (oder „Offener Server“), dem UDP-Port (standardmäßig 9987) und ob der Server mit Windows starten soll.
3. **Windows fragt, ob der Port in der Firewall geöffnet werden darf: Stimme zu.** Abgelehnt? Der Server läuft, ist aber von außen für niemanden erreichbar:
   Nutze die Schaltfläche „Firewall-Regel reparieren“ im Dashboard.
4. Steht der Server hinter einem Router, **leite den gewählten UDP-Port** an den Rechner des Servers weiter.
5. Der Assistent zeigt den **Fingerabdruck** des Servers (gib ihn an deine Benutzer weiter) und einen einmaligen **Administrator-Privilegschlüssel**: Notiere ihn, du gibst ihn im Client ein.

Im Alltag: Symbol neben der Uhr, Linksklick = Fenster, Rechtsklick = Öffnen / Port ändern … / Beenden. Die Schließen-Schaltfläche des Fensters **beendet den Server nicht**
(„Beenden“ schon: Die Benutzer werden dann getrennt). Port oder Passwort änderst du im Dashboard (Einstellungen, Anwenden): Der Server
startet neu, die Clients verbinden sich von selbst wieder, und wenn der neue Port nicht starten kann, bleibt die bisherige Einstellung erhalten.

### Einen Server unter Linux installieren

Danach wird alles im Client eingestellt (Admin Node), außer Port und Passwort. Die REST-API ist in der Linux-Version noch nicht enthalten.

**Mit systemd** (Debian, Ubuntu, Fedora…):

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install.sh
    sudo bash install.sh

Das Skript fragt nach Name, Port und Passwort und zeigt dann den **Fingerabdruck** des Servers und den einmal verwendbaren **Administratorschlüssel**. Der Server läuft unter einem eigenen Konto ohne Administratorrechte und startet mit dem Rechner. Öffne den **UDP-Port** in der Firewall (und beim Hosting-Anbieter, falls er eine hat).

    sudo riftcom-admin add            (ein weiterer Server mit eigenem Port und eigenen Daten)
    sudo riftcom-admin list
    sudo riftcom-admin key haupt      (neuer Administratorschlüssel für den Server „haupt“)
    sudo riftcom-admin log haupt
    sudo riftcom-admin update         (neueste Version; die alte kehrt zurück, wenn ein Server nicht startet)

Port ändern: `/etc/riftcom/<name>.env`; Passwort: `/etc/riftcom/<name>.password`; danach `sudo systemctl restart riftcom-server@<name>`.

**Mit Docker**: Nötig sind Docker **und sein Compose-Plugin** (`docker compose version` muss antworten). Fehlt es, bietet das Skript die Installation unter Debian, Ubuntu und Mint an; sonst siehe [die Docker-Seite](https://docs.docker.com/compose/install/linux/).

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install-docker.sh
    sudo bash install-docker.sh

Das Skript fragt nach Name, Port und Passwort und zeigt dann den **Fingerabdruck** und den einmaligen **Administratorschlüssel**. Danach:

    sudo riftcom-docker update           (neueste Version; die alte kommt zurück, wenn ein Server nicht startet)
    sudo riftcom-docker list             (Liste der Server)
    sudo riftcom-docker stop haupt       (stoppen)
    sudo riftcom-docker start haupt      (starten)
    sudo riftcom-docker restart all      (alle Server neu starten)
    sudo riftcom-docker log haupt        (Protokoll verfolgen)
    sudo riftcom-docker key haupt        (neuer Administratorschlüssel)
    sudo riftcom-docker password haupt   (Passwort ändern)
    sudo riftcom-docker port haupt 9990  (UDP-Port ändern)
    sudo riftcom-docker add              (ein weiterer Server)

Die Einstellungen liegen in `/opt/riftcom/<name>`, die Daten in einem Docker-Volume, das weder ein Update noch ein Entfernen löscht.

**Server bereits von Hand gestartet** mit `docker run`: `sudo riftcom-docker adopt <container>` übernimmt ihn mit Daten, Port und Passwort. Prüfe ihn danach in der Anwendung: Das Skript bietet an, den alten Container zu löschen, wenn alles funktioniert, oder ihn wieder zu starten.

**Ohne das Skript**: Nimm [`compose.yaml`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/compose.yaml) und die zugehörige [`.env.example`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/.env.example) als Ausgangspunkt. Zum Aktualisieren in deren Ordner:

    docker compose pull
    docker compose up -d

Achtung: Docker öffnet seine Ports selbst, an den `ufw`-Regeln vorbei.

**Einstellungen** über Variablen: `RIFTCOM_PORT`, `RIFTCOM_PASSWORD` oder `RIFTCOM_PASSWORD_FILE` (Datei mit dem Passwort), `RIFTCOM_NO_PASSWORD=1` (offener Server), `RIFTCOM_LOG_CHAT=1`, `RIFTCOM_DATA` (Datenordner).

**Von Windows umziehen**: Installiere den Linux-Server, stoppe beide und kopiere die Dateien `riftcom_*` aus dem Windows-Datenordner in den von Linux, wobei du dessen Dateien ersetzt. Der Server behält Fingerabdruck, Kanäle, Rollen und Sperren. Gib die Dateien mit systemd danach dem Konto des Servers zurück: `sudo chown -R riftcom:riftcom /var/lib/riftcom/<name>`. Lass nicht beide mit demselben Schlüssel laufen.

### Mehrere Server auf demselben Computer

In der Server-Anwendung fügt *Neuer Server* einen hinzu, mit eigenem Namen und UDP-Port. Jeder hat eigenes Passwort, eigene Plätze, Kanäle, Rollen, Sperren, ein eigenes Protokoll und einen eigenen Privilegschlüssel: Administrator oder gesperrt auf dem einen zu sein ändert nichts auf dem anderen. Du kannst von den Kanälen und Rollen eines vorhandenen Servers ausgehen; Personen und ihre Rollen werden nicht kopiert.

Jeder Server wird einzeln eingestellt, gestoppt und gestartet. Denk daran, **jeden UDP-Port** im Router weiterzuleiten. *Diesen Server entfernen …* lässt ihn aus der Anwendung verschwinden, behält aber seinen Ordner. Ein Update betrifft alle Server gleichzeitig.

### Mit dem Client verbinden

1. Installiere **Riftcom**, starte es und erlaube den Mikrofonzugriff, falls Windows danach fragt (Einstellungen > Datenschutz > Mikrofon > „Desktop-Apps den Zugriff auf Ihr Mikrofon erlauben“).
2. Gib die **Adresse** des Servers (`mein-server.com` oder `192.168.1.42:9987`), deinen **Spitznamen** und das **Passwort** des Servers ein.
3. **Erste Verbindung**: Die Anwendung zeigt den **Fingerabdruck** des Servers. **Vergleiche ihn mit dem, den dir der Administrator gegeben hat**, und bestätige dann: Er wird gespeichert.
   Ändert er sich später, warnt dich Riftcom und **akzeptiert ihn nie automatisch**.
4. Um Administrator zu werden (oder eine Rolle zu erhalten): Gib den **Privilegschlüssel** in das dafür vorgesehene Feld ein. Er funktioniert nur einmal.

### Den Client unter Android installieren

Nötig sind Android 8 oder neuer und ein 64-Bit-Prozessor (fast alle Telefone seit 2017).

1. Lade auf dem Telefon [`riftcom-android.apk`](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) herunter und öffne die Datei.
2. Android bittet darum, **deinem Browser das Installieren von Apps zu erlauben**: Stimme zu und gehe dann zurück. Play Protect warnt eventuell auch, dass es die App nicht kennt: Sie stammt nicht aus dem Play Store.
3. Füge deinen Server mit seiner Adresse hinzu und **vergleiche den angezeigten Fingerabdruck** mit dem des Administrators. Erlaube Mikrofon und Benachrichtigungen.

Die Sprachverbindung läuft bei ausgeschaltetem Bildschirm weiter. Mit *Halten zum Sprechen* öffnet die Riftcom-Benachrichtigung eine große Taste, auch auf dem Sperrbildschirm. Die Serververwaltung bleibt dem PC vorbehalten.

**Töne**: Hat deine Rolle die Berechtigung `soundboard`, spielt der Tab *Töne* Audiodateien deines Telefons ab. Tippe auf ein Feld, um es zu senden, und noch einmal, um es anzuhalten; *Nur für mich* sendet an niemanden. Mit *Bearbeiten* stellst du Name, Farbe, Lautstärke und Empfänger ein: deinen Kanal oder einen Kanal, eine Rolle oder eine Person, der du den Ton zuflüsterst. Diese Töne sind unabhängig von denen auf dem PC.

**Flüstern**: Tippe auf eine Person oder einen Kanal, dann auf *Flüstern*. Über dem Mikrofon erscheint eine violette Leiste: Halte sie zum Sprechen gedrückt; mit **+** fügst du Personen, Kanäle oder Rollen hinzu. Flüstert dir jemand zu, bietet sie an zu antworten. Deine Rolle braucht die Berechtigung `whisper`.

Das Telefon hat eine eigene Identität: Für den Server ist es eine weitere Person, die ihre Rollen braucht.

Ein Kurzbefehl des Telefons auf den **Lautstärketasten** (Taschenlampe oder Kamera per Doppeldruck) reagiert möglicherweise nicht, solange Riftcom verbunden ist: Honor und Huawei zum Beispiel reservieren diese Tasten dann für die Lautstärke, wie bei einem Anruf oder bei Musik. Er funktioniert wieder, sobald du den Server verlässt.

**Updates**: Die App fragt beim Öffnen, höchstens einmal pro Stunde, bei GitHub nach einer neuen Version. Sie zeigt sie unter *Meine Server* und *Einstellungen* an und installiert nichts ohne deine Zustimmung. Sie hat eigene Versionsnummern: siehe ihr [Änderungsprotokoll](https://github.com/caterkiller2006/riftcom/blob/main/apps/android/CHANGELOG.md) (auf Französisch).

### Server auf der Kommandozeile

    set RIFTCOM_PASSWORD=mysecret             (PowerShell: $env:RIFTCOM_PASSWORD="mysecret")
    riftcom-server                            (oder --no-password für einen offenen Server; --help für alles)
    riftcom-server token commissioner         (erstellt einen einmaligen Privilegschlüssel für die Rolle „commissioner“)

Das Protokoll zeigt Ankünfte, Abgänge, Kanalwechsel, Stummschalten von Mikrofon und Headset, Ablehnungen und Sperren (Zeiten in UTC). Chat-Inhalte erscheinen dort nur, wenn du den Server
mit `--log-chat` startest, und der Inhalt von Privatnachrichten nie.

## Den Client benutzen

### Kanäle, Chat und Status

Klicke auf einen Kanal, um ihn zu betreten; ein Rechtsklick öffnet weitere Aktionen. Der Chat gehört zu dem Kanal, in dem du dich befindest. Die Schaltflächen unten schalten dein Mikrofon und dein Headset stumm (der Server
sieht das: Neben deinem Namen erscheint ein Symbol). Ist ein Kanal passwortgeschützt, wird das Passwort beim Betreten abgefragt (ein Schloss zeigt es an).
Die **Lautstärke jeder Person** (0 bis 200 %) stellst du rechts im Inspektor ein; sie wird auf diesem Computer gespeichert. Bei 200 % klingt die Person etwa doppelt so laut.

**Ereignistöne** (Einstellungen → *Töne*): Betreten eines Kanals, jemand kommt in deinen Kanal oder verlässt ihn, Verbindungsende und private Nachricht (anfangs aus). Vier Stile zur Wahl, eine eigene Lautstärke und deine eigene Datei statt jedes Tons (höchstens 5 Sekunden). Eine auf einmal verschobene Gruppe erzeugt nur einen Ton, und bei stummgeschaltetem Kopfhörer ertönt nichts.
Wenn dich jemand **auf seiner Seite stummschaltet**, wirst du benachrichtigt (Symbol und Meldung); nur du weißt es, der Server speichert nichts.

**Soundboard** (Menü *Soundboard*): ein Raster aus Schaltflächen, von 1 × 1 bis 8 × 8. Jedes Feld hat einen Namen, eine Farbe, einen Ton (WAV, MP3… höchstens 30 Sekunden, mit der Berechtigung `long_sounds` 5 Minuten), eine Lautstärke, eine Taste, die auch im Spiel funktioniert, und sein **Ziel**: deinen Kanal oder eines deiner Whisper-Profile. Das Mikrofon ist während des Tons stumm, außer du entfernst das Häkchen beim Feld. Ein Klick auf ein Feld sendet den Ton; die Taste ist optional. *Nur für mich abspielen* sendet ihn an niemanden; *Stop* hält alles an. Immer nur ein Ton zur gleichen Zeit. Mit *Bearbeiten* stellst du die Felder ein und kannst das Raster exportieren oder importieren, mit den Tönen, aber **ohne die Tasten**. Das Menü erscheint nur, wenn deine Rolle die Berechtigung `soundboard` hat. Stummgeschaltet kannst du nichts senden.

**Mehrere Verbindungen gleichzeitig**: Die Schaltfläche **+** neben dem Servernamen öffnet einen neuen Tab, zu einem anderen oder zum selben Server. Höchstens acht Tabs. Jeder Tab hat seinen eigenen Kanal und Chat. **Dein Mikrofon spricht nur im aktiven Tab** (dem mit dem grünen Mikrofon); die anderen hörst du weiter, in der Lautstärke, die du oben rechts wählst. Flüstern und Durchsagen behalten ihre normale Lautstärke. Ziehe einen Tab, um die Reihenfolge zu ändern. Zum Wechseln klickst du auf den Tab oder wählst eine Taste (Einstellungen → *Tastenkürzel*), die auch im Spiel funktioniert. Flüstern und Soundboard gehen vom aktiven Tab aus; Mikrofon oder Kopfhörer stummschalten betrifft nur ihn. In den anderen Tabs zeigt ein Lautsprecher, dass jemand spricht, ein blauer Punkt eine neue Nachricht. Mikrofon und Headset werden pro Tab stummgeschaltet: Das durchgestrichene Symbol ist auf jedem betroffenen Tab zu sehen.

Um dich **zweimal mit demselben Server** zu verbinden, braucht deine Rolle die Berechtigung `double_connection`. Höchstens zwei Verbindungen pro Server. Die anderen sehen dich dann zweimal, mit einer kleinen **2** in der zweiten Zeile; du hörst dich nicht selbst. Jede Verbindung belegt einen Platz auf dem Server. Ein Bann oder eine Stummschaltung gilt für beide, ein Rauswurf oder ein Verschieben nur für die betroffene Zeile. Der Server kann einen Computer nicht von zweien unterscheiden: Mit dieser Berechtigung kann dieselbe Identität auch auf zwei Computern benutzt werden.

### Übertragungsmodus, Mikrofon und Tastenkürzel (Einstellungen)

- **Spracherkennung** (Schwellenwert mit Pegelanzeige einstellbar) oder **Push-to-Talk**: eine Taste, eine Tastenkombination (bis zu 4) oder eine Maustaste (3 bis 5).
  Funktioniert auch, wenn ein Spiel im Vordergrund läuft. Läuft das Spiel „als Administrator“, starte auch Riftcom als Administrator.
- **Mikrofonpegel** (0 bis 300 %) und **Rauschunterdrückung** (auf deinem Computer berechnet, standardmäßig aus): Live-Vorschau beim Einstellen, „Abbrechen“ stellt den vorherigen Zustand wieder her.
- **Echounterdrückung** (standardmäßig aus): Wenn du über Lautsprecher hörst, entfernt sie die von Riftcom abgespielten Stimmen und Sounds aus deinem Mikrofon. Auf den Ton von Spielen oder anderen Programmen wirkt sie nicht; mit einem Headset lass sie ausgeschaltet.
- **Tastenkürzel zum Stummschalten von Mikrofon und Ton (Headset)**, mit einer Taste oder einer Kombination. Eine bestimmte Kombination kann nur für eine Aktion verwendet werden; die Tastennamen folgen deinem Tastaturlayout (AZERTY eingeschlossen).
- **Automatische Wiederverbindung**: Antwortet der Server 8 Sekunden lang nicht, versucht Riftcom es selbst erneut (mit wachsenden Wartezeiten), setzt dich mit deinem Stummschaltungszustand zurück in deinen Kanal und hört auf, wenn
  sich Passwort oder Identität des Servers geändert haben. Die Schaltfläche „Abbrechen“ im gelben Banner gibt auf.

### Spitzname, Avatar und Identität

Klicke auf deinen Namen (unten), um den **Spitznamen zu ändern**, und im Inspektor auf „Avatar ändern“, um einen auszuwählen (PNG, JPEG oder WebP) und zuzuschneiden. Das geht auch in den Einstellungen, sogar ohne Verbindung. Der Avatar wird **nur im Arbeitsspeicher des Servers** gehalten
und verschwindet, wenn du gehst. Der auf dem Verbindungsbildschirm eingegebene Spitzname hat bei jeder Verbindung Vorrang, es sei denn, ein Administrator hat dir einen auferlegt.

Deine **Identität** ist ein beim ersten Start erzeugter Schlüssel: `identity.key`. Er trägt deine Rollen und beweist, wer du bist: **Sichere ihn und gib ihn nie weiter**, und kopiere ihn, wenn du den Computer wechselst.
Rollen, Sperren und auferlegte Spitznamen hängen an ihm: Spitznamen, Adresse oder PC ohne ihn zu wechseln, umgeht nichts.

### Flüstern und erzwungene Durchsagen

Menü **Whisper**. Ein **Profil** verbindet eine **Taste** (deiner Wahl) mit **Empfängern**: Benutzern, Kanälen oder Rollen. Solange du die Taste gedrückt hältst, geht deine Stimme
**statt** an deinen Kanal an sie; sobald du loslässt, kehrt sie dorthin zurück. Du kannst 8 Profile haben, jedes mit einer anderen Taste (und anders als die Push-to-Talk-Taste).
- Empfänger werden über ihre **Kennung** gespeichert: Spitzname geändert, Kanal umbenannt, Wiederverbindung … das Profil folgt. Ein abwesender Empfänger wird ausgegraut, aber behalten. Sie gelten jeweils für einen Server.
- Du brauchst die Berechtigung `whisper`. Eine **erzwungene Durchsage** braucht zusätzlich `whisper_forced`: Sie ist **auch bei stummgeschaltetem Headset** zu hören, auch wenn die Person deinen Sender auf ihrer Seite stummgeschaltet hat,
  und erscheint als **Banner innerhalb der Anwendung** („Durchsage — Rennleiter Marc“), nie als Fenster über einem Spiel. Die lokale Lautstärke des Sprechers wird ignoriert: Die Durchsage ist mit mindestens 100 % zu hören.
- Wenn dir jemand zuflüstert, ist sein Avatar in der Liste **in der Farbe seiner Rolle umrandet** und neben dem Namen erscheint ein Lautsprecher (ein Megafon bei einer erzwungenen Durchsage). Nur die Empfänger sehen das.
- **Abkürzungen**: Rechtsklick auf einen Benutzer, eine Rolle oder einen Kanal → „Flüstern an …“, um ihn einem Profil hinzuzufügen oder ein Profil zu erstellen. **Strg + Klick** fügt der Auswahl eine Person hinzu, **Umschalt + Klick** wählt einen Bereich:
  Rechtsklick auf die Auswahl (oder auf einen Kanal, für „die anwesenden Personen“), um alle auf einmal hinzuzufügen (höchstens 16 Empfänger pro Profil).
- **Profile teilen**: Abschnitt „Meine Profile teilen“ im Menü Whisper. Die Exportdatei enthält Namen, die Option „Erzwungene Durchsage“ und die Empfänger **des aktuellen Servers**, **niemals die Tasten**;
  dein Freund importiert sie, wählt seine eigenen Tasten, und nichts wird überschrieben (ein vergebener Name wird zu „Name (2)“). Nützlich zwischen Personen auf demselben Server.

### Privatnachrichten

Doppelklick auf einen Benutzer oder Rechtsklick → „Privatnachricht senden …“. Jede Unterhaltung hat ihren eigenen **Tab**. Der Server **leitet weiter, ohne etwas zu speichern**, und schreibt den Inhalt nie in sein Protokoll;
der Verlauf lebt nur für die Dauer der Sitzung in der Anwendung (er verschwindet beim Schließen des Tabs, beim Trennen oder beim Serverwechsel).
Ehrlich gesagt: Die Verschlüsselung geht von jedem Client zum Server, **nicht Ende-zu-Ende**: Nutze sie nicht für etwas, das auch vor dem Administrator des Servers geheim bleiben muss.

### Server Hub

Die Liste deiner Server (Name, Adresse, optionaler Spitzname). Bei einem Server kann das **Passwort gespeichert** werden: Es liegt im **Windows-Anmeldeinformationsspeicher**, nie in den Riftcom-Einstellungen.
Ein **Favoritenserver** (Stern) kann beim Start automatisch betreten werden. Verweigert der Speicher das Passwort oder findet es nicht, erklärt dir die Anwendung das und lässt dich es erneut eingeben.

- **Einen Server vom Bildschirm der Direktverbindung aus hinzufügen**: Die Schaltfläche *Diesen Server im Server Hub speichern …* öffnet den Hub mit bereits ausgefülltem Formular (Adresse, Spitzname, eingegebenes Passwort).
  Es wird nichts gespeichert, bevor du bestätigst; das Passwort geht, wenn du es behältst, in den Windows-Speicher.
- **Den Server über den Hub wechseln**: „Verbinden“ ist auch verfügbar, wenn du anderswo verbunden bist. Riftcom warnt dich, dass es dich vom aktuellen Server trennt, und wechselt dann in einem Schritt.
- **Sortieren**: Ziehe eine Zeile nach oben oder unten. Die Reihenfolge wird gespeichert.
- **Name und Symbol**: Hub, Tabs und Kanalliste zeigen die des Servers, im Hub auch ohne Verbindung. Gibst du einem Server selbst einen Namen, wird deiner angezeigt. Das Banner lässt sich in den Einstellungen ausblenden.

### Infobereich

„In den Infobereich minimieren“ (oder, wenn du es so einstellst, die Schließen-Schaltfläche des Fensters) blendet das Fenster aus, **ohne dich zu trennen**: Sprache, Push-to-Talk und Flüstern funktionieren weiter. Rechtsklick auf das Symbol: Öffnen / Beenden.

### Sprache

Einstellungen → Sprache: automatisch (Windows-Sprache), Französisch, Englisch, Spanisch, Italienisch oder Deutsch. Spitznamen, Kanal- und Rollennamen und Nachrichten werden **nie** übersetzt.
Weitere Sprachen kommen mit einer einfachen Wörterbuchdatei hinzu (`ui/lang/`, siehe die zugehörige README im Quellcode).

## Einen Server betreiben

### Rollen und Berechtigungen

Eine **Rolle** fasst Berechtigungen zusammen und hat eine **Priorität** (von 1 bis 1000; je höher, desto mächtiger). Goldene Regel: **Du kannst nur auf Personen oder Rollen einwirken, deren Priorität strikt niedriger ist als deine**, und du kannst nur
Berechtigungen vergeben, die du selbst besitzt. Der Server entscheidet alles: Die Oberfläche sendet ihm nur Anfragen.

| Berechtigung | Erlaubt |
|---|---|
| `kick` / `ban` | eine Identität rauswerfen / sperren |
| `rename_users` | einen Spitznamen auferlegen, einen Avatar entfernen |
| `manage_groups` | Rollen erstellen und bearbeiten, zuweisen, Privilegschlüssel erstellen |
| `manage_channels` | Kanäle erstellen, verschieben, löschen, die Liste importieren / exportieren |
| `whisper` / `whisper_forced` | flüstern / erzwungene Durchsagen machen |
| `bypass_channel_access` | Kanäle betreten, die bestimmten Rollen vorbehalten sind |
| `move_users` / `mute_users` | zwangsweise verschieben / zum Schweigen bringen |
| `edit_welcome` | Willkommensnachricht ändern |
| `soundboard` | das Soundboard benutzen: sein Menü anzeigen und Töne senden |
| `long_sounds` | mit dem Soundboard Töne von über 30 Sekunden senden, höchstens 5 Minuten |
| `double_connection` | eine zweite Verbindung zum selben Server in einem anderen Tab öffnen |
| `edit_server` | Server anpassen: Name, Symbol, Banner, Anzahl der Plätze |
| `reserved_slot` | beitreten, wenn nur noch reservierte Plätze frei sind |
| `*` | alle Berechtigungen, auch später hinzukommende |

- **Administrator werden**: der Privilegschlüssel vom ersten Start. Um jemand anderem eine Rolle zu geben: Admin Node → *Schlüssel und Import/Export*, oder `riftcom-server token <Rolle>`,
  oder, sobald die Rolle zugewiesen ist, über den Inspektor oder per Rechtsklick. Ein Schlüssel (`RFC-…`) ist einmalig und wird nur einmal angezeigt.
- **Sich selbst Rollen geben**: Ein Administrator kann sich Rollen niedrigerer Priorität (Fahrer, Team A …) geben und wieder entziehen, was ihm erlaubt, diese Rollen in Flüsterlisten zu verwenden. Er kann sich weder seine eigene Administratorrolle entziehen
  noch einem anderen Administrator eine Rolle entziehen (hinzufügen ist in Ordnung).
- **Angezeigte Rolle**: Neben einem Spitznamen steht die Rolle mit der höchsten Priorität. Bei Gleichstand die mit den meisten Berechtigungen, danach die alphabetisch erste.
- **Name und Farbe der Administratorrolle**: Ein Administrator mit allen Berechtigungen kann **jede** Rolle umbenennen und umfärben, auch seine eigene („Admiral“, „Big Boss“ …). Priorität und Rechte bleiben eingefroren.
- **Lesbare Farben**: Liegt die Farbe einer Rolle zu nah am Hintergrund des Designs (fast schwarz auf dunkel, Pastell auf hell), wird der **Text** ihres Namens automatisch aufgehellt oder abgedunkelt; der Punkt behält die echte Farbe.
- Es gibt immer mindestens eine Rolle mit allen Rechten. Das Löschen einer Rolle entzieht sie sofort allen, die sie hatten, und eine Rolle, die noch für einen Kanal reserviert ist, kann nicht gelöscht werden.

### Admin Node (im Client)

Der Eintrag **Admin Node** erscheint nur für alle, die `manage_channels` (Reiter *Kanäle*), `manage_groups` (Reiter *Rollen und Berechtigungen*), `ban` (Reiter *Gesperrt*) oder `edit_welcome` (Reiter *Willkommensnachricht*), `edit_server` (Reiter *Server*) haben. Um einen Kanal hinzuzufügen, ohne ihn zu öffnen: **Rechtsklick** in die Kanalliste → „Neuer Kanal…“, oder auf einen Kanal → „Unterkanal hinzufügen…“ (`manage_channels`).
- **Kanäle**: erstellen (an der Wurzel oder unter einem anderen Kanal, bis zu 8 Ebenen), umbenennen, Plätze und Bitrate festlegen, nach oben / unten verschieben, unter einem Kanal einordnen oder herausnehmen, löschen, den **Ankunftskanal** wählen,
  für Rollen reservieren, ein Passwort setzen oder entfernen. Kanalpasswörter werden **gehasht gespeichert**: Niemand kann sie wieder auslesen, auch kein Administrator. Die Nummer eines gelöschten Kanals wird nie wiederverwendet.
  Der Ankunftskanal und ein Kanal mit Unterkanälen lassen sich nicht löschen; beim Löschen eines Kanals kommen seine Anwesenden in den Ankunftskanal.
- **Rollen**: erstellen, bearbeiten (Anzeigename, Farbe, Priorität, Berechtigungen), löschen. Schaltflächen „Zum Schweigen bringen / Sprechen erlauben“, um die Mitglieder einer Rolle stummzuschalten.
- **Sperren**: Liste (Spitzname, Grund, Urheber, Datum) und „Sperre aufheben“.
- **Schlüssel und Import/Export**: einen Privilegschlüssel für eine Rolle erstellen; die Kanalliste als JSON exportieren oder importieren (siehe unten).
- **Willkommensnachricht** (`edit_welcome`): Text, der jeder Person beim Verbinden gezeigt wird, im Chat oder in einem Fenster zum Schließen. `{pseudo}` wird durch den Namen der Person ersetzt; ein leerer Text entfernt die Nachricht. Höchstens 880 Byte. Nach einer automatischen Wiederverbindung wird sie nicht erneut gezeigt.
- **Server** (`edit_server`): **Name**, **Symbol** und **Banner**, die verbundene Personen sehen, sowie die Anzahl der **Plätze** (2 bis 512). Plätze können **reserviert** werden: Sind nur noch diese frei, kommen nur Rollen mit `reserved_slot` hinein. Eine doppelte Verbindung und ein API-Schlüssel belegen je einen Platz; weniger Plätze einzustellen wirft niemanden hinaus. Bilder werden vor dem Senden verkleinert. Beim Banner wählst du den sichtbaren Teil (ein Rahmen, fünfmal so breit wie hoch, ideal 1200 × 240). Das Banner kann eine Webseite öffnen: Ihre Adresse wird vorher vollständig angezeigt und bestätigt.

### Moderation: verschieben und zum Schweigen bringen

- **Verschieben** (`move_users`): wähle eine oder mehrere Personen (Strg / Umschalt + Klick) und dann „Verschieben …“, oder ziehe sie auf einen Kanal, oder Rechtsklick auf einen Kanal → „Hierher verschieben“ / „Eine Rolle hierher verschieben“.
  Das Verschieben ist **erzwungen**: Passwort, erforderliche Rolle und Platzbegrenzung werden ignoriert. Jede Person wird benachrichtigt.
- **Zum Schweigen bringen** (`mute_users`): eine Person, alle Anwesenden eines Kanals oder alle verbundenen Mitglieder einer Rolle. Sie hören die anderen und wissen, warum man sie nicht hört. Das Schweigen folgt der **Identität**
  (Wiederverbinden hebt es nicht auf), überlebt aber keinen Serverneustart.
- **Mehreren Personen eine Rolle geben oder entziehen** (`manage_groups`): an denselben Stellen (Rechtsklick auf die Auswahl, einen Kanal oder eine Person). Der Server prüft jede Anfrage erneut und sagt dir, wie viele Personen betroffen waren.
- In jedem Fall werden Personen gleichen oder höheren Rangs ignoriert, und die Zusammenfassung weist darauf hin.

### Serverdateien und manuelle Bearbeitung

Datenordner: `%APPDATA%\Riftcom Server` (Installation der Anwendung) oder `C:\Riftcom\data` (alte Skripte). Unter Linux: `/var/lib/riftcom/<name>`, oder das Volume `/data` mit Docker.
- `riftcom_channels.json` — Kanäle (Unterkanäle in `children`, `max_users`, `bitrate_kbps`, `default_channel`, Schutz mit `access.password` und `access.groups`).
  Jedes unbekannte Feld wird abgelehnt, um Tippfehler zu erkennen; ein von Hand im Klartext geschriebenes Passwort wird weiterhin akzeptiert und beim ersten Speichern der Anwendung gehasht.
- `riftcom_groups.json` — Rollen, Prioritäten, Berechtigungen (im Admin Node bearbeitbar).
- `riftcom_welcome.json` — Willkommensnachricht (im Admin Node bearbeitbar).
- `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` — Name, Plätze, Link und Bilder des Servers (im Admin Node bearbeitbar).
- `riftcom_identities.json` — wer welche Rollen hat, auferlegte Spitznamen, Sperren. Sie kann **bei laufendem Server** bearbeitet werden: Sie wird bei jeder Änderung neu gelesen, verbundene Personen werden sofort aktualisiert,
  und ungültiges JSON lässt den vorherigen Zustand bestehen (das Protokoll meldet es).
- `riftcom_tokens.json` — ausstehende Privilegschlüssel (nie im Klartext gespeichert).
- `server_settings.json` — Port, Serverpasswort (**im Klartext**: nicht weitergeben).
- `logs\riftcom_server.log` — das Protokoll des Anwendungsservers, mit dem Datum (UTC) in jeder Zeile. Siehe „Protokolle“ weiter unten.
- `servers\2`, `servers\3`… — die weiteren Server der Anwendung, mit denselben Dateien in jedem Ordner. Ein entfernter Server bleibt in `servers\removed-…` erhalten.

### Protokolle

Die Server-Anwendung schreibt ihr Protokoll nach `logs\` (im Datenordner). Die Schaltfläche **Protokollordner öffnen** im Dashboard führt direkt dorthin.
**Die Rotation erfolgt automatisch**: Erreicht `riftcom_server.log` 5 MB, wird daraus `riftcom_server.log.1` (frühere rücken nach); höchstens 5 Archive werden behalten, die ältesten werden gelöscht.
Die Protokolle überschreiten somit nie **30 MB** (6 Dateien). Chat-Inhalte und Privatnachrichten sind nicht darin enthalten. API-Aufrufe werden mit dem Namen des Schlüssels vermerkt.

### JSON-Export / -Import der Kanäle

Admin Node → *Schlüssel und Import/Export* (Berechtigung `manage_channels`). Das Format ist das von `riftcom_channels.json`, mit diesen Erleichterungen:
- `id` ist optional; Kanäle werden an ihrem **Namenspfad** erkannt (`Rennen › Pit A`); ein fehlendes Feld erhält seinen Standardwert; `"default": true` kennzeichnet den Ankunftskanal;
- `access.password` darf im Klartext stehen (der Server hasht es); **ohne** Passwort in der Datei bleibt das **alte erhalten**; der Export enthält (gehashte) Passwörter nur auf Wunsch, und ein solcher Export ist ein Geheimnis;
- die Zugriffsrollen (`access.groups`) sind immer die der Datei und müssen existieren;
- **Zusammenführen** erstellt und aktualisiert, ohne etwas zu löschen; **Ersetzen** löscht zusätzlich Kanäle, die in der Datei fehlen;
- **alles oder nichts**: Ein einziger Fehler, und nichts wird geändert; die Meldung sagt, wo. Eine Datei ist höchstens 96 KB groß.

## Automatisierung: `riftcom-ctl` und REST-API

Für ein „Programm“-Konto erstellst du eine Rolle (die Rolle `api` gibt es auf einem neuen Server standardmäßig, nur mit der Berechtigung `manage_channels`; ergänze, was du brauchst) und gibst ihr einen Privilegschlüssel.
**Jede Aktion wird vom Server erneut geprüft**, anhand der Rechte der Rolle: Die API hat keine eigene Macht.

### `riftcom-ctl` (Kommandozeile)

    riftcom-ctl srv.example.com:9987 --password SECRET --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-BBBB-... whoami
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels export channels.json
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels import channels.json --replace
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... token create commissioner

Das Werkzeug speichert seine eigene Identität in `riftcom_api.key` (schütze sie wie ein Passwort: Sie trägt die Rolle). **Der Fingerabdruck des Servers muss beim ersten Mal angegeben werden** (`--fingerprint`) und wird bei einer Änderung nie
automatisch akzeptiert. Das Passwort kann auch aus der Variablen `RIFTCOM_PASSWORD` kommen. Exit-Code 0 = Erfolg.

### REST-API (HTTPS)

**In der Windows-Server-Anwendung (empfohlen)**: Dashboard → Karte **REST-API (HTTPS)**.
1. Aktiviere *API aktivieren* (TCP-Port standardmäßig 8443; *Aus dem Netzwerk erreichbar* öffnet sie für das ganze Netzwerk, sonst kann nur dieser Computer sie nutzen) und klicke dann auf *Anwenden*.
2. Die Anwendung verbindet sich selbst mit dem lokalen Server. **Jeder Schlüssel hat seine eigene Verbindung**: Sein **Name wird zu seinem Spitznamen** auf dem Server, und die **Rolle**, die du wählst, legt seine Rechte fest.
3. *Schlüssel erstellen* für jedes aufrufende Programm: Gib ihm einen Namen (zum Beispiel `sms`) und wähle seine Rolle (standardmäßig `api`: Kanalverwaltung und sonst nichts). Er wird **nur einmal** angezeigt (nur sein Fingerabdruck wird behalten) und lässt sich mit einem Klick widerrufen.
   Für besondere Rechte **erstelle zuerst eine Rolle** im Admin Node (zum Beispiel `api_sms`): Sie erscheint dann in der Liste. Das Serverprotokoll zeigt dann „API „sms“ GET /v1/channels -> 200“, und die Liste der verbundenen Benutzer zeigt „sms“ mit seiner Rolle.
   Ein grüner Punkt neben jedem Schlüssel zeigt, dass seine Verbindung zum Server funktioniert; sonst wird der Grund angezeigt (Rolle gelöscht, Verbindung verloren …).
4. Der **Fingerabdruck des HTTPS-Zertifikats** wird angezeigt: Clients müssen ihn prüfen oder fest hinterlegen.

Offenes Netzwerk: Öffne auch den TCP-Port in der Windows-Firewall (die Anwendung verwaltet nur die UDP-Regel für die Sprache). Ist der TCP-Port bereits belegt, bleibt die bisherige Einstellung erhalten und der Fehler wird erklärt.

**Eigenständig (`riftcom-api`)**:

    riftcom-server token api                      (Privilegschlüssel für die erste Verbindung des Dienstes)
    riftcom-api key new my-site                   (API-Schlüssel für ein aufrufendes Programm, nur einmal angezeigt)
    riftcom-api myserver.com:9987 --password SECRET --token RFC-XXXX-... --fingerprint AAAA-BBBB-... --self-signed --listen 127.0.0.1:8443

HTTPS ist eingebaut: `--cert` / `--key` für ein vorhandenes Zertifikat (zum Beispiel Let's Encrypt) oder `--self-signed` (der SHA-256-Fingerabdruck wird angezeigt: Hinterlege ihn mit `curl --pinnedpubkey` oder `--cacert riftcom_api_cert.pem`).
Standardmäßig lauscht der Dienst nur auf `127.0.0.1`; kein unverschlüsseltes HTTP. Geht die Verbindung zum Riftcom-Server verloren, beendet sich der Dienst: Starte ihn mit einer geplanten Aufgabe neu.

**Authentifizierung**: `Authorization: Bearer RFA-…` bei jeder Anfrage (sonst 401). Ein Schlüssel pro Programm, widerrufbar; das Protokoll zeigt, welcher Schlüssel was getan hat, nie den Inhalt der Anfragen.

**Routen** (JSON; `{id}` = Kanalnummer; ein Benutzer wird über die Sitzungsnummer oder die stabile 16-stellige hexadezimale Kennung bezeichnet):

| Methode und Route | Zweck |
|---|---|
| `GET /v1/me` | die Rollen und Berechtigungen des Dienstes, Serverversion |
| `GET /v1/channels`, `GET /v1/channels/{id}` | Kanäle (Baum über `parent`, Zugriffsrollen, Anwesende) |
| `POST /v1/channels` | erstellen: `name`, `parent` (Nummer oder `null`), `max_users`, `bitrate_kbps`, `password`, `groups` |
| `PATCH /v1/channels/{id}` | ändern (optionale Felder; `password: null` entfernt den Schutz) |
| `POST /v1/channels/{id}/move` | `{ "parent": n \| null, "index": k }` |
| `POST /v1/channels/{id}/default` | Ankunftskanal |
| `DELETE /v1/channels/{id}` | löschen |
| `GET /v1/channels/export[?passwords=true]`, `POST /v1/channels/import[?replace=true]` | vollständige JSON-Liste (dieselben Regeln wie im Admin Node: alles oder nichts) |
| `GET /v1/users` | verbundene Benutzer, mit ihren Rollen |
| `POST /v1/users/{u}/roles` `{ "role": … }`, `DELETE /v1/users/{u}/roles/{role}` | eine Rolle geben / entziehen |
| `POST /v1/users/{u}/move` `{ "channel": n }` | verschieben |
| `GET /v1/roles`, `POST /v1/roles`, `PATCH /v1/roles/{name}`, `DELETE /v1/roles/{name}` | Rollen (`permissions` sichtbar mit `manage_groups`) |
| `POST /v1/tokens` `{ "role": … }` | einmaliger Privilegschlüssel |

„Kategorien“ sind Kanäle, die andere enthalten. Codes: 200/201 Erfolg; 400 fehlerhafte Anfrage; 401 ungültiger Schlüssel; 403 unzureichende Rechte; 404 unbekannt; 409 existiert bereits;
422 vom Server abgelehnter Wert (die Meldung erklärt es); 503/504 Server nicht erreichbar. Befehle werden **nacheinander** ausgeführt. Kanalpasswörter werden nie zurückgegeben.

    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" https://127.0.0.1:8443/v1/channels
    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
         -d '{"name":"Pit A","parent":7,"max_users":4,"groups":["commissioner"]}' https://127.0.0.1:8443/v1/channels

*Bekannte Einschränkung*: Flüsterlisten sind Einstellungen des jeweiligen Clients, der Server kennt sie nicht: Die API kann sie weder lesen noch ändern (sie werden per Export / Import geteilt, siehe oben).

## Anpassen: Designs und Layout

### Layout

- **Linkes Menü auf Symbole eingeklappt**: Schaltfläche „Menü einklappen“ am unteren Ende des Menüs (dieselbe Schaltfläche öffnet es wieder).
- **Rechtes Panel (Inspektor) ausblendbar**: Schaltfläche rechts in der oberen Leiste.
- **Größe mit der Maus ändern**: Ziehe den Rand zwischen Menü und Inhalt, zwischen Kanalliste und Chat sowie zwischen Chat und Inspektor. **Doppelklick**: Originalgröße.
  Per Tastatur: Wähle einen Teiler aus (Tab) und nutze dann die Pfeile links / rechts (Umschalt: größerer Schritt). Ziehst du das Menü unter 130 px, klappt es auf Symbole ein.

Diese Einstellungen werden auf dem Computer gespeichert.

### Designs

Einstellungen → **Design**, mit sofortiger Vorschau („Abbrechen“ kehrt zum gespeicherten Design zurück). Vier Designs sind mitgeliefert: **Riftcom sombre** (Original), **Cendre** (sanftes Grau, Stahlblau), **Indigo** (Anthrazit, Indigo-Akzent) und **Clair** (hell). Die Namen der Designs werden nicht übersetzt.
Die Statusfarben (Grün verbunden, Bernstein Warnung, Rot Fehler) behalten in jedem Design ihre Bedeutung.

**Ein Design erstellen** (ein Texteditor genügt: keine Werkzeuge, keine Kompilierung):

1. Einstellungen → **Design-Ordner** (oder von Hand der Ordner `themes` neben `settings.json`, in `%APPDATA%\Riftcom`).
2. Lege darin einen Ordner an (Kleinbuchstaben, Ziffern, `-` oder `_`; zum Beispiel `mein-design`), der Folgendes enthält:
   - `theme.css` — die Farben (nimm `themes/riftcom-sombre/theme.css`, das mit der Anwendung mitgeliefert wird, als Vorlage);
   - `theme.json` (optional): `{ "name": "Mein Design", "author": "Ich", "scheme": "dark" }` (`scheme`: `dark` oder `light`, für native Kontrollkästchen, Menüs und Bildlaufleisten).
3. Öffne die Einstellungen erneut: Das Design erscheint in der Liste.

`theme.css` definiert Variablen in `:root` neu. Eine Farbe wird als **drei Zahlen „R G B“** geschrieben, durch Leerzeichen getrennt (`--accent: 88 101 242;`). Jede nicht neu definierte Variable behält den Wert des Originaldesigns.

| Variable | Zweck |
|---|---|
| `--bg-base`, `--bg-surface`, `--bg-elevated`, `--bg-hover` | Hintergrund der Seite, der Panels und Leisten, der erhabenen Elemente (Felder, Karten), beim Darüberfahren |
| `--border-subtle`, `--border-strong` | dünne / kräftige Ränder |
| `--text-1`, `--text-2`, `--text-2b`, `--text-3`, `--text-4`, `--text-5` | Text, vom stärksten bis zum dezentesten; `--level-off`: nicht leuchtende Pegelanzeige |
| `--accent` | gefüllte Schaltflächen; `--accent-soft`: Tönungen (helle Hintergründe, Ränder, Ringe); `--accent-text`, `--accent-text-hi`: Akzenttext; `--on-accent`: Text auf dem Akzent |
| `--ok`, `--err`, `--warn`, `--violet` (und ihre `-hi`-Variante) | Textfarben der Zustände (grün, rot, bernstein, violett) |
| `--font-sans`, `--font-mono` | Schriftarten |
| `--nav-w`, `--list-w`, `--insp-w` | Anfangsbreiten von Menü, Kanalliste und Inspektor |

`theme.css` kann auch beliebige CSS-Regeln enthalten, um weiterzugehen (siehe die letzte Regel des Designs Indigo, die die aktive Navigationsschaltfläche gefüllt darstellt).

**Sicherheit**: Ein Design ist CSS, nie Code: Es kann weder ein Skript ausführen noch sich mit dem Internet verbinden. Es kann aber das Aussehen jedes Elements verändern:
**Installiere nur Designs von Personen, denen du vertraust**.

## Zu sichernde Dateien

| Datei | Wo | Wozu |
|---|---|---|
| `identity.key` | `%APPDATA%\Riftcom` (Client) | deine Identität und deine Rollen. **Gib sie nie weiter.** Zum PC-Wechsel kopierst du sie. |
| `riftcom_server.key` | Datenordner des Servers | die Identität des Servers: Ohne sie sieht jeder Client einen **anderen Fingerabdruck**, und Identitäten (Rollen, Sperren) werden nicht mehr erkannt. **Sichere sie, gib sie nie weiter.** |
| `riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_welcome.json`, `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` | Datenordner des Servers | Kanäle, Rollen, wer was hat, Sperren, Willkommensnachricht, Name und Bilder des Servers. |
| `riftcom_api_<Name>_<…>.key` | Datenordner des Servers | Identität jedes API-Schlüssels der Server-Anwendung (trägt dessen Rolle: geheim; wird gelöscht, wenn der Schlüssel entfernt wird). `riftcom_api.key` ist die von `riftcom-ctl` / dem eigenständigen `riftcom-api` verwendete. |
| `settings.json`, `known_servers.txt`, `volumes.json`, `sounds\`, `soundboard.json`, `soundboard\` | `%APPDATA%\Riftcom` (Client) | Einstellungen, vertrauenswürdige Fingerabdrücke und die für jede Person gewählte Lautstärke; eigene Töne; Raster und Töne des Soundboards. Es wird dort kein Passwort gespeichert. |

Das Deinstallieren löscht diese Ordner **nie**.

## Sicherheit

**Was geschützt ist**
- Sprache, Spitznamen und Passwörter sind **verschlüsselt und authentifiziert** (ChaCha20-Poly1305), mit Sitzungsschlüsseln und **Forward Secrecy**: Eine Aufzeichnung des Datenverkehrs bleibt unlesbar, auch wenn der Serverschlüssel später durchsickert.
- **Server-Imitation** wird dank des hinterlegten Fingerabdrucks erkannt; das Passwort wird erst nach der Prüfung gesendet.
- Gefälschte, wiedereingespielte oder Pakete unbekannter Herkunft werden ignoriert. Passwortversuche: Adresse nach 5 Fehlschlägen 60 Sekunden lang gesperrt. Der Server antwortet nie auf ungültige Pakete, und seine Antworten sind kleiner als die Anfragen (keine Verstärkung).
- Kein Serverpasswort wird in die Einstellungen des Clients geschrieben; die, die du speichern lässt, kommen in den Windows-Speicher. Kanalpasswörter werden gehasht (PBKDF2-SHA256).

**Was (noch) nicht geschützt ist**
- Ein Beobachter im Netzwerk kann erahnen, *wann* jemand spricht, und die Paketgrößen (bei Opus mit variabler Bitrate unvermeidlich).
- Bei der allerersten Verbindung kann ein aktiver Angreifer, der genau in diesem Moment anwesend ist, sich dazwischenschalten, wenn der Fingerabdruck nicht verglichen wird: **Vergleiche den Fingerabdruck immer**.
- Privatnachrichten sind nicht Ende-zu-Ende-verschlüsselt (siehe oben).
- Der Opus-Decoder ist `unsafe-libopus` (die offizielle libopus, nach Rust übersetzt: derselbe Audiostrom, nichts zu installieren). Ein Wechsel zur originalen libopus ist vor einer breiten Verbreitung geplant.
- Die Server-Anwendung speichert das Serverpasswort **im Klartext** in `server_settings.json`: Schütze diesen Ordner.

## Versionen und Updates

- Nummerierung `0.<Meilenstein>.<Korrektur>`. Das **Netzwerkprotokoll** hat eine eigene Nummer (derzeit 10): Ein Client und ein Server verstehen sich nur, wenn sie übereinstimmt.
- Bei einer anderen Version zeigt die Anwendung „Server zu alt: Aktualisiere ihn“ oder „Server neuer: Aktualisiere deinen Client“, statt zu schweigen.
- **Aktualisiere immer zuerst den Server, dann die Clients.** Die Client-Version steht unter dem Logo (beim Darüberfahren: Protokollversion), die des Servers in der Kopfzeile.
- Zum Aktualisieren klicke im Client (ab 0.27.0) oder in der Server-Anwendung (ab 0.28.0) auf *Aktualisieren* oder führe den neuen Installer aus: Deine Daten bleiben unberührt.
- **Hinweis auf neue Versionen**: Beim Start (höchstens einmal pro Stunde) und danach einmal am Tag, solange er geöffnet bleibt, fragt der Client bei GitHub die zuletzt veröffentlichte Version ab.
  Ist sie neuer, bietet ein **Banner innerhalb der Anwendung** (nie ein Fenster über deinem Spiel) *Aktualisieren*, *Diese Version überspringen* oder *Später* an.
  Unter Windows lädt *Aktualisieren* den Installer herunter, prüft seine Signatur und schließt, installiert und startet dann die Anwendung neu. Bist du mit einem Server verbunden, wird nichts unterbrochen, bis du auf *Installieren und neu starten* klickst. Bei einem Fehler öffnet die Schaltfläche *Herunterladen* die Release-Seite.
  Es werden keine Informationen über dich gesendet, und ohne dein Zutun wird nichts installiert. Einstellungen → *Benachrichtigen, wenn eine neue Version verfügbar ist* zum Abschalten, oder *Jetzt prüfen* zum Testen auf Abruf. Die Antwort öffnet sich in einem Fenster der Anwendung.
- **Auch die Server-Anwendung warnt**: ein Banner oben im Dashboard (*Aktualisieren* / *Diese Version überspringen* / *Später*). Sobald der Installer heruntergeladen und geprüft ist, zeigt sie, **wie viele Personen verbunden sind**, und wartet auf deine Zustimmung, bevor der Server unterbrochen wird; ist niemand da, installiert sie sofort. Der Server startet von selbst neu, danach verbinden sich die Clients wieder. Da der Server wochenlang läuft, ohne geöffnet zu werden, prüft er stündlich erneut ob seit dem letzten Aufruf bei GitHub ein Tag vergangen ist. Das Kontrollkästchen befindet sich in den Dashboard-Einstellungen und wirkt sofort, ohne den Server neu zu starten. Der Kommandozeilen-Server prüft nichts.
- Kommst du von **OpenVox** (dem früheren Namen des Projekts)? Beim ersten Start **kopiert** Riftcom (ohne etwas zu löschen) Identität, Einstellungen, bekannte Server und, auf Serverseite, Schlüssel, Kanäle, Rollen und Identitäten: Fingerabdruck und Rollen bleiben erhalten.
  Die Installer deinstallieren OpenVox. Wenn alles funktioniert, kannst du `%APPDATA%\OpenVox` und `%APPDATA%\OpenVox Server` von Hand löschen (sichere vorher `identity.key` und `openvox_server.key`).

## Fehlerbehebung

- **Niemand kann sich mit dem Server verbinden**: Firewall (UDP-Regel von Riftcom Server; Schaltfläche „Regel reparieren“), Portweiterleitung im Router, richtiger Port, richtiges Passwort. Das Serverprotokoll sagt, warum ein Client abgelehnt wird.
- **„Ich höre nichts“ / „niemand hört mich“**: Wähle in den Einstellungen das richtige Gerät, prüfe, ob Windows das Mikrofon erlaubt und ob dein Sprachschwellenwert nicht zu hoch ist (der grüne Balken muss die orange Marke überschreiten).
- **Push-to-Talk funktioniert in einem Spiel nicht**: Starte Riftcom als Administrator, wenn das Spiel es ist.
- **Das Antivirenprogramm meldet den Server-Installer** („Trojan“ o. Ä.): Das ist ein *Fehlalarm*, häufig bei einem neuen, unsignierten Programm, das die Firewall öffnet, mit Windows startet und kein Fenster hat. Riftcom verwendet weder PowerShell noch codierte Befehle.
  Du kannst die Datei bei Microsoft melden (<https://www.microsoft.com/wdsi/filesubmission>, „Software developer“) oder `%LOCALAPPDATA%\Riftcom Server` ausnehmen. Die eigentliche Lösung ist, die ausführbare Datei zu signieren.
- **Das gespeicherte Passwort funktioniert nicht**: Die Anwendung sagt dir, ob der Windows-Speicher es verweigert oder nichts findet; gib das Passwort erneut ein.
- **„Anderer Fingerabdruck“**: Der Server hat sich geändert (neu installiert ohne seine `riftcom_server.key`) oder jemand fängt den Verkehr ab. Akzeptiere erst nach Rücksprache mit dem Administrator; zur Bestätigung musst du `ERSETZEN` eingeben.

## Aus dem Quellcode bauen

Voraussetzungen (Windows): Rust, Visual-Studio-C++-Buildtools, `cargo install tauri-cli --locked` (WebView2 gehört zu Windows 11).

    cargo test                                        (Tests des gesamten Projekts)
    cargo build --release -p riftcom-server           (Kommandozeilen-Server)
    docker build -t riftcom-server .                  (Docker-Image des Servers)
    cd apps\desktop        && cargo tauri build       (Client-Installer: src-tauri\target\release\bundle\nsis\)
    cd apps\server-desktop && cargo tauri build       (Server-Installer)

Aufbau: `crates/protocol` (Nachrichten, Verschlüsselung), `crates/server`, `crates/client`, `crates/app` (Engine der Desktop-Anwendung, ohne Oberfläche), `crates/api` (`riftcom-api`),
`apps/desktop` und `apps/server-desktop` (Tauri-2-Anwendungen, Weboberfläche in `ui/`). Jede Anwendung hat ihren eigenen Ordner `target`.
Ein eingebautes Design hinzufügen: Lege `apps/desktop/ui/themes/<id>/` an (dieselben Dateien) und trage es in `ui/themes/themes.js` ein; ein Neukompilieren von `ui/tailwind.css` (`npm run build:css`) ist nur nötig, wenn neue Tailwind-Klassen hinzukommen.
Netzwerk-Header und Verschlüsselungslabels behalten absichtlich den alten internen Namen „OpenVox“: Sie zu ändern würde bestehende Identitäten ungültig machen.
