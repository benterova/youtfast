# YouTFast-Benutzerhandbuch

[Zurück zur Übersicht](README.md) · [YouTFast installieren](install.md) · [Plattformdetails](../../distribution.md)

[English](../../user-guide.md) · [Português (Brasil)](../pt-BR/user-guide.md) · [Español](../es/user-guide.md) ·
[Français](../fr/user-guide.md) · **Deutsch** · [Italiano](../it/user-guide.md)

*Dies ist eine Übersetzung des [englischen Originals](../../user-guide.md). Bei Abweichungen gilt die englische Fassung.*

## Voraussetzungen

| Was | Wofür | Arch | Debian/Ubuntu |
|---|---|---|---|
| libmpv 0.42+ | Wiedergabe, beim Bauen gelinkt | `mpv>=0.42.0` | `libmpv-dev` (Version prüfen) |
| yt-dlp | Die Streams, die mpv abspielt, und erneute Wiedergabeversuche | `yt-dlp` | `yt-dlp` (aktuell halten) |
| Deno / passendes yt-dlp-EJS | Extraktions-Challenges von YouTube | `deno` und das EJS-Paket der Distribution | Siehe [yt-dlp-Einrichtung](https://github.com/yt-dlp/yt-dlp/wiki/EJS) |
| Rust 1.98 | Festgelegt in `rust-toolchain.toml` | `rustup` | `rustup` |
| python-secretstorage | Optional: Anmeldung über die Sitzung eines Chromium-basierten Browsers | `python-secretstorage` | `python3-secretstorage` |

mpv 0.42 oder neuer muss mit Lua gebaut sein (bei den üblichen Paketen ist das
der Fall): Es löst YouTube-Links über sein Skript `ytdl_hook` auf und wartet, bis
die Streams von yt-dlp verfügbar werden. Ältere Hooks können sie zu früh öffnen
und HTTP 403 erhalten. Halten Sie yt-dlp und seine JS-Laufzeitumgebung im `PATH`.
Prüfen Sie die Version des installierten **libmpv-Pakets**, nicht die Version
seiner Client-API oder die eines separat installierten mpv-Programms. Wenn Ihre
Distribution nur ein älteres libmpv bereitstellt, aktualisieren Sie es aus einer
vertrauenswürdigen Quelle oder verwenden Sie eine Flatpak-Version, die mpv 0.42+
enthält. Der Browser-Import benötigt außerdem `python3` mit dem Modul `yt_dlp`;
eine yt-dlp-Installation, die nur aus dem Programm besteht, liefert dieses
Python-Modul nicht mit.

## Ausführen

```sh
cargo run --locked --release
cargo run --locked --release -- "https://youtu.be/dQw4w9WgXcQ"   # open a link
cargo run --locked --release -- "rust egui"                      # or search
```

| Taste | Aktion |
|---|---|
| Leertaste, K | Wiedergabe oder Pause |
| ←, → | 5 s zurück oder vor |
| J, L | 10 s zurück oder vor |
| Strg+← / → (Option unter macOS) | Vorheriges / nächstes Kapitel |
| Pos1, Ende; 0–9 | Anfang / Ende; Position in Zehnerschritten in Prozent |
| ↑, ↓; M | Außerhalb des Players die Seite vertikal scrollen; im Player Lautstärke ±5 %; stummschalten (in Shorts wechseln ↑/↓ die Videos) |
| C; <, >; Komma, Punkt | Untertitel; Geschwindigkeit; vorheriges / nächstes Einzelbild bei Pause |
| Umschalt+N, Umschalt+P | Nächstes / vorheriges Element der Wiedergabequelle |
| I; P; T; Umschalt+A | Miniplayer; Bild-in-Bild-Fenster; Kinomodus; Nur-Audio-Modus |
| F, Doppelklick | Vollbild |
| Strg/Cmd+K | Befehlspalette (Ansichten, Player- und Seitenaktionen, Einstellungsgruppen, letzte Suchanfragen und jüngster Verlauf) |
| /; ? | Suche fokussieren; Hilfe zu Tastaturkürzeln öffnen |
| Alt+← / →; Maustaste zurück / vor | Zurück / vor navigieren (Alt-Tasten unter Linux/Windows) |
| Strg/Cmd+R | Aktuelle Seite neu laden |
| Esc | Menü/Hilfe/Countdown schließen, Vollbild verlassen, die Videoseite verlassen oder zurückgehen |
| Ctrl/Cmd+L, Ctrl/Cmd+F, Tab, F1 | Suchtext auswählen, sichtbaren Filter fokussieren, markierten Vorschlag übernehmen, Tastenkürzel anzeigen |
| Cmd+[ / Cmd+] | Zurück / vor unter macOS |
| PageUp / PageDown, Home / End | Seitenweise blättern, ohne Liste oder Player zum Anfang oder Ende springen |
| Ctrl/Cmd+T, Ctrl/Cmd+Shift+T, Ctrl/Cmd+1–9, Ctrl/Cmd+W | Neuer Tab, letztes Video erneut öffnen, nach Nummer auswählen, schließen |
| J / K, ← / → | Zeilen und Spalten. H/L wechseln Kanal-Tabs oder sonst die Spalte |
| Ctrl/Cmd+Enter, Q, W, X | Am Videocursor Tab öffnen, einreihen, Später ansehen umschalten, auswählen |
| S, =, Enter, Shift+Esc | Angebotenes Segment überspringen, Tempo zurücksetzen, beim Countdown starten, Miniplayer schließen |

Die Palette findet auch Kanäle, Tabs und lokale Playlists. Ohne Treffer startet Ctrl/Cmd+Enter eine Suche auf YouTube. Ziehen Sie Tabs zum Sortieren oder öffnen Sie das Kontextmenü per Rechtsklick. Erneutes Öffnen stellt nur das Video in derselben Kontositzung mit der normalen Fortsetzung wieder her.

Halten Sie die Leertaste während der Wiedergabe für vorübergehend 2× gedrückt. Nutzen Sie das Mausrad am Lautstärkeregler oder im Vollbild. Im PiP funktionieren M, Pfeile, J/L, P zur Rückkehr und Esc zum Schließen. Beim Streamen bestätigt Enter das aktive Feld und Esc schließt das Fenster. Das Löschen von Verlauf, Warteschlange, ausgeblendeten Videos oder Kanalgeschwindigkeiten erfordert eine Bestätigung.

Texteingaben und Menüs behalten ihre eigenen Tasten. Fokussierte Schaltflächen
belegen die Leertaste, und ein fokussierter Lautstärkeregler behält seine
Pfeiltasten. Außerhalb des Players scrollen ↑/↓ die aktive Seite vertikal, und
J/K verschieben die Auswahl (`g`/`G` springen zum Anfang oder Ende). Halten Sie
das Video gedrückt, um es vorübergehend mit 2× abzuspielen; beim Loslassen gilt
wieder die vorherige Geschwindigkeit, ohne die gespeicherte Geschwindigkeit zu
ändern. Die über `<`/`>` oder im Menü **Wiedergabegeschwindigkeit** des Players
gewählte Geschwindigkeit wird über Videos und Neustarts hinweg gespeichert;
aktivieren Sie dort **Für diesen Kanal merken**, um eine Geschwindigkeit für den
aktuellen Kanal zu speichern (die Kanalgeschwindigkeit hat Vorrang vor der
globalen Geschwindigkeit, bis zu 500 Kanäle, und lässt sich unter
**Einstellungen → Wiedergabe → Kanal-Wiedergabegeschwindigkeiten** löschen).
Livestreams bleiben am Live-Rand bei 1×; liegt ein Livestream hinter dem
Live-Rand zurück, bleiben Geschwindigkeitssteuerung und 2×-Gedrückthalten zum
Aufholen verfügbar und springen am Live-Rand wieder auf 1× zurück, ohne
gespeicherte Geschwindigkeiten zu überschreiben. Das Player-Menü bietet außerdem
Wiederholen, Untertitelgröße/-hintergrund, das Kopieren eines Links mit
Zeitstempel und das Öffnen des Videos im Browser.

Die Suche nutzt direkt die InnerTube-Schnittstelle von YouTube, mit getrennten
Ergebnissen für Videos, Kanäle und Playlists. Videofilter umfassen Datum, Dauer,
Live-Status und Sortierung. Zurück/Vor stellt Seite, Suchbegriff, Filter,
Auswahl und Scrollposition wieder her. Jedes von der Videoseite aus geöffnete Video
(ein ähnliches Video, das nächste oder vorherige oder die automatische Wiedergabe)
ist eine eigene Seite: Zurück kehrt im selben Tab zum vorherigen Video zurück. Esc
und der Miniplayer verlassen die Videoseite zu der Seite, von der aus sie geöffnet
wurde. Karten haben Kanallinks, ein Menü und
Schnellaktionen für „Später ansehen“ und die Warteschlange. Die Warteschlange
lässt sich umsortieren oder kürzen; der Miniplayer ist ein kompaktes, rahmenloses
16:9-Videofeld in der unteren rechten Ecke (klicken, um zur Wiedergabeseite
zurückzukehren, oder mit der Maus darüberfahren für Wiedergabe/Pause und
Schließen), und das schwebende Bild-in-Bild-Fenster (`P` oder über die
Player-Schaltfläche) öffnet ein separates Fenster mit Schaltflächen für
Wiedergabe/Pause, Schließen und **Video zurück ins Hauptfenster**. Letzteres
verschiebt die Wiedergabe ohne Pause; bleibt das Hauptfenster minimiert,
stellen Sie es manuell wieder her. Unter Wayland kann die App weder das
Bild-in-Bild-Fenster im Vordergrund halten noch das Hauptfenster anheben oder
wiederherstellen. Wenn Ihr Compositor Fensterregeln unterstützt, können Sie das
Bild-in-Bild-Fenster anhand der App-ID `youtfast-pip` im Vordergrund halten.
Die Wiedergabe einer Playlist geht über die zuerst geladene Seite hinaus.
Der Geräteverlauf lässt sich filtern, und einzelne Einträge können entfernt werden.

In einem breiten Fenster zeigt Einstellungen seine Gruppen in einem Verzeichnis
daneben an: Klicken Sie auf eine Gruppe, um zu ihr zu scrollen. Eine Zeile mit
einem Schalter kann an beliebiger Stelle angeklickt werden, nicht nur auf dem
Schalter.

Einstellungen → Seitenleiste legt fest, welche Schaltflächen der Seitenleiste
angezeigt werden und in welcher Reihenfolge (Schalter zum Ausblenden, Pfeile zum
Verschieben, Standard wiederherstellen zum Rückgängigmachen). Konto und
Einstellungen können nicht ausgeblendet werden. Videos, die ich mag erscheint
weiterhin nur, wenn Sie angemeldet sind; Playlists ist sowohl abgemeldet (mit
Geräte-Playlists) als auch angemeldet verfügbar. Die Zifferntasten 1 bis 9 öffnen
die Schaltflächen in der Reihenfolge, in der die Seitenleiste sie zeigt.

Einstellungen → Wiedergabe → Miniplayer beim Scrollen hält ein Video im
Eck-Miniplayer sichtbar, wenn Sie daran vorbeiscrollen, um Kommentare zu lesen.
Standardmäßig ist es ausgeschaltet. Scrollen Sie zurück, erscheint wieder der
eingebettete Player; ein Klick auf den Miniplayer führt zum Video oben auf der
Seite zurück. Das Schließen des Miniplayers pausiert die Wiedergabe.

Einstellungen → Wiedergabe → **Community-Titel (DeArrow)** und
**Community-Vorschaubilder (DeArrow — sendet Video-ID)** sind standardmäßig
ausgeschaltet. Community-Titel fragen `sponsor.ajay.app` nur mit einem
vierstelligen Hex-Präfix des SHA-256-Werts der Video-ID ab und zeigen beim
Überfahren eines ersetzten Titels den ursprünglichen YouTube-Titel an.
Community-Vorschaubilder senden die ID jedes Videos direkt an
`dearrow-thumb.ajay.app` und fallen auf das YouTube-Vorschaubild zurück, wenn
keines verfügbar ist. Alle DeArrow-Antworten und -Vorschaubilder bleiben
ausschließlich in einem begrenzten Arbeitsspeicher-Cache und werden nie auf der
Festplatte gespeichert.

Einstellungen → Wiedergabe → Videopuffer wählt zwischen zwei Demuxer-Cache-Budgets:
**Groß — bis zu 60 s (150 / 50 MiB)** (die Voreinstellung, die bis zu 60 Sekunden
im Voraus puffert, für instabile Verbindungen und schnelles Spulen in der Nähe) und
**Klein — bis zu 30 s (50 / 20 MiB)** (für geringeren RAM- und Datenverbrauch,
wenn Videos früh übersprungen werden).
Dies sind Obergrenzen. Der Player passt den Puffer an Auflösung und Bitrate an
und kehrt nach jeder Stockung für eine Minute zu den gewählten Grenzen zurück.
Bis zu zwei inaktive Videos bleiben fünf Minuten geladen. Bei Speichermangel
werden sie früher freigegeben, zusammen mit nicht sichtbaren Vorschaubildern;
die Rückkehr zu einem freigegebenen Video dauert länger.
Der Nur-Audio-Modus (`Shift+A` oder die Kopfhörer-Schaltfläche in der
Player-Steuerung) streamt und dekodiert
nur die Tonspur (`ba/b` und `vid=no`) des aktuellen Videos und kehrt beim Öffnen
eines anderen Videos oder beim Neustart der App zum normalen Video zurück.

Einstellungen → Wiedergabe → **Sponsoren überspringen (SponsorBlock)** ist
standardmäßig ausgeschaltet und fragt SponsorBlock (`sponsor.ajay.app`) nur mit den
ersten vier Hexadezimalziffern des SHA-256-Hashs der Video-ID ab. Bei aktiviertem
Schalter wählen Sie für jede der acht Kategorien (**Sponsor**, **Eigenwerbung**,
**Interaktionserinnerung**, **Intro**, **Outro**, **Vorschau**,
**Nicht-Musik-Abschnitt**, **Füllmaterial**) ein Verhalten: **Automatisch
überspringen** (Standard für Sponsoren, Eigenwerbung und Interaktionserinnerungen),
**Überspringen-Schaltfläche anzeigen** (Standard für die übrigen Kategorien),
**Nur auf der Fortschrittsleiste markieren** oder **Ignorieren**. Segmente zum
Stummschalten in Kategorien mit **Automatisch überspringen** schalten die
Wiedergabe innerhalb des Segments automatisch stumm (sofern nicht bereits
stummgeschaltet) und heben die Stummschaltung beim Verlassen, Stoppen, Öffnen
eines anderen Videos oder manuellem Umschalten wieder auf.

Die Wiedergabeseite zeigt außerdem die Beschreibung (Zeitstempel springen an die
Stelle), Kapitel und Kommentare, geladen über InnerTube. Kommentare und Antworten
zeigen auch Bild- sowie animierte GIF/WebP-Anhänge an. Anhänge nutzen den
begrenzten Vorschaubild-Cache, werden im Hintergrund dekodiert und nur animiert,
solange sie sichtbar sind.
Kanalseiten haben Tabs — Videos,
Shorts, Live, Playlists und Kanalinfo — sowie eine Suche in den eigenen Videos
des Kanals.

Kanalseiten enthalten ein Banner und eine Sortierung der Videos. Playlists zeigen
ihr Titelbild, ihre Metadaten und das gerade abgespielte Element. Shorts nutzen
eine Hochformat-Bühne mit Steuerung für Nächstes/Vorheriges und Navigation per
Mausrad. Videos nur für Mitglieder zeigen das Abzeichen **Nur für Mitglieder**
auf regulären Videovorschaubildern (einen goldenen Stern auf kompakten
Vorschaubildern) sowie unter dem Titel auf der Wiedergabeseite, wenn YouTube das
Abzeichen liefert; Shorts-Karten und das Shorts-Regal zeigen es nicht. Die Oberfläche startet auf Englisch. Wählen Sie English, Português
(Brasil), Español, Français, Deutsch oder Italiano unter
Einstellungen → Darstellung → Sprache; die Änderung gilt sofort und bleibt
zwischen Starts erhalten, auch für Desktop-Benachrichtigungen. Ältere
Einstellungen fallen ebenfalls auf Englisch zurück. Videotitel, Kommentare und
Untertitel-Einstellungen behalten ihre eigenen Sprachen.

Die Wiedergabeseite kann ein durchsuchbares, synchronisiertes Transkript und
Vorschaubilder in der Zeitleiste anzeigen, wenn YouTube die nötigen öffentlichen
Metadaten liefert. Diese optionalen Anfragen starten bei Bedarf, laufen ohne
Konto und nutzen begrenzte Downloads. Fehlende Untertitel/Storyboards oder eine
Einschränkung auf YouTube-Seite können die Funktion unverfügbar machen; die
Wiedergabe läuft weiterhin über libmpv.

Für synthetische Vorschauen der Oberfläche bauen Sie mit `--features demo` und
führen aus:

```sh
cargo run --locked --features demo -- --demo --demo-view watch --demo-size 1280x800
cargo run --locked --features demo -- --demo --demo-view home --demo-light
cargo run --locked --features demo -- --demo --demo-view settings --demo-language pt-BR
cargo run --locked --features demo -- --demo --demo-view theater --demo-maximized
```

Der Demo-Modus öffnet ein isoliertes Fenster ohne Konten, Benutzerdateien,
Netzwerk, Wiedergabe oder Registrierung bei der Desktop-Mediensteuerung. Er zeigt
vorbereitete Zustände, nicht jede Interaktion mit dem Backend.
`--demo-capture target/example.png` nimmt dieses Fenster auf und schließt es.
`--demo-maximized` startet die Vorschau maximiert. In der Wiedergabeansicht
streckt `--demo-aspect 4:3` (auch `16:9` oder `21:9`) das synthetische Bild auf
ein anderes Format; `9:16` nutzt die Hochformat-Ersatzdarstellung. Die Ansichten
`watch`, `theater` und `fullscreen` zeigen diese Layouts. Die
Wiedergabe-Tastenbelegung folgt den
[von YouTube veröffentlichten Tastenkombinationen](https://support.google.com/youtube/answer/7631406),
mit den oben beschriebenen Anpassungen für Listen und Shorts.

Die Medientasten und -bedienfelder des Desktops (MPRIS, sodass auch `playerctl`
funktioniert) steuern die Wiedergabe, und ein zweiter Start übergibt einen Link
oder eine Suche an das bereits geöffnete Fenster, statt ein weiteres zu öffnen.

## Auf TV übertragen

YouTFast spielt Videos in der YouTube-App eines TVs ab, so wie es ein Telefon
mit einem Chromecast tut. Der TV streamt das Video selbst; YouTFast ist seine
Fernbedienung. Ein zusätzliches Programm ist nicht nötig. Es gibt drei Wege,
einen TV zu erreichen:

- **Google Cast**: Chromecast, Google TV Streamer und TVs mit integriertem Cast.
- **DIAL**: Samsung, LG, Roku, Fire TV und andere TVs, die ihre YouTube-App im
  Netzwerk bereitstellen. Ein TV, der beides bietet, wird nur einmal aufgeführt.
- **TV-Code**: jedes Gerät, dessen YouTube-App **Mit TV-Code verknüpfen**
  anzeigt (Apple TV, Spielkonsolen, ein TV in einem anderen Netzwerk).

1. Schalten Sie den TV ein und verbinden Sie ihn mit demselben lokalen Netzwerk.
   Gastnetz-Isolierung und blockiertes Multicast können die Erkennung
   verhindern; die Suche wird über jede private Netzwerkschnittstelle gesendet,
   sodass VPNs und Container-Bridges das Netzwerk des TVs nicht verbergen. Eine
   Firewall kann die Antworten der TVs auf eine netzwerkweite Suche verwerfen:
   Erlauben Sie YouTFast unter Windows, wenn Windows nachfragt, oder nutzen Sie
   die unten beschriebenen Optionen per IP oder TV-Code. Nur private und
   Link-Local-Adressen werden akzeptiert. Google Cast nutzt Port 8009; DIAL
   nutzt den vom TV angekündigten Endpunkt.
2. Klicken Sie im Player oder in der oberen Leiste auf **Auf TV übertragen**.
   Die Suche beginnt, wenn die Auswahl geöffnet wird, und TVs erscheinen, sobald
   sie antworten; es gibt keinen Netzwerk-Scan im Hintergrund, und bei einer
   Suche wird keine App gestartet.
   Fehlt ein TV, geben Sie seine IP unter **TV über IP-Adresse suchen** ein und
   drücken Sie **TV suchen**.
   Um per Code zu verknüpfen, öffnen Sie YouTube auf dem TV, dann
   **Einstellungen → Mit TV-Code verknüpfen**, geben den 12-stelligen Code unter
   **TV mit Code verknüpfen** ein und drücken **TV verknüpfen**. Der Code wird
   einmal verwendet. Der verknüpfte TV bleibt in der Liste, bis Sie ihn mit dem
   Kreuz neben seinem Namen entfernen; sein Name und seine Bildschirmkennung
   werden in der Einstellungsdatei auf diesem Gerät gespeichert.
3. Wählen Sie den TV. Das geöffnete Video läuft dort ab derselben Position
   weiter, ein Live-Video am aktuellen Live-Stand, und pausiert hier. Ohne
   geöffnetes Video verbindet sich YouTFast nur, und das nächste Video, das Sie
   öffnen, wird auf dem TV abgespielt. Zeigt der TV Werbung oder fragt, wer
   zuschaut, antworten Sie am TV; YouTFast wickelt diese Anmeldung nie ab.
   **Abbrechen** beendet das Warten. Startet der TV nicht, läuft die Wiedergabe
   hier unverändert weiter.
4. Solange die Verbindung besteht, zeigt der Player **Wiedergabe auf** und den
   Namen des TVs. Wiedergabe, Pause, Suchleiste, Kapitel, Lautstärke und
   Stummschaltung des Players, der Miniplayer, die Tastaturkürzel und die
   Medientasten steuern alle den TV. Jedes Video, das Sie öffnen, sowie Weiter
   und Zurück, werden auf dem TV abgespielt. Die Warteschlange und, bei
   automatischer Wiedergabe, die nächsten Videos werden mitgeschickt, sodass der
   TV von selbst weiterspielt, auch wenn dieses Gerät in den Ruhezustand geht;
   YouTFast folgt ihm zum nächsten Video. Geschwindigkeit, Untertitel, Qualität
   und Nur Audio gehören zum Player hier und ändern den TV nicht.
5. Öffnen Sie **Auf TV übertragen** erneut für die Fernbedienung: Wiedergabe,
   Pause, zehn Sekunden zurück oder vor und Lautstärke. **Auf TV stoppen**
   beendet das Video dort und schließt die YouTube-App, wo der TV es erlaubt.
   **Trennen; TV weiterspielen lassen** lässt den TV unberührt. In beiden Fällen
   übernimmt der Player hier die Position des TVs, pausiert. Wird YouTFast
   beendet, spielt der TV weiter.

Die Unterstützung hängt vom genauen Modell und der Firmware ab, nicht von der
Marke. Geräte, die keine Videoausgabe ankündigen, etwa smarte Lautsprecher,
werden aus der Liste ausgeschlossen. Ein TV, der seine Lautstärke nicht meldet
(zum Beispiel mit Ton über einen HDMI-ARC-Receiver), regelt die Lautstärke über
seine eigene Fernbedienung. AirPlay ist nur ein Hinweis bei der Erkennung;
Medien werden nicht über AirPlay, Miracast oder DLNA gesendet. Die Lounge-API
von YouTube, die die Videos startet und steuert, ist undokumentiert und kann
sich unabhängig von YouTFast ändern. Ein Cast-Gerät weist sich mit einem selbst
erstellten Zertifikat aus, sodass YouTFast nicht prüfen kann, welches Gerät im
lokalen Netzwerk antwortet; es sendet ihm keine Kontodaten. Die
Protokollreferenzen sind die Projekte pychromecast, ytcast, casttube und
pyytlounge.

Die YouTube-App und das Konto des TVs übernehmen die Wiedergabe, einschließlich
Werbung und Zugriffsbeschränkungen. YouTFast überträgt weder seine Kontositzung
noch Browser-Cookies oder die lokale Mediathek. Wenn
**Sponsoren überspringen (SponsorBlock)** aktiviert ist, prüft YouTFast außerdem
die Position des TVs und sendet Sprungbefehle über die Lounge-API von YouTube.
Es überspringt automatisch Sprungsegmente für Kategorien mit
**Automatisch überspringen** (Stummschalt-Segmente werden auf dem TV nicht
stummgeschaltet). Lassen Sie YouTFast laufen und verbunden; Trennen oder das
Deaktivieren von SponsorBlock beendet weitere automatische Sprünge. Livestreams,
pausierte Wiedergabe und fehlende Positionsdaten werden nicht übersprungen. Die
Prüfungen laufen in der Nähe eines Segments etwa alle zwei Sekunden und bis zu
zehn Sekunden auseinander, wenn das nächste weit entfernt ist, sodass ein Sprung
spät kommen kann; die letzten zwei Sekunden eines Segments bleiben unangetastet.
Während einer Werbung wird kein Segment übersprungen. YouTube-Werbung wird
dadurch nicht blockiert. Die Freigabe mit physischen TVs/Chromecasts und auf
nativen Plattformen steht noch aus.

Lokale Untertitel-Einstellungen und die Regeln der Verlaufssynchronisierung des
Kontos werden nicht an den TV übertragen; YouTube auf dem TV kann einen eigenen
Verlauf aufzeichnen. Erkennungsergebnisse und der ausgewählte TV werden nur im
Arbeitsspeicher gehalten, außer bei einem per Code verknüpften TV. TV-Adressen,
Codes und Bildschirmkennungen werden nie protokolliert, auch nicht bei
ausführlicher Protokollierung.

## Ihre Mediathek, mit oder ohne Konto

**Startseite** zeigt das Neueste aus Ihren Abos — den Feed des Kontos oder die
RSS-Kanäle des Geräts —, nach Tagen gruppiert und seitenweise: Scrollen Sie ans
Ende, und es kommt mehr. Shorts liegen in einer Leiste über der Liste: Die des
Kontos werden von YouTube markiert, die der Gerätekanäle stammen aus deren
Shorts-Tabs.

Die **Feed-Filterung** auf **Startseite** und **Abos** läuft lokal auf diesem
Gerät: Ein dauerhaft gespeicherter Chip **Angesehene ausblenden** blendet
angesehene Videos auf der Startseite (einschließlich der Shorts-Leiste) sowie in
der Feed-Aktivität und den Kartenvorschauen unter Abos aus; Kartenmenüs bieten
außerdem **Kein Interesse** (blendet bis zu 5.000 Videos aus und verwirft die
ältesten) sowie **Kanal nicht empfehlen** (blockiert bis zu 1.000 Kanäle und
verwirft die ältesten) und schließt sie von Startseite, Abos und lokalen
Empfehlungen aus. Suchergebnisse und die eigene Seite eines Kanals werden nie
gefiltert. Überprüfen oder entfernen Sie ausgeblendete Videos (**Löschen**) und
blockierte Kanäle (**Freigeben**) unter **Einstellungen → Verlauf**.

**Ohne Konto** speichert YouTFast Abos, Wiedergabeverlauf (mit der Stelle, an der
jedes Video verlassen wurde, um es fortzusetzen), „Später ansehen“ und lokale
Playlists auf diesem Computer, in `~/.local/share/youtfast/library.json`, und
seine Einstellungen (Videoqualität, Lautstärke, Wiedergabegeschwindigkeit) in
`~/.config/youtfast/settings.json`. Erstellen, umbenennen, löschen und sortieren
Sie Geräte-Playlists unter **Playlists** (auch angemeldet mit **Auf diesem Gerät**
markiert) und fügen Sie Videos über das Menü **Speichern** der Wiedergabeseite
oder das Menü der Videokarten hinzu oder entfernen Sie sie. Der Feed der Startseite
stammt aus dem RSS jedes abonnierten Kanals. Eine bestehende
Mediathek übernehmen Sie aus [Google Takeout](https://takeout.google.com): Wählen
Sie YouTube und YouTube Music, mit JSON als Format für den Verlauf, und
importieren Sie `subscriptions.csv` und `watch-history.json`. Nichts davon
berührt ein Google-Konto. Importe akzeptieren Dateien bis 64 MiB und 20.000
eindeutige Abos und behalten die 1.000 neuesten eindeutigen Verlaufseinträge.
Einlesen und Zusammenführen laufen im Hintergrund. Ändert sich die Mediathek
während des Zusammenführens, wiederholen Sie den Import; diese neueren Änderungen
werden nie durch einen älteren Import-Stand ersetzt.

Unter **Einstellungen → Verlauf** exportiert **Mediathek sichern** Ihre
Geräte-Abos, den Wiedergabeverlauf (einschließlich Fortsetzungspositionen) und
„Später ansehen“ als versionierte JSON-Datei (`youtfast-library.json`) über
**Mediathek exportieren (JSON)** oder führt eine Sicherung über **Sicherung
importieren** mit denselben Hintergrund-Regeln wieder zusammen (64-MiB-Limit,
bis zu 20.000 eindeutige Abos, die 1.000 neuesten Verlaufseinträge und 5.000
„Später ansehen“-Videos). Konten und Sitzungen werden nie exportiert. **Abos
exportieren** schreibt Ihre Geräte-Abos über **OPML exportieren** als OPML-2.0-Datei
(`youtfast-subscriptions.opml`) mit der YouTube-RSS-Feed-URL jedes Kanals.

**Gerätesynchronisierung** unter **Einstellungen → Verlauf** verbindet zwei
Ihrer Computer direkt über Tailscale, NetBird oder ein privates lokales Netzwerk,
um Geräte-Abos, Wiedergabeverlauf (einschließlich Fortsetzungspositionen),
Später ansehen, Geräte-Playlists, ausgeblendete Videos und blockierte Kanäle
zusammenzuführen. Wählen Sie auf einem Computer **Neuer Schlüssel**, dann
**Schlüssel kopieren** und fügen Sie ihn auf dem anderen Computer unter
**Kopplungsschlüssel** ein. Die Geräte prüfen den gemeinsamen Schlüssel und
verschlüsseln die Verbindung, bevor sie Bibliotheksdaten senden. Lassen Sie
**Adresse des anderen Geräts** leer, findet YouTFast Ihre anderen Computer
selbst, auf drei Wegen: Es fragt im lokalen Netzwerk, welche Geräte denselben
Schlüssel haben, es fragt die Kommandozeilen-Clients `tailscale` und `netbird`
nach ihren Peers, und Geräte, die sich synchronisiert haben, teilen einander
mit, welche anderen Computer sie kennen. Ein Weg genügt: Sobald ein Computer
einen anderen trifft, lernt er alle Computer kennen, die dieser kennt. Ein
neuer Computer erhält so wenige Sekunden nach dem Einfügen des Schlüssels die
Bibliothek aller anderen. Die Suche wiederholt sich alle 10 Minuten und immer
dann, wenn die bekannten Geräte nicht mehr antworten. Im lokalen Netzwerk
enthält die Anfrage nur den Empfangsport und einen Code, der den Schlüssel
belegt, nie den Schlüssel selbst; erlauben Sie in der Firewall eingehendes TCP
und UDP auf dem **Empfangsport**. Um nur einen Computer zu verwenden oder wenn
keine Suche ihn erreicht (das Flatpak kann die Clients nicht ausführen),
tragen Sie dessen Adresse ein (zum Beispiel `100.64.0.2:38452`). Unter
**Dieses Gerät** hat jede angezeigte Adresse ein Symbol für das erkannte VPN
oder das lokale Netzwerk. Klicken Sie auf die Adresse oder die Kopierschaltfläche
daneben und fügen Sie sie auf dem anderen Computer unter **Adresse des anderen
Geräts** ein. Die Liste blendet bekannte Netzwerkbrücken von Containern und
virtuellen Maschinen aus. Passen Sie bei Bedarf **Empfangsport** (`1024`–`65535`, Standard `38452`, auf allen Computern
gleich) oder **Synchronisieren alle** an. Öffentliche IP-Adressen werden
abgelehnt; YouTube-Konten, Sitzungen, Benachrichtigungszeiten und
Einstellungen bleiben auf jedem Computer lokal. Mit **Jetzt synchronisieren**
oder **Geräte jetzt synchronisieren** in der Befehlspalette stoßen Sie sofort
einen Abgleich an, der auch erneut nach Geräten sucht. Falls Sie eine frühere
Vorschau dieser Funktion getestet haben, aktualisieren Sie beide Computer und
erstellen Sie einen neuen Schlüssel.

**History sync** (Verlaufssynchronisierung) unter Einstellungen → Verlauf gilt, solange Sie
angemeldet sind:

- **Separate** (Getrennt; die Voreinstellung) hält die Listen Konto und Dieses Gerät
  getrennt.
- **Merged in YouTFast** (in YouTFast zusammengeführt) öffnet den Verlauf auf **Alle** und kombiniert
  beide Listen ohne doppelte Videos. **Konto** und **Dieses Gerät** bleiben als
  Filter verfügbar. Die Suche filtert die kombinierte Liste; lokale
  Fortsetzungspositionen und Gesehen-Markierungen haben Vorrang. Nichts wird an
  YouTube gesendet.
- **Merged and sent to YouTube** (zusammengeführt und an YouTube gesendet) meldet außerdem Videos, deren
  Wiedergabe hier tatsächlich beginnt, nach zwei Sekunden aktiver Wiedergabe an
  das Konto, das beim Start der Wiedergabe aktiv ist. Schnell übersprungene
  Shorts werden nicht gemeldet. Dadurch werden Wiedergabeberichte aus Ihrem
  Konto an Google gesendet; Google kann dies als automatisierten Zugriff
  einstufen. Fehlgeschlagene Meldungen unterbrechen die Wiedergabe nicht. Die
  Kontoliste wird aktualisiert, wenn der Verlauf nach einer erfolgreichen Meldung
  das nächste Mal geöffnet wird.

Die zusammengeführte Liste behält die Tagesüberschriften von YouTube. Da der
Kontoverlauf Tagesbezeichnungen statt genauer Wiedergabezeiten hat, ist die
Reihenfolge zwischen den beiden Quellen eine Annäherung; unbekannte
Tagesbezeichnungen behalten die Reihenfolge des Kontos. Die Schaltfläche zum
Entfernen ist nur für Videos verfügbar, die auf diesem Gerät gespeichert sind,
und löscht nur diesen lokalen Eintrag. Der Kontoverlauf bleibt für das Löschen
schreibgeschützt. Die Einstellung hat keine Wirkung, solange Sie abgemeldet sind.

Eine unlesbare Mediathek- oder Einstellungsdatei wird gesichert, bevor
Standardwerte gespeichert werden können. Ein Lese- oder Sicherungsfehler stoppt
den Start, statt das Original zu überschreiben. Speichervorgänge beim Beenden
warten auf laufende Speichervorgänge und verhindern, dass ältere, in der
Warteschlange stehende Stände den endgültigen Zustand ersetzen.

**Mit Ihren YouTube-Konten** wird jedes Konto benannt und unter einem eigenen
Eintrag im Schlüsselbund gespeichert: Fügen Sie mehrere hinzu, wechseln Sie auf
der Kontoseite oder mit `a`, und richten Sie eine Browser-Anmeldung auf ein
Profil aus (`Profile 1`, `Default`, …). Feed, Abos, Verlauf, Später ansehen,
Videos, die ich mag, und Playlists stammen dann aus dem Konto. YouTube bietet
keine Anmeldung für Apps wie diese, daher nutzt YouTFast die Sitzung, die ein
Browser bereits hat:

- **Die Anmeldung Ihres Browsers**: YouTFast liest die YouTube-Cookies des
  Browsers über yt-dlp und liest sie erneut, sobald sie ablaufen.
- **Eine Datei cookies.txt**: aus einem privaten Fenster exportiert, wodurch die
  eigene Sitzung des Browsers außen vor bleibt.

Die Sitzung liegt nur im Schlüsselbund des Systems (Secret Service, Keychain,
Credential Manager), nie in einer Datei oder im Protokoll. **Wird ein Konto auf
diese Weise genutzt, kann Google dies als automatisierten Zugriff einstufen**:
Das Konto könnte zur Verifizierung aufgefordert, abgemeldet oder gesperrt werden.
Ein Zweitkonto ist die sichere Wahl. Abonnieren und „Später ansehen“ auf dem
Gerät wirken lokal. Das Bewerten eines Videos oder das Bearbeiten einer
Konto-Playlist über die Wiedergabeseite ändert das ausgewählte Konto, mit
Rücknahme, falls YouTube es ablehnt. Die Verlaufssynchronisierung kann zusätzlich
gestartete Wiedergaben an dieses Konto melden, wenn Sie ausdrücklich
**Merged and sent to YouTube** wählen; die Voreinstellung sendet
keine Wiedergabeberichte.

Kontowechsel leeren private Listen und Caches sofort und schließen geöffnete
Menüs. Ausstehende Schreibvorgänge werden vor dem Wechsel in ihrer
ursprünglichen Sitzung abgeschlossen, und verspätete Antworten können die
Oberfläche des neuen Kontos nicht aktualisieren. Ein Ablauf der Sitzung oder ein
Anmeldefehler verwirft außerdem private Antworten aus demselben ausstehenden
Stapel. Kein Client-Cache wird auf den Datenträger geschrieben; nur der
Schlüsselbund-Eintrag des ausgewählten Kontos kann seine Sitzung wiederherstellen.

**Entfernen** meldet das aktive Konto sofort ab. Das Konto bleibt in der Liste,
bis der Schlüsselbund bestätigt, dass die Sitzung gelöscht wurde. Schlägt das
fehl, bleibt das Konto in der Liste und Sie können **Entfernen** erneut wählen.

Protokolle nutzen feste Diagnosekategorien statt Kontonamen, Video-IDs,
Browserprofilen, URLs oder externer Fehlertexte. Diese Schwärzung gilt auch für
Abhängigkeiten und für `--verbose` / `RUST_LOG`; ausführlichere Protokollierung
hebt den Datenschutz nicht auf. Downloads von Vorschaubildern werden zwischen
Anzeige und Datenträger-Cache geteilt, sind auf je 4 MiB und vier Millionen Pixel
begrenzt und haben höchstens drei automatische Versuche bei vorübergehenden
Fehlern. HTTP 429 berücksichtigt `Retry-After` (Sekunden oder HTTP-Datum);
Zugriffsfehler erneuern die ursprüngliche Kommentarseite einmal pro Kommentar,
ohne Konto-Cookies an Bild-Downloads anzuhängen. Entfernte Bilder,
unveränderte/abgelaufene Links, nicht unterstützte Daten und ausgeschöpfte
Grenzen zeigen ein Steuerelement zum erneuten Versuchen. Ein beschädigter
Cache-Eintrag kann unabhängig von anderen Bildern ersetzt werden.
Der Datenträger-Cache wird während der Nutzung auf 2.000 Dateien und 128 MiB
gekürzt; `no-store`-Antworten werden nur für die aktuelle Anzeige behalten.

Anwendungsweite Diagnosedaten werden lokal unter
`$XDG_STATE_HOME/youtfast/logs` gespeichert (unter Linux normalerweise
`~/.local/state/youtfast/logs`). `youtfast.log` rotiert nach `youtfast.log.1`;
jede Datei ist auf 2 MiB begrenzt. Diese Dateien decken die gesamte Anwendung ab,
einschließlich der Fehlerkategorien für Bild-Downloads und Decoder. Sie werden
nicht hochgeladen. Unter Unix ist das Verzeichnis nur für den Eigentümer
zugänglich (0700), und Protokolldateien haben 0600. Derselbe
Datenschutz-Schwärzer läuft vor stderr und den Dateien, auch für Diagnosedaten
von Abhängigkeiten. `--verbose` ergänzt Kategorien für den gecachten/streamenden
Animationsmodus; es gibt keine Protokolleinträge pro Einzelbild. Die
Protokollierung beginnt, sobald dieses Programm das nächste Mal eine laufende
Instanz stellt; ein Neubau aktualisiert keinen bestehenden Prozess. So verfolgen
Sie unter Linux das aktuelle Protokoll (einschließlich Rotation):

```sh
tail -F "${XDG_STATE_HOME:-$HOME/.local/state}/youtfast/logs/youtfast.log"
```

Auf Plattformen ohne XDG-Statusverzeichnis nutzen Protokolle das Unterverzeichnis
`logs` im lokalen Anwendungsdatenverzeichnis der Plattform für YouTFast. Schlägt
das Öffnen oder Schreiben der Datei fehl, laufen die Diagnosedaten weiter über
stderr.

Die Wiedergabe von GIF/WebP in Kommentaren nutzt einen Decoder-Worker und eine
wiederverwendete Textur pro sichtbarem Anhang, mit höchstens zwei aktiven
Anhängen. Einzelbilder werden unter Beibehaltung des Seitenverhältnisses auf
320×200 verkleinert. Kurze Animationen werden bis etwa 8 MiB gecacht; längere
laufen sequenziell weiter, statt jedes Einzelbild in Originalgröße zu behalten
oder den ganzen Clip ab einer Einzelbild-Schwelle abzulehnen. Kontrollierte
Reservierungen für Einzelbilder, Zeichenflächen und Texturen teilen sich ein
Budget von 64 MiB; die Verwaltung durch Decoder/Bibliothek/Treiber und der
normale Vorschaubild-Cache sind zusätzlicher Prozessspeicher.
Ein Einzelbild, dessen Dekodierung länger als 200 ms dauert, beendet die weitere
automatische Dekodierung und behält eine Vorschau; dies ist eine beobachtete
Arbeitsgrenze, kein Unterbrechen eines nativen Decoders mitten in einem
Einzelbild. Animationen außerhalb des sichtbaren Bereichs werden freigegeben,
Pause-Steuerelemente stoppen Einzelbild-Anfragen, und
endliche Wiederholungszahlen der Quelle werden eingehalten. Dekodierfehler nach
einem erfolgreichen Einzelbild behalten dieses Bild als Vorschau. Externe
Sperren, entfernte Medien oder eine unbrauchbare Quelle können eine Vorschau
oder Wiedergabe dennoch verhindern.

## Lokale Empfehlungen

Öffnen Sie unter **Startseite → Für dich** die **Lokale Empfehlungseinstellungen**.
Klicken Sie auf einen beliebigen **Themen**-Chip oder ändern Sie Dauer,
Kanalauswahl oder Priorität der Rangfolge. Änderungen werden sofort gespeichert;
der Feed lädt nach einer kurzen Pause automatisch neu. Ausgewählte Themen holen öffentliche YouTube-Kandidaten über eine
getrennte Suche ohne Anmeldung — inklusive Ihres gewählten Dauer- und
Aktualitätsfilters — und mischen sie mit Ihrem Wiedergabeverlauf, sodass ein
einzelner verfolgter Kanal Ihre gewählten Themen nicht verdrängt. Nur die ersten vier
ausgewählten vordefinierten Themen lösen Suchen aus. Weitere Themen werten nur
passende Titel oder Kanalnamen in der lokalen Rangfolge auf. Öffnen Sie
**Eigene Interessen und stumme Begriffe**, um eigene Interessen oder stumme
Titelbegriffe durch Kommas getrennt einzugeben (bis zu 300 Zeichen pro Feld),
und drücken Sie die Eingabetaste oder wählen Sie **Anwenden**. Groß- und
Kleinschreibung spielt keine Rolle: gewählte Themen und eigene Interessen
werten passende Titel oder Kanalnamen auf, stumme Begriffe blenden passende
Titel aus. Der Dauerfilter schließt Videos mit unbekannter Dauer aus. Die Dauer
filtert nur vorhandene Vorschläge aus dem Verlauf. Wählen Sie ein Thema (oder
erlauben Sie die Suche nach eigenen Interessen), um neue Vorschläge mit der
gewählten Dauer abzurufen.

Bei Anmeldung bleiben YouTube-Empfehlungen der Standard. Wählen Sie
**Lokale Rangfolge statt YouTube-Empfehlungen verwenden**, um die Einstellungen
auf den Feed anzuwenden. Aktivieren Sie **Eigene Interessen ohne Wiedergabeverlauf auf YouTube suchen (ohne Anmeldung)**, um bei fehlendem geeignetem
Wiedergabeverlauf nach eigenen Interessen zu suchen. Aktivieren Sie **Eigene Interessen mit Wiedergabeverlauf auf YouTube suchen (ohne Anmeldung)**
separat für die Suche bei geeignetem Verlauf. Beide Optionen erlauben bis zu drei
eigene Begriffe innerhalb der Grenze von fünf Themensuchen pro Aktualisierung.
Stumme Begriffe verlassen das Gerät nie.

## Benachrichtigungen über neue Uploads

Die eigenen Benachrichtigungen von YouTube haben keine API, daher prüft YouTFast
Ihre Abos stattdessen per Zeitgeber (standardmäßig alle 15 Minuten; 5, 15, 30
oder 60 in den Einstellungen). Die Glocke in der oberen Leiste öffnet eine
scrollbare Liste, ohne die aktuelle Seite zu verlassen; dort können Sie erneut
prüfen oder sie leeren. Das Öffnen der Glocke markiert die aktuellen
Benachrichtigungen als gesehen, lässt sie während dieses Besuchs aber sichtbar.
Videos, die eine Prüfung findet, während die Liste geöffnet ist, erscheinen dort
und werden ebenfalls als gesehen markiert.
Der Eintrag Benachrichtigungen in der Seitenleiste öffnet weiterhin die
vollständige Seite. Neue Uploads können auch als Desktop-Benachrichtigungen
erscheinen. Sowohl die Prüfungen als auch die Desktop-Benachrichtigungen lassen
sich in den Einstellungen abschalten; der erste Start setzt nur die Uhr in Gang,
damit eine frische Installation Sie nicht überflutet.

## Schriftart der Oberfläche

Einstellungen → Darstellung → Schriftart der Oberfläche. **System** (die
Voreinstellung) zeichnet YouTFast mit der eigenen Oberflächenschrift Ihres
Desktops: San Francisco unter macOS, Segoe UI unter Windows und unter Linux die
Schrift, die Ihr Desktop verwendet (die Oberflächenschrift von GNOME, die
Einstellung von GTK oder KDE), andernfalls das, was `system-ui` von fontconfig
benennt.
**Inter** ist die mit YouTFast ausgelieferte Schrift, auf jedem Computer gleich.
Die Änderung gilt sofort. Andere Schriftsysteme (Arabisch, Chinesisch,
Devanagari, ...) werden in beiden Fällen mit den auf dem Computer installierten
Schriften gezeichnet.

Unter Linux listet das Menü dann die auf dem Computer installierten Schriften auf
(diejenigen, die laut fontconfig englischen Text darstellen können): Tippen Sie
in das Feld des Menüs, um die Liste einzugrenzen, und wählen Sie eine, um die
Oberfläche damit zu zeichnen. Fetter und mittelstarker Text nutzt die eigenen
Schnitte der Schriftfamilie, sofern vorhanden. Wird eine gewählte Schrift später
entfernt, zeichnet YouTFast mit Inter und nennt die fehlende Schrift; wählen Sie
im selben Menü eine andere. Windows und macOS bieten nur System und Inter.

Kann die Systemschrift nicht gefunden oder gelesen werden, zeichnet YouTFast mit
Inter, und die Gruppe Darstellung weist darauf hin. **Melden** öffnet Ihren
Browser mit einem neuen GitHub-Issue, in dem die YouTFast-Version, Ihr
Betriebssystem, die Desktop-Sitzung, die von Ihrem Desktop verwendete Schrift und
die Ausgabe von `fc-match system-ui` bereits eingetragen sind; Sie lesen es,
ergänzen die Schrift, die Ihr Desktop verwendet, und entscheiden, ob Sie es
absenden. YouTFast sendet nichts von selbst. Die Zeitanzeige des Players behält
bei beiden Optionen die Ziffern fester Breite von Inter, damit sie beim Zählen
nicht wackelt.

## Designs

Einstellungen → Darstellung. **Oberflächenstil** wählt live zwischen zwölf
visuellen Stilen: **Cupertino Quiet** (Standard), **Liquid Glass**, **Cinema
Minimal**, **Warm Studio**, **Adwaita (GNOME)**, **Fluent Mica**, **Industrial
(Braun)**, **Technical (Tiling)**, **Tactile Modern**, **Material Tonal**,
**Paper** und **Klassisch** (das ursprüngliche Erscheinungsbild und Timing). Die
integrierten dunklen und hellen Designs passen ihre Farben an den gewählten
Stil an, während eigene Paletten und Omarchy-Designs ihre Farben behalten und
Flächen, tonale Abstufung, Ecken, Ränder, schwebende Player-Leiste sowie
Übergänge des Stils übernehmen.

**Automatisch** folgt unter Linux live dem Design des
Omarchy-Desktops und ist anderswo dunkel. **Dunkel** und **Hell** sind die
eigenen Farben von YouTFast. Die acht gemeinsamen Farbpaletten (Catppuccin, Nord,
Rosé Pine, Tokyo Night und weitere) werden beim ersten Start als einfache
JSON-Dateien in `~/.config/youtfast/themes` installiert, die Sie bearbeiten,
kopieren oder löschen können; fügen Sie dort eigene im selben Format hinzu (eine
`base` plus benannte Farben, siehe
[fastframe-theme](https://github.com/crmne/fastframe)). Ein Build aus dem
Quellcode aktiviert den Omarchy-Hook (`contrib/omarchy/youtfast-theme`) nicht.
Native Linux-Pakete enthalten ihn zur optionalen Installation. Flatpak aktiviert
keine Hooks des Host-Systems und liest dessen Designs nicht stillschweigend. Das
native Folgen des Designs funktioniert auch ohne den Hook, wo die Design-Dateien
zugänglich sind.

## Info und Updates

Einstellungen → Kanalinfo zeigt die installierte YouTFast-Version, die Lizenz und
das mitgelieferte Änderungsprotokoll und prüft GitHub Releases beim Start sowie
alle 12 Stunden im laufenden Betrieb auf neuere stabile Versionen:

- **Über neue Versionen benachrichtigen** (standardmäßig an) sendet eine
  Desktop-Benachrichtigung des Systems, wenn eine neue Version veröffentlicht
  wird, und hebt Einstellungen in der Seitenleiste hervor, mit Schnellaktionen in
  der Benachrichtigung zum Aktualisieren, zum Öffnen von Kanalinfo oder zum
  **Jetzt neu starten**, sobald das Update bereit ist.
- **Automatische Updates (Minor und Patch)** (standardmäßig aus) lädt Minor-
  (`0.x.0`) und Patch-Updates (`0.0.x`) für vom Benutzer beschreibbare
  Installationen (natives Linux, Windows-Setup/-Portable, macOS `.app`)
  automatisch herunter, prüft sie (SHA-256 gegen die `checksums.txt` der Version)
  und installiert sie im Hintergrund; anschließend zeigt es unter
  Einstellungen → Kanalinfo das Änderungsprotokoll mit den Neuerungen an.
- **Abstimmung auf die Installationsmethode**: Arch-`pacman`-Installationen
  aktualisieren sich per Klick über `pkexec pacman -U` (nie unbeaufsichtigt im
  Hintergrund), Windows-Setup-/-Portable-Installationen bereiten das Update vor
  und wenden es sauber beim Neustart oder Beenden an, damit geladene DLLs nie
  inkonsistent bleiben, und Flatpak-Installationen in der Sandbox benachrichtigen
  und bieten unter Einstellungen → Kanalinfo das Kopieren des Befehls per Klick.
- **Hauptversionen (`x.0.0`)** werden nie automatisch installiert; sie erfordern
  einen Klick auf die Schaltfläche **Aktualisieren** in der App, um die
  Version zu bestätigen und zu installieren.

## Downloads

Downloads sind standardmäßig deaktiviert. Öffnen Sie **Einstellungen →
Downloads** und aktivieren Sie **Downloads aktivieren**; beim ersten Einschalten
zeigt YouTFast einen einmaligen Hinweis darauf, nur Inhalte herunterzuladen, die
Sie behalten dürfen (eigene Uploads, Creative-Commons- oder gemeinfreie Videos),
und dass die Nutzungsbedingungen von YouTube das Herunterladen anderer Inhalte
nicht erlauben. Mit **Verstanden** wird die Funktion eingeschaltet. Ein späteres
Deaktivieren pausiert aktive und wartende Übertragungen, ohne gespeicherte
Einträge oder Dateien zu löschen.

Downloads laufen immer abgemeldet über `yt-dlp` mit `--ignore-config`, sodass
weder Konto-Cookies noch externe `yt-dlp`-Konfigurationsdateien verwendet
werden.

- **Download starten**: Klicken Sie auf einer Wiedergabeseite neben
  **Speichern** auf **Herunterladen**, um ein Format zu wählen (**Beste bis
  1080p**, **Beste bis 720p**, **Beste bis 480p**, **360p (einzelne Datei)**
  oder **Nur Audio**), oder wählen Sie **Herunterladen** im Kontextmenü einer
  Videokarte (verwendet die **Standardqualität**). Über die Befehlspalette steht
  außerdem **Dieses Video herunterladen** bereit.
- **Stapel-Downloads**: Playlists, **Später ansehen** und der Tab **Videos**
  eines Kanals zeigen bei aktivierten Downloads **Alle herunterladen (N)** an.
  Bereits heruntergeladene oder eingereihte Videos werden übersprungen; jeder
  Stapel ist nach Bestätigung auf 200 Videos begrenzt.
- **Mehrfachauswahl in Videolisten**: Videolisten (Suchergebnisse, Playlists,
  Tab **Videos** eines Kanals, **Später ansehen**, **Mag ich**, **Verlauf**,
  **Startseite** und **Abos**) bieten den Schalter **Auswählen**. Im
  Auswahlmodus zeigen Karten Kontrollkästchen statt das Video zu öffnen: Ein
  Klick schaltet eine Karte um, Umschalt+Klick wählt einen Bereich, `Strg+A`
  (`Cmd+A` unter macOS) wählt alle geladenen Einträge und `Esc` beendet den
  Auswahlmodus. Die obere Auswahlleiste bietet **Herunterladen** (bei
  aktivierten Downloads mit demselben Bestätigungsdialog für bis zu 200 Videos),
  **In die Warteschlange**, **Später ansehen** und **Löschen**.
- **ffmpeg**: Das Zusammenführen getrennter Video- und Audiostreams (480p, 720p
  und 1080p, als MP4 gespeichert wenn die Streams es erlauben, sonst als MKV)
  erfordert `ffmpeg` im `PATH`. YouTFast prüft `yt-dlp` und `ffmpeg` unter
  **Einstellungen → Downloads → Erforderliche Werkzeuge**. Fehlt `ffmpeg`,
  stehen nur **360p (einzelne Datei)** und **Nur Audio** zur Wahl.
- **Untertitel und Kapitel**: Ist `ffmpeg` verfügbar, bettet YouTFast
  Videokapitel automatisch ein. Aktivieren von **Untertitel speichern**
  (standardmäßig aus unter **Einstellungen → Downloads**) lädt zusätzlich
  Untertitel in den Wiedergabesprachen und der Originalspur herunter: Mit
  `ffmpeg` werden sie in die Videodatei eingebettet; ohne `ffmpeg` werden sie
  als separate `.vtt`-Dateien neben dem Video gespeichert, bei der
  Offline-Wiedergabe automatisch geladen und bei **Datei löschen** gemeinsam mit
  dem Video entfernt.
- **Warteschlange und Limits**: YouTFast steuert **Gleichzeitige Downloads**
  (Standard 1, einstellbar 1–3), hält zwischen aufeinanderfolgenden Starts 2–6
  Sekunden Abstand und teilt die YouTube-Anfragepause der App.
  **Geschwindigkeitslimit** (standardmäßig **Aus**, oder **1 MB/s**, **2 MB/s**,
  **5 MB/s**, **10 MB/s** unter **Einstellungen → Downloads**) begrenzt die
  gesamte Bandbreite aufgeteilt auf gleichzeitige Downloads und gilt für danach
  gestartete Downloads. Begrenzt YouTube Anfragen, wechseln Übertragungen in
  **Warte auf YouTube** und laufen weiter, sobald der Schutzschalter wieder
  bereit ist (oder klicken Sie nach der Wartezeit auf **Jetzt versuchen**).
  Eingereihte Downloads werden nach einem Neustart automatisch fortgesetzt;
  pausierte behalten ihre Teildateien bis zum Fortsetzen, während Abbrechen die
  Teildateien löscht. **Bei Abschluss benachrichtigen** (standardmäßig aktiv)
  zeigt nach jedem fertigen Download eine Desktop-Benachrichtigung an.
- **Anzeige und Downloads-Seite**: Die obere Leiste zeigt eine Download-Anzeige
  mit Fortschrittsring, Zähler für aktive Downloads, Warnstatus beim Warten auf
  YouTube und Abschluss-Punkt. Ein Klick öffnet ein kompaktes Popover (bis zu 5
  Einträge) mit **Alle pausieren** / **Alle fortsetzen** und **Alle Downloads
  anzeigen**. Die Seite **Downloads** (bei Aktivierung auch in der Seitenleiste
  und in der Befehlspalette) gliedert Einträge in **Wird heruntergeladen**, **In
  der Warteschlange**, **Pausiert**, **Abgeschlossen** und **Fehlgeschlagen**
  mit der zusätzlichen Gruppe **Dateien werden gelöscht…** sowie Aktionen für
  **Pause**, **Fortsetzen**, **Entfernen**, **Erneut
  versuchen**, **Ansehen**, **Im Ordner anzeigen**, **Aus Liste entfernen** oder
  **Datei löschen**. Einträge in der Warteschlange lassen sich mit **Nach
  oben**, **Nach unten**, **Nach ganz oben** oder per Drag-and-Drop neu ordnen,
  ohne laufende Übertragungen zu beeinflussen.
  **Aus Liste entfernen** behält die Dateien eines abgeschlossenen Downloads.
  **Datei löschen** löscht die Video- oder Audiodatei, gespeicherte Untertitel
  und das Vorschaubild. **Entfernen** stoppt einen unfertigen Download und
  löscht seine Teildateien und bereits gespeicherten Dateien. **Abgeschlossene
  entfernen** fragt nach einer Bestätigung für die angezeigte Anzahl von
  Downloads. Jeder Eintrag bleibt bis zur Löschung seiner Dateien in der Liste.
  Schlägt die Löschung fehl, können Sie es beim selben Eintrag erneut versuchen.
- **Offline-Wiedergabe**: Das Öffnen eines heruntergeladenen Videos an beliebiger
  Stelle in der App spielt die lokale Datei direkt ohne `yt-dlp` oder
  Netzwerkanfragen ab (das Qualitätsmenü des Players wird bei lokalen Dateien
  ausgeblendet). Ohne Netzwerk zeigt die Wiedergabeseite die gespeicherten
  Metadaten (Beschreibung, Kapitel, Datum und Aufrufe) mit dem Hinweis
  **Offline: gespeicherte Details werden angezeigt**, und Vorschaubilder greifen
  auf die lokal gespeicherte Kopie zurück.
- **Speicherort**: Mediendateien landen standardmäßig im Videos-Ordner des
  Systems unter `YouTFast` (änderbar unter **Einstellungen → Downloads →
  Download-Ordner**). Warteschlangeneinträge (bis zu 500) liegen in
  `downloads.json`, gespeicherte Vorschaubilder in
  `<data>/downloads/thumbnails/` und laufende Teildateien in
  `<cache>/downloads/partial/<id>/`.
- **Flatpak**: Die Flatpak-Sandbox gewährt Schreibzugriff nur auf
  `xdg-videos/YouTFast` (`--filesystem=xdg-videos/YouTFast:create`) und enthält
  keine `ffmpeg`-CLI; Flatpak-Installationen bieten daher **360p (einzelne
  Datei)** und **Nur Audio** an.

## Hilfe

Wenn YouTube Anfragen begrenzt oder Sie auffordert, zu bestätigen, dass Sie
kein Bot sind, pausiert YouTFast neue YouTube-Anfragen, um eine längere Sperre
zu vermeiden. Der Hinweis zeigt die verbleibende Zeit an. **Erneut versuchen**
und **Mehr laden** sind deaktiviert, wenn sie YouTube kontaktieren würden.
Bereits geladene Zeilen können Sie weiterhin einblenden. Nach Ablauf des
Countdowns können Sie die Wiedergabe oder eine Liste erneut laden, ein Video
öffnen oder eine Suche absenden. Dann prüft eine Anfrage, ob YouTube wieder
Anfragen zulässt.
Hintergrundanfragen werden erst nach einer erfolgreichen Prüfung fortgesetzt.
Die Wartezeit beträgt zunächst zwei Minuten und verlängert sich, wenn YouTube
die Prüfung weiterhin ablehnt.

Abwarten gibt YouTube Zeit, die vorübergehende Begrenzung aufzuheben. Falls der
nächste Versuch ebenfalls blockiert wird, kann ein anderes Netz helfen: Die
Begrenzung kann für eine gemeinsam genutzte öffentliche IP-Adresse gelten.
Ein Netzwechsel überspringt den Countdown der App nicht.

YouTube verweigert die Streams eines Videos einige Sekunden lang, nachdem es sie
ausgegeben hat (bis zu ihrem Zeitpunkt `available_at`). libmpv 0.42+ (mit Lua)
wartet diesen Zeitpunkt ab; mit älterem libmpv versucht YouTFast den
abgewiesenen Stream stattdessen nach 0, 1, 3 und 7 Sekunden erneut zu öffnen,
sodass ein Video einige Sekunden später als mit 0.42 starten kann. Mit libmpv
0.42+ oder dem Flatpak wird direkt auf den Stream gewartet statt wiederholt.

Zeigt die Wiedergabe **„Dieses Video konnte nicht abgespielt werden. Die
Ursache ist unbekannt. Versuchen Sie, das Video erneut zu öffnen.“**, wurde der
Stream auch nach etwa 11 Sekunden Wiederholungen abgewiesen, oder etwas anderes
ist fehlgeschlagen: Folgen Sie den
[Schritten zur Fehlerbehebung bei der Installation](install.md#wenn-etwas-schiefgeht).

Lesen Sie [CONTRIBUTING.md](../../../CONTRIBUTING.md) für Fehlerberichte und
[SECURITY.md](../../../SECURITY.md) für vertrauliche Konto-/Sicherheitsprobleme.
