# Änderungsprotokoll

Nummerierung: `0.<Meilenstein>.<Korrektur>`. Die Nummer des Netzwerk-**Protokolls** ist unabhängig: Ein Client und ein Server verstehen sich nur, wenn sie übereinstimmt.
Ändert sich das Protokoll, **aktualisiere zuerst den Server, dann die Clients**. Die vollständige Anleitung steht in der `README`.

## 0.37.0 — Echounterdrückung bei Lautsprechern (Protokoll 10, unverändert)

- **Echounterdrückung** (Einstellungen, standardmäßig aus): Wenn du über Lautsprecher hörst, schickt dein Mikrofon die von Riftcom abgespielten Stimmen und Sounds nicht mehr an die anderen zurück.
- Auf den Ton von Spielen oder anderen Programmen wirkt sie nicht. Mit einem Headset lass sie ausgeschaltet.
- Der Server ändert sich nicht.

## 0.36.3 — Abschluss der Übernahme eines Docker-Servers (Protokoll 10, unverändert)

- **Docker-Server**: Am Ende von `riftcom-docker adopt` lässt dich das Skript prüfen und bietet dann an, den alten Container zu löschen, wenn alles funktioniert, oder ihn wieder zu starten. Die Daten werden nie gelöscht.
- An den Windows-Anwendungen ändert sich nichts.

## 0.36.2 — Docker Compose vom Skript installiert (Protokoll 10, unverändert)

- **Docker-Server**: Fehlt Docker Compose, wird es mit der Antwort „y“ jetzt wirklich installiert. Die Antwort wurde ignoriert.
- An den Windows-Anwendungen ändert sich nichts.

## 0.36.1 — Docker-Skript (Protokoll 10, unverändert)

- **Docker-Server**: Ein einziges Skript, `install-docker.sh`, installiert, aktualisiert, stoppt, startet und konfiguriert die Server. Danach heißt es `riftcom-docker`.
- **Docker Compose** wird jetzt vorausgesetzt. Fehlt es, bietet das Skript die Installation unter Debian, Ubuntu und Mint an.
- **Server bereits von Hand gestartet**: `riftcom-docker adopt <container>` übernimmt ihn mit seinen Daten.
- An den Windows-Anwendungen ändert sich nichts.

## 0.36.0 — Bildausschnitt und angezeigte Rolle (Protokoll 10, unverändert)

- **Bildausschnitt**: Avatar und Serversymbol werden vor dem Senden zugeschnitten, wie das Banner.
- **Ganzes Bild**: Avatar, Symbol und Banner lassen sich verkleinern, bis das ganze Bild sichtbar ist. Der leere Bereich wird mit dem unscharfen Bild selbst gefüllt.
- **Avatar in den Einstellungen**: auch ohne Verbindung auswählbar.
- **Angezeigte Rolle**: Haben mehrere Rollen dieselbe Priorität, wird die mit den meisten Berechtigungen angezeigt, danach die alphabetisch erste. Die Reihenfolge der Vergabe spielt keine Rolle mehr. **Der Server muss aktuell sein.**

## 0.35.0 — lange Töne im Soundboard (Protokoll 10, unverändert)

- **Neue Berechtigung** `long_sounds` (*Lange Töne*): Rollen mit dieser Berechtigung senden Töne von bis zu 5 Minuten, zum Beispiel eine Hymne vor einem Rennen. Ohne sie bleibt die Grenze bei 30 Sekunden. Rollen mit allen Berechtigungen haben sie bereits.
- **Zuerst den Server aktualisieren**, dann die Clients, die solche Töne senden. Wer nur zuhört, muss nichts tun.

## 0.34.3 — neue Versionen früher angekündigt (Protokoll 10, unverändert)

- **Neue Version**: Client und Server-Anwendung suchen bei jedem Öffnen danach (höchstens einmal pro Stunde) und danach einmal am Tag, solange sie geöffnet bleiben. Vorher konnte der Hinweis bis zum nächsten Tag dauern.

## 0.34.2 — sichtbare Antwort auf „Jetzt prüfen“ (Protokoll 10, unverändert)

- **Jetzt prüfen** (Client und Server-Anwendung): Eine neue Version wird in einem Fenster der Anwendung angezeigt. Vorher erschien das Banner oben, außer Sichtweite. Die automatische Prüfung behält ihr dezentes Banner.

## 0.34.1 — klarere Tabs, Doppelklick (Protokoll 10, unverändert)

- Tabs: Stummgeschaltetes Mikrofon oder Headset ist auf jedem Tab zu sehen, auch wenn er nicht angezeigt wird.
- Doppelklick auf eine Person öffnet ihre Privatnachrichten.
- Oberfläche auf Englisch, Spanisch, Italienisch und Deutsch: Rollenberechtigungen, Tastenkombinationen und Kanaldetails sind jetzt übersetzt.

## 0.34.0 — Linux-Server (Protokoll 10, unverändert)

- **Linux-Server** für VPS, Raspberry Pi oder PC (x86_64 und 64-Bit-ARM), mit einem einzigen Skript installiert. Er läuft als Dienst, startet mit dem Rechner und kann mehrere Server betreiben.
- **Docker-Image** mit einem fertigen Beispiel für zwei Server.
- **`riftcom-server`**: ein einziger Datenordner (`--data`), Einstellungen über Umgebungsvariablen, Passwort in einer Datei und sauberes Beenden.
- Die Dateien sind dieselben wie unter Windows: Ein Server kann umziehen und seinen Fingerabdruck behalten.
- An den Windows-Anwendungen ändert sich nichts. Die REST-API für Linux folgt später.

## 0.33.1 — sortierbare Tabs und Server (Protokoll 10, unverändert)

- **Tabs**: Ziehe einen Tab, um ihn zu verschieben. Die Taste „nächster Tab“ folgt dieser neuen Reihenfolge.
- **Server Hub**: Ziehe eine Zeile, um die Reihenfolge deiner Server zu ändern. Sie bleibt beim nächsten Start erhalten.
- Auf der Serverseite ändert sich nichts.

## 0.33.0 — Anpassung und mehrere Server (Protokoll 10, unverändert)

- **Anpassung**: Gib deinem Server Namen, Symbol und Banner, im neuen Reiter *Server* des Admin Node. Alle sehen sie sofort, anstelle der Adresse.
- **Der Client merkt sich** Symbol und Namen jedes Servers: Der Server Hub zeigt sie auch ohne Verbindung. Ändert ein Server sein Symbol, ersetzt das neue das alte.
- **Anzahl der Plätze** von 2 bis 512 einstellbar, auf Wunsch mit reservierten Plätzen.
- **Neue Rechte** `edit_server` (anpassen) und `reserved_slot` (reservierte Plätze nutzen). Rollen mit allen Rechten haben sie bereits.
- **Mehrere Server** in derselben Anwendung, jeder mit eigenem Port, Passwort, eigenen Kanälen, Rollen und Sperren. Dein bisheriger Server ändert sich nicht: Er wird der erste in der Liste.
- **Voller Server**: Ein Privilegschlüssel geht nicht mehr verloren, wenn alle Plätze belegt sind.
- Aktualisiere zuerst den **Server**, dann die Clients. Ältere Versionen verbinden sich weiterhin, ohne die Anpassung zu sehen.

## 0.32.0 — Tabs, mehrere Server gleichzeitig (Protokoll 10, unverändert)

- **Tabs**: Öffne mit der Schaltfläche **+** weitere Verbindungen, bis zu acht, zu anderen Servern oder zum selben. Jeder Tab hat seinen eigenen Kanal und Chat.
- **Automatisches Mikrofon**: Es spricht nur im aktiven Tab und schweigt in den anderen, die du in einstellbarer Lautstärke weiter hörst. Ein Klick oder eine Taste, auch im Spiel, wechselt zwischen beiden.
- **Anzeigen** in den anderen Tabs: Jemand spricht, flüstert dir zu oder hat dir geschrieben.
- **Neue Berechtigung** `double_connection`: zweimal mit demselben Server verbinden, in zwei Kanälen. Eine kleine **2** kennzeichnet die zweite Verbindung. Rollen mit allen Berechtigungen haben sie bereits.
- Nach einer Unterbrechung nimmt jeder Tab seinen Platz wieder ein, ohne einen „Geist“ zu hinterlassen.
- Aktualisiere für die doppelte Verbindung zuerst den **Server**. Verschiedene Server funktionieren sofort.

## 0.31.0 — Soundboard (Protokoll 10, unverändert)

- **Soundboard**: ein Raster aus Tönen, die du per Klick oder Taste abspielst, auch im Spiel. Du wählst die Anzahl der Zeilen und Spalten und für jedes Feld Name, Farbe, Datei (höchstens 30 Sekunden), Lautstärke und Ziel: deinen Kanal oder ein Whisper-Profil.
- **Neue Berechtigung** `soundboard`: Das Menü erscheint nur für Rollen, die sie haben. Rollen mit allen Berechtigungen haben sie bereits.
- **Mikrofon während des Tons stumm**, pro Feld einstellbar. Mit *Nur für mich abspielen* probierst du, ohne zu stören, und *Stop* hält alles an.
- **Teilen**: Exportiere dein Raster mit den Tönen oder importiere das einer anderen Person. Tasten werden nicht geteilt.
- Aktualisiere zuerst den **Server**: Ohne ihn gibt es die Berechtigung nicht und das Menü bleibt verborgen. Ältere Clients hören die Töne ohne Aktualisierung.

## 0.30.0 — Willkommensnachricht und Töne (Protokoll 10, unverändert)

- **Willkommensnachricht**: Schreibe im Admin Node einen Text, der bei jeder Verbindung gezeigt wird, im Chat oder in einem Fenster. `{pseudo}` wird zum Namen der Person.
- **Neue Berechtigung** `edit_welcome`, um festzulegen, welche Rollen sie ändern dürfen. Rollen mit allen Rechten haben sie bereits.
- **Töne**, wenn du einen Kanal betrittst, wenn jemand kommt oder geht, beim Verbindungsende und, wenn du willst, bei privaten Nachrichten. Vier Stile, eigene Lautstärke und auf Wunsch deine eigenen Dateien.
- **Keine Tonsalven**: Fünfzig auf einmal verschobene Personen erzeugen nur einen Ton. Bei stummgeschaltetem Kopfhörer kein Ton.
- Aktualisiere den **Server** und dann die Clients, um die Willkommensnachricht zu erhalten. Ältere Clients verbinden sich weiterhin, ohne sie zu sehen.
- **Weißes Symbol behoben**: Nach Deinstallation und Neuinstallation zeigt die Taskleiste wieder das Riftcom-Symbol. In diesem Fall musst du es neu anheften; ein Ein-Klick-Update behält es bei.
- **Installer**: Über einer älteren Version schlägt er jetzt vor, die neue direkt zu installieren, ohne zu deinstallieren. Einstellungen und angeheftetes Symbol bleiben erhalten.

## 0.29.1 — Lautstärke pro Person (Protokoll 10, unverändert)

- **Wirksamere Lautstärke pro Person**: Bei 200 % klingt die Person etwa doppelt so laut (+10 dB statt +6).
- **Kein Übersteuern mehr**: Ein Limiter hält Spitzen zurück, statt sie abzuschneiden, auch wenn mehrere Personen gleichzeitig laut sprechen.
- **Lautstärke gespeichert** für jede Person und jeden Server, auch nach einer Wiederverbindung, einem Neustart oder einem neuen Spitznamen. Eine auf 0 % gestellte Person ist in der Liste markiert.
- Erzwungene Durchsagen: mit mindestens 100 % zu hören; eine von dir erhöhte Lautstärke bleibt erhalten.

## 0.29.0 — sichtbares Flüstern und kleine Fenster (Protokoll 10, unverändert)

- **Man sieht, wer dir zuflüstert**: Der Avatar ist in der Farbe der Rolle umrandet, mit einem Lautsprecher neben dem Namen oder einem Megafon bei einer erzwungenen Durchsage. Nur die Empfänger des Flüsterns sehen das.
- **Kanal per Rechtsklick hinzufügen**, direkt im Hauptfenster: in der Kanalliste (*Neuer Kanal…*) oder auf einem Kanal (*Unterkanal hinzufügen…*), für alle, die Kanäle verwalten dürfen.
- **Admin Node** erscheint nur noch für Personen mit Verwaltungsrechten.
- **Kleine Fenster**: Der Chat behält immer eine brauchbare Breite, die Spalten werden von selbst schmaler und kehren danach zur gewählten Breite zurück; keine überlappenden Texte und kein verschwindender *Senden*-Knopf mehr.

## 0.28.1 — Wartung (Protokoll 10, unverändert)

- **Server-Anwendung**: Die Schaltflächen unten im Dashboard sind ausgerichtet und gruppiert; *Beenden* steht für sich.
- API-Schlüssel: Das Feld für den Schlüsselnamen, das zusammengedrückt und fast unsichtbar war, hat wieder genug Platz.

## 0.28.0 — Server-Update mit einem Klick (Protokoll 10, unverändert)

- **Server-Anwendung: Updates werden aus dem Dashboard heraus installiert.** Das Banner bietet *Aktualisieren* an: Der Download läuft, während der Server weiterarbeitet, danach wird die Anwendung installiert und startet zusammen mit dem Server neu.
- **Niemand wird ohne deine Zustimmung getrennt**: Das Banner zeigt, wie viele Personen verbunden sind, und wartet, bis du auf *Installieren und neu starten* klickst. Ist niemand da, wird sofort installiert. Die Clients verbinden sich danach von selbst wieder.
- Derselbe Schutz wie beim Client: Ein Installer, dessen Signatur oder Version nicht passt, wird abgelehnt.
- Für die Server-Anwendung wird diese Version noch von Hand installiert; die folgenden brauchen nur einen Klick.

## 0.27.1 — Wartung (Protokoll 10, unverändert)

- Erste Version, die das Update mit einem Klick den Clients mit 0.27.0 anbietet. Bei der Nutzung ändert sich nichts.
- Die Server-Tests sind von einer eventuellen alten OpenVox-Installation auf demselben PC isoliert.

## 0.27.0 — Update mit einem Klick (Protokoll 10, unverändert)

- **Windows-Client: Updates werden aus der Anwendung heraus installiert.** Das Banner bietet *Aktualisieren* an: Der Download läuft im Hintergrund, danach schließt sich die Anwendung, wird installiert und startet neu. Bist du mit einem Server verbunden, wartet sie, bis du auf *Installieren und neu starten* klickst.
- **Signierte Updates**: Ein Installer, dessen Signatur oder Version nicht passt, wird abgelehnt. Bei einem Fehler öffnet die Schaltfläche wie bisher die Download-Seite.
- Diese Version muss noch von Hand installiert werden; für die nächsten genügt ein Klick. Die Server-Anwendung benachrichtigt weiterhin nur.

## 0.26.0 — Spanisch, Italienisch und Deutsch (Protokoll 10, unverändert)

- **Drei neue Sprachen** für den Client und die Server-Anwendung: Spanisch, Italienisch und Deutsch (Einstellungen → Sprache). Es sind maschinelle Übersetzungen: Eine Durchsicht durch Muttersprachler ist willkommen.
- Die README und dieses Änderungsprotokoll gibt es in diesen Sprachen; die Installer bieten die Seite in der Windows-Sprache an (auch der Installationsassistent selbst ist in diesen Sprachen verfügbar). Das Menü des Symbols ist ebenfalls übersetzt.
- Beim Bestätigen eines geänderten Fingerabdrucks wird das in der aktuellen Sprache angezeigte Wort akzeptiert (REEMPLAZAR, SOSTITUISCI, ERSETZEN …), zusätzlich zu REMPLACER und REPLACE.

## 0.25.6 — Versionshinweis (Protokoll 10, unverändert)

- Die Prüfung „einmal am Tag“ wird nicht mehr als erledigt markiert, wenn GitHub nicht geantwortet hat oder noch keine Version veröffentlicht war: Ein Fehler blockiert den Hinweis nicht mehr für 23 Stunden. Der Client prüft außerdem stündlich erneut.

## 0.25.5 — Server-Anwendung (Protokoll 10, unverändert)

- **Die Server-Anwendung warnt vor neuen Versionen**: Banner im Dashboard (Herunterladen / Diese Version überspringen / Später), höchstens einmal am Tag geprüft (der Server prüft stündlich erneut, da er lange geöffnet bleibt), Kontrollkästchen und Schaltfläche „Jetzt prüfen“.

## 0.25.4 — Darstellung auf GitHub (Protokoll 10, unverändert)

- README: Logo, Badges, Screenshots (auf Französisch und Englisch) und eine Funktionsliste oben auf der GitHub-Seite; dieser Block ist in den mit der Anwendung installierten Seiten nicht enthalten.

## 0.25.3 — Dokumentation (Protokoll 10, unverändert)

- `deploy/windows`: Anleitung und Installationsskript allgemein gehalten (kein Bezug mehr auf einen bestimmten Host oder Server).

## 0.25.2 — Bereitstellungsskripte (Protokoll 10, unverändert)

- **`deploy/windows`**: Das Installationsskript suchte noch nach dem alten Schlüsselpräfix (`OVX-`) und zeigte daher den Administrator-Privilegschlüssel des ersten Starts (`RFC-…`) nie an; behoben. Das Protokoll wird ab 5 MB beiseitegelegt. Die Anleitung wurde aufgefrischt (alter Protokollabschnitt entfernt, Verweise auf die Server-Anwendung und die Release-Seite).

## 0.25.1 — GitHub-Repository (Protokoll 10, unverändert)

- Der Hinweis auf neue Versionen fragt jetzt das Repository `caterkiller2006/riftcom` ab. `.gitignore` schließt auch `.lnk`-Verknüpfungen aus.

## 0.25.0 — Veröffentlichung (Protokoll 10, unverändert)

- **Projekt bereit für GitHub**: MPL-2.0-Lizenz (`LICENSE`), `SECURITY.md`, `CONTRIBUTING.md`, Vorlagen für Tickets, `.gitignore` (das Schlüssel und lokale Einstellungen fernhält).
- **GitHub Actions**: Tests bei jeder Änderung (`ci.yml`); bei jedem Tag `vX.Y.Z` werden die Windows-Installer von Client und Server-Anwendung gebaut und veröffentlicht (`release.yml`).
- **Client: Hinweis auf neue Versionen** — Banner innerhalb der Anwendung (Herunterladen / Diese Version überspringen / Später), höchstens einmal am Tag geprüft, in den Einstellungen einstellbar und auf Abruf testbar. Die automatische Ein-Klick-Aktualisierung folgt.

## 0.24.3 — Installer (Protokoll 10, unverändert)

- **Die Anheftung an die Taskleiste übersteht Updates** (Client und Server-Anwendung): Der Installer legt die angeheftete Verknüpfung vor dem Deinstallieren der alten Version beiseite und setzt sie danach wieder ein. Der Schutz gilt ab dem *nächsten* Update (der Deinstaller der alten Version muss ihn kennen).

## 0.24.2 — Korrekturen und Verbesserungen (Protokoll 10, unverändert)

**Server-Anwendung**
- **Ein API-Schlüssel = eine eigene Identität**: Sein **Name wird zu seinem Spitznamen** auf dem Server, und du wählst seine **Rolle** beim Erstellen (die Rolle „api“ ist nicht mehr zwingend). Mehrere APIs lassen sich in den Protokollen und in der Liste der verbundenen Benutzer unterscheiden.
  Ein Punkt zeigt, ob die Verbindung jedes Schlüssels funktioniert. Für besondere Rechte erstelle zuerst eine Rolle im Admin Node.
- **API-Aufrufe stehen im Serverprotokoll**, mit dem Namen des Schlüssels.
- **Protokolle auf der Festplatte mit Rotation** (`logs\`, 5 MB pro Datei, höchstens 6 Dateien, also 30 MB) und eine Schaltfläche **Protokollordner öffnen**.
- Früher erstellte API-Schlüssel funktionieren weiter (Rolle „api“; sie verbinden sich mit ihrem Namen als Spitznamen neu).

**Client**
- **Direktverbindung**: Schaltfläche *Diesen Server im Server Hub speichern …*, die den Hub mit ausgefülltem Formular öffnet.
- **Die Audioleiste unten (Mikrofon, Headset, Schwelle, Lautstärke, Trennen) bleibt auf jeder Seite sichtbar**: Whisper, Server Hub und Admin Node.
- **Kanalliste**: Benutzer werden nach dem Gewicht ihrer höchsten Rolle sortiert (ein Admin über einem Piloten), dann alphabetisch.
- **Server Hub**: Du kannst dich mit einem anderen Server verbinden, ohne zum Sprach-Client zurückzukehren; eine Warnung weist darauf hin, dass du vom aktuellen getrennt wirst.

## 0.24.1 — Korrektur (Protokoll 10, unverändert)

- **Eingeklapptes Menü: Logo und Symbole korrigiert** (das Logo ist nicht mehr verzerrt, die Symbole sind in ihrer Hervorhebung zentriert; das Badge für Privatnachrichten bleibt erhalten).
- **Englisch: Bestätigen eines geänderten Fingerabdrucks** akzeptierte nur „REMPLACER“, obwohl der Bildschirm „REPLACE“ verlangte: Jetzt werden beide akzeptiert.
- **Dokumentation**: README und Änderungsprotokoll neu geschrieben, auf Französisch und Englisch. Die Installer kopieren sie neben das Programm (HTML-Seiten) und bieten an, sie am Ende der Installation zu öffnen.

## 0.24.0 — Meilenstein 24 (Protokoll 10, unverändert)

**Einstellbares Layout**
- Das linke Menü lässt sich **auf Symbole einklappen**; das rechte Panel (Inspektor) lässt sich **ausblenden**.
- **Teiler lassen sich mit der Maus ziehen** (Menü, Kanalliste, Inspektor); Doppelklick = Originalgröße; Pfeiltasten; die Einstellungen werden gespeichert.

## 0.23.1 — Korrektur (Protokoll 10, unverändert)

- **Behoben: Rollenfarben, Einrückungen und Punkte waren verschwunden** im Admin Node und anderswo (ein technischer Nebeneffekt der Designs).
- **Name und Farbe der Administratorrolle sind bearbeitbar**: Eine Rolle mit allen Berechtigungen kann jede Rolle umbenennen und umfärben, auch ihre eigene („Admiral“, „Big Boss“ …).
  Ihre Priorität und ihre Rechte bleiben eingefroren; der Server lehnt alles andere ab.
- Aktualisiere den Server, um vom Umbenennen von Rollen zu profitieren.

## 0.23.0 — Meilenstein 23 (Protokoll 10, unverändert)

**Designs**
- Vier eingebaute Designs (**Riftcom sombre**, **Cendre**, **Indigo**, **Clair**), in den Einstellungen mit sofortiger Vorschau wählbar.
- **Eigene Designs**: ein Ordner mit einer Datei `theme.css`, ohne Werkzeuge und ohne Neukompilierung; Schaltfläche „Design-Ordner“ in den Einstellungen. Anleitung in der README.
- **Rollenfarben immer lesbar**: Der Text einer fast schwarzen (oder fast weißen oder pastellfarbenen) Rolle wird je nach Design aufgehellt oder abgedunkelt; der Punkt behält die echte Farbe.

## 0.22.0 — Meilenstein 22 (Protokoll 10, unverändert)

- **Mehrere Personen auswählen**: Strg + Klick (hinzufügen / entfernen) und Umschalt + Klick (Bereich).
- **Flüstern**: eine Auswahl oder einen Kanal (seine Anwesenden) zu einem Profil hinzufügen oder ein Profil mit diesen Personen erstellen (höchstens 16 Empfänger).
- **Rollen im Block**: eine Rolle für eine Auswahl, die Anwesenden eines Kanals oder eine einzelne Person geben oder entziehen, mit einer Zusammenfassung.

## 0.21.0 — Meilenstein 21 (Protokoll 10, unverändert)

- **In die Server-Anwendung integrierte REST-API**: Karte „REST-API (HTTPS)“ im Dashboard (aktivieren, Port, Netzwerkzugriff, API-Schlüssel mit einem Klick erstellen und widerrufen,
  Fingerabdruck des Zertifikats). Sie startet mit dem Server neu und gibt sich selbst die Rolle `api`. `riftcom-api` bleibt als eigenständiges Programm verfügbar.

## 0.20.0 — Meilenstein 20 (Protokoll 10, unverändert)

- **Privatnachrichten**: Der Avatar der anderen Person wird angezeigt.
- **Tasten**: Die Namen folgen dem tatsächlichen Tastaturlayout (AZERTY eingeschlossen: „&“, „é“, „!“ …); mehr Tasten sind nutzbar (Pause, Num-Taste, Medientasten …).
- **Gespeichertes Passwort**: keine stillen Fehler mehr (der Windows-Speicher wird nach dem Speichern erneut gelesen, und Probleme werden erklärt).
- **Rauschunterdrückung** (Option in den Einstellungen, lokale Berechnung, standardmäßig aus).

## 0.19.0 — Meilenstein 19 (Protokoll 10, unverändert)

- **REST-API über HTTPS: `riftcom-api`**: Kanäle, Benutzer, Rollen, Privilegschlüssel, Export / Import; widerrufbare API-Schlüssel; der Server prüft jede Aktion erneut.
- **Flüsterprofile teilen**: Export und Import (ohne die Tasten).

## 0.18.0 — Meilenstein 18 (Protokoll 10)

- **Das Projekt wird zu Riftcom**: neuer Name, neue Symbole. Daten der vorherigen Installation werden beim ersten Start **kopiert** (Identität, bekannte Server, Einstellungen;
  auf Serverseite: Schlüssel, Kanäle, Rollen, Identitäten). Die Installer deinstallieren OpenVox, ohne die Daten anzutasten.
- **Kombinierte Tastenkürzel** (bis zu 4 Tasten) für Push-to-Talk und Flüstern; neue Kürzel **Mikrofon stummschalten** und **Ton aus**.
- **Ein Administrator kann sich selbst Rollen geben**, deren Priorität niedriger ist als seine eigene.
- **Privilegschlüssel aus der Anwendung** (Admin Node › Schlüssel und Import/Export).
- **JSON-Export / -Import der Kanäle**, Zusammenführen oder Ersetzen, alles oder nichts.
- **`riftcom-ctl`**: Kommandozeilenwerkzeug zur Automatisierung eines Servers; Rolle `api` standardmäßig.
- Protokoll 10: Baue Server und Clients gemeinsam neu.

## 0.17.0 — Meilenstein 17 (Protokoll 9)

- **Rollen werden aus `riftcom_identities.json` neu gelesen**: Eine manuelle Änderung wird sofort angewendet, ohne Neustart, auch bei verbundenen Personen.
- **Ein Administrator kann einem anderen Administrator eine Rolle hinzufügen** (nie entziehen).
- **Zum Schweigen gebracht**: rot durchgestrichenes Mikrofon. **„X hat dich stummgeschaltet“**: Du wirst benachrichtigt, wenn dich jemand auf seiner Seite stummschaltet.
- **Mikrofonpegel** einstellbar (0 bis 300 %), mit Live-Vorschau.
- Protokoll 9.

## 0.16.1 — Korrekturen (Protokoll 8, unverändert)

- Windows-Server: falsche Warnung „Die Firewall lässt den Port nicht durch“ behoben.
- Windows-Server: Die Sprachauswahl springt nicht mehr auf die vorherige Sprache zurück.

## 0.16.0 — Meilenstein 16 (Protokoll 8, unverändert)

- **Server Hub**: optionales Passwort pro Server (im Windows-Anmeldeinformationsspeicher abgelegt, nie in den Einstellungen); **Favoritenserver** und automatische Verbindung beim Start.
- Windows-Server: Die Rollenliste aktualisiert sich live; weniger Antiviren-Warnungen (kein PowerShell und keine codierten Befehle mehr).

## 0.15.0 — Meilenstein 15 (Protokoll 8, unverändert)

- **Französisch-/Englisch-Übersetzung** von Client und Server-Anwendung (automatisch, Französisch oder Englisch), erweiterbar mit einer Wörterbuchdatei. Spitznamen, Kanal- und Rollennamen und Nachrichten werden nie übersetzt.
- Eigenes Symbol für den Server. Installer auf Französisch und Englisch.

## 0.14.0 — Meilenstein 14 (Protokoll 8, unverändert)

- **Riftcom Server für Windows**: keine Konsole, Symbol im Infobereich, Einrichtungsassistent, Dashboard, automatische Firewall-Regel, Installer.
  Daten einer skriptbasierten Installation (`C:\Riftcom\data`) werden übernommen.
- Client: „In den Infobereich minimieren“.

## 0.13.0 — Meilenstein 13 (Protokoll 8)

- **Infobereich**: Der Client lässt sich minimieren, ohne die Verbindung zu trennen (Sprache, Push-to-Talk und Flüstern funktionieren weiter).
- **Server Hub**: Liste deiner Server.
- **Sperren**: Liste und „Sperre aufheben“ im Admin Node.

## 0.12.0 — Meilenstein 12 (Protokoll 7)

- **Eine ganze Rolle** in einen Kanal verschieben.
- **Den eigenen Spitznamen ändern** (der Spitzname vom Verbindungsbildschirm behält Vorrang, es sei denn, einer ist auferlegt).
- **Avatare** (zugeschnittene und verkleinerte Bilder, nur im Arbeitsspeicher des Servers gehalten).

## 0.11.0 — Meilenstein 11 (Protokoll 6)

- **Erzwungenes Verschieben** (eine oder mehrere Personen, auch in einen geschlossenen oder vollen Kanal) und **auferlegtes Schweigen** (eine Person, ein Kanal, eine Rolle); Mehrfachauswahl und Drag-and-drop.
- Neue Berechtigungen `move_users` und `mute_users`, die auf einem bestehenden Server im Admin Node zu vergeben sind.

## 0.10.0 — Meilenstein 10 (Protokoll 5)

- **Admin Node**: Kanalverwaltung und grafischer Editor für Rollen und Berechtigungen, mit Schutzmechanismen auf Serverseite.
- Kanalpasswörter werden gehasht gespeichert.

## 0.9.0 — Meilenstein 9 (Protokoll 4)

- Flüsterempfänger werden über ihre **Kennung** gespeichert (Umbenennen zerstört nichts mehr).
- **Privatnachrichten** in Tabs, nichts wird auf dem Server gespeichert.
- Versionsnummern werden angezeigt (Client und Server).

## Davor

Meilensteine 1 bis 8: Protokoll und verschlüsseltes UDP-Relay, Konsolen-Client, Passwort, Kanäle und Chat, Desktop-Anwendung, Push-to-Talk, automatische Wiederverbindung, Identitäten, Rollen und Berechtigungen,
Flüstern und erzwungene Durchsagen, Warnung bei inkompatibler Version, Windows-Bereitstellung.
