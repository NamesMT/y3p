# Erste Schritte

## Welche App? {#choose-an-app}

| App | Für wen sie gedacht ist |
|---|---|
| **Chrome-Erweiterung** | [Chrome 157](../../../../docs/chrome-versions.md "Chrome 150 bis 156 geht auch, mit weniger Funktionen. Zum Beispiel kann y3p kopierte Passwörter nicht von selbst aus der Zwischenablage löschen.") oder neuer auf einem Computer. Sie kann [Websites ausfüllen](./fill.md) und sich mit [Passkeys anmelden](./passkeys.md), und dort ist es weniger wahrscheinlich, dass Chrome deinen Tresor löscht. [Installieren](#install) |
| **Web-App** | Eine schnelle Alternative für alle Plattformen, auf Smartphone und Computer. Installiere sie auf einem iPhone oder iPad oder in Safari auf einem Mac, **bevor** du einen Tresor erstellst. [Die Web-App installieren](./web.md#install) |

**Firefox auf einem Computer?** Auch dafür gibt es eine Erweiterung: [y3p in Firefox](./firefox.md) sagt, wie weit sie ist und was anders ist.

**Hast du schon einen Tresor?** Hol dir zuerst die App. Wähle dann auf der ersten Seite:

- **Backup wiederherstellen**, wenn du eine Backup-Datei und ihr Kit hast. [So stellst du es wieder her](./backup.md#restore)
- **Synchronisiertem Tresor beitreten**, wenn du ihn synchronisierst. [Mit einem anderen Gerät](./sync.md#another-device) oder [ohne eines](./sync.md#no-device-left)

## Aus dem Chrome Web Store installieren {#install}

1. Öffne [die Seite von y3p im Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Prüfe die Adresse: Sie muss mit `https://chromewebstore.google.com/` beginnen und mit `jdinbnhdmjdijmhglhphihcplkpapakl` enden.
2. Klicke auf **Hinzufügen** und bestätige.
3. Klicke in der Symbolleiste auf das Puzzleteil und pinne y3p an.
4. Klicke in der Symbolleiste auf die Schaltfläche von y3p und dann auf **y3p einrichten**. Die erste Seite öffnet sich.

Chrome aktualisiert y3p von selbst.

::: warning Entferne y3p nie
Wenn du die Erweiterung aus Chrome entfernst, löscht das deine Tresore und alles andere, was y3p in diesem Browser hat. [Exportiere vorher ein Backup](./backup.md#export).
:::

## Aus einem Ordner laden {#load-it-from-a-folder}

Das brauchst du nur für eine Version, die nicht im Store ist, oder für eine, die du selbst erstellt hast. Aktualisieren musst du y3p dann selbst. Lade `y3p-extension-<version>.zip` aus den [Releases](https://github.com/NamesMT/y3p/releases) herunter, oder [erstelle sie selbst](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md) (Anleitung auf Englisch).

1. Entpacke die ZIP-Datei an einen Ort, an dem sie bleiben kann, etwa `C:\y3p` unter Windows. Chrome liest die Dateien dort bei jedem Start.
2. Öffne `chrome://extensions` und schalte oben rechts den **Entwicklermodus** ein. Lass ihn eingeschaltet: Ohne ihn schaltet Chrome y3p aus.
3. Klicke auf **Entpackte Erweiterung laden** und wähle den Ordner, in dem `manifest.json` liegt.
4. Prüfe die ID unter dem Namen „y3p Authenticator - offiziell“. Sie muss `jdinbnhdmjdijmhglhphihcplkpapakl` sein. Sie ist immer dieselbe, egal wo der Ordner liegt, und deine Tresore gehören zu ihr.
5. Klicke in der Symbolleiste auf das Puzzleteil und pinne y3p an.
6. Klicke in der Symbolleiste auf die Schaltfläche von y3p und dann auf **y3p einrichten**. Die erste Seite öffnet sich.

## Deinen ersten Tresor erstellen {#first-run}

Ab hier sind die Erweiterung und die Web-App gleich.

1. Wähle eine Darstellung und klicke auf **Tresor erstellen**.
2. Gib dem Tresor und diesem Gerät einen Namen.
3. Klicke auf **5 zufällige Wörter vorschlagen**, schreib die Wörter auf und gib sie noch einmal ein. Oder gib zweimal ein eigenes Master-Passwort mit mindestens 8 Zeichen ein. **Niemand kann es zurücksetzen.**
4. Wenn du Codes und Passwörter getrennt halten willst, schalte **Danach einen eigenen Tresor für Passwörter einrichten** ein. Dieser Tresor braucht ein anderes Passwort sowie ein eigenes Kit und Backup.
5. Klicke auf **Tresor erstellen**.

## Dein Kit sichern {#save-your-kit}

Ein Wiederherstellungs-Kit ist ein Code auf Papier. Ohne es öffnet sich ein Backup nur auf diesem Gerät, selbst wenn du dein Master-Passwort kennst.

1. Wähle **Normal** oder **Streng** und klicke auf **Mein Kit anzeigen**. Ein normales Kit hilft, wenn du dein Passwort vergisst. Ein strenges braucht immer auch das Passwort. [Vergleiche sie](./backup.md#save-your-kit)
2. Klicke auf **Kit drucken** oder schreib den Code auf.
3. Klicke auf **Ich habe es gesichert**, gib die Gruppe ein, nach der y3p fragt, und klicke auf **Bestätigen**.

## Mit Biometrie/Passkey entsperren {#passkey}

Die Web-App und die Chrome-Erweiterung lassen sich auch mit Biometrie oder einem Passkey entsperren. Dein Fingerabdruck, dein Gesicht oder eine PIN reicht dann aus. Der Passkey kann zum Beispiel in Windows Hello, Google Passwortmanager oder iCloud-Schlüsselbund gespeichert sein, oder auf einem Sicherheitsschlüssel.

Dieser Passkey öffnet nur y3p. [Passkeys für Websites](./passkeys.md) sind andere: y3p bewahrt sie im Tresor auf und meldet dich damit bei Websites an.

1. Öffne **Einstellungen**, dann **Entsperren**, und schalte **Mit Biometrie/Passkey entsperren** ein.
2. Gib dein Master-Passwort ein und klicke auf **Einschalten**. Dein Browser fragt, wo der Passkey gespeichert werden soll, und nach deinem Fingerabdruck, deinem Gesicht oder deiner PIN.

- **Wer dein Gerät entsperren kann, kann dann auch den Tresor öffnen,** auch Einträge mit der [Zusatzsperre](./extra-lock.md). Lass das ausgeschaltet, wenn andere die PIN des Geräts oder des Passkeys kennen oder ihren Fingerabdruck darauf gespeichert haben.
- y3p fragt weiterhin von Zeit zu Zeit nach deinem Master-Passwort, damit du es nicht vergisst.
- Das gilt für einen Tresor auf einem Gerät. Ein neues Master-Passwort schaltet es wieder aus.
- Wenn du es ausschaltest, kann ein Passkey namens „y3p“ in deinem Passwortmanager bleiben. Er öffnet nichts mehr, und du kannst ihn dort löschen.

Dafür brauchst du einen aktuellen Browser und ein aktuelles System, und nicht jeder Speicherort für Passkeys unterstützt es. Wenn deiner es nicht kann, sagt y3p dir Bescheid, und du kannst einen anderen wählen.

## Deinen ersten Eintrag hinzufügen {#first-entry}

1. Klicke auf die Plus-Schaltfläche neben dem Suchfeld.
2. Gib einen **Name** und den **Einrichtungsschlüssel** ein, den die Website anzeigt.
3. Klicke auf **Speichern**.

Du kannst auch [einen QR-Code scannen](./import.md#qr-code) oder [deine Codes und Passwörter aus einer anderen App übernehmen](./import.md). Für ein Passwort öffne zuerst **Passwörter**.

Um einen Eintrag zu kopieren, klicke ihn im Popup der Erweiterung an oder tippe ihn auf einem Smartphone in der Liste an. In einem breiten Fenster klickst du ihn an und dann auf **Kopieren**.

## Wiederherstellungscodes einer Website speichern {#recovery-codes}

Viele Websites geben dir Codes, mit denen du dich ohne deinen zweiten Schritt anmelden kannst. Bewahre sie beim Eintrag auf:

1. Öffne den Eintrag auf der ganzen Seite, und klicke auf **Bearbeiten**, dann auf **Wiederherstellungscodes hinzufügen**.
2. Füge die Codes ein, einen pro Zeile. Wenn Nummern davorstehen oder sie in Spalten stehen, klicke auf **Nummern entfernen und Spalten trennen**.
3. Klicke auf **Speichern**.

Um sie zu sehen und zu kopieren, klicke unter **Wiederherstellungscodes** auf **Anzeigen**. Setze bei jedem Code, den du verwendet hast, ein Häkchen bei **Benutzt**.

**Bewahre auch anderswo eine Kopie auf,** zum Beispiel auf Papier. Wenn du deinen Tresor verlierst, helfen dir Codes nicht, die nur darin sind. Sie sind nicht dein [Wiederherstellungs-Kit](./backup.md#save-your-kit), das y3p öffnet.

## Ein Backup erstellen {#make-a-backup}

[Exportiere jetzt ein Backup](./backup.md#export), bevor du dich auf y3p verlässt. Du bist fertig, wenn du **Backup gespeichert** siehst. Bewahre die Datei und das Kit an verschiedenen Orten auf, entfernt von diesem Gerät.

Als Nächstes kannst du die [Synchronisierung einrichten](./sync.md).

## Mehr einstellen {#advanced}

Unter **Einstellungen → Erweitert** steht, was die meisten nie ändern müssen:

- **Wartezeit, bis Passkey-Schaltflächen reagieren:** zuerst eine halbe Sekunde. So beantwortet kein Klick y3p aus Versehen, der für die Website gedacht war. Nur in der Erweiterung.
- **Angezeigte Passwörter verbergen nach:** zuerst 30 Sekunden. Das gilt auch für Codes, Tokens und Notizen, die du anzeigst.
- **An mein Master-Passwort erinnern:** zuerst alle 7 Tage. Das gilt, wenn du mit Biometrie/Passkey entsperrst.
- **Kopiertes löschen nach:** in der Web-App. In der Erweiterung steht das unter **Ausfüllen**.

## Die Erweiterung aktualisieren {#update}

::: warning Klicke nie auf Entfernen
**Entfernen** in Chrome löscht deine Tresore und alles andere, was y3p auf diesem Computer hat.
:::

Chrome aktualisiert die Erweiterung aus dem Store von selbst. Nur wenn du sie aus einem Ordner geladen hast:

1. [Exportiere ein Backup](./backup.md#export).
2. Ersetze die Dateien im Ordner von y3p durch die des neuen [Releases](https://github.com/NamesMT/y3p/releases).
3. Öffne `chrome://extensions` und klicke auf der Karte von y3p auf den runden Pfeil.
