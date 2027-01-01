# Import und Export

## Aus einer anderen App importieren {#apps}

Öffne **Einstellungen → Import und Export → Aus anderer App importieren**.

- **Auf einem Smartphone:** Tippe oben auf das Zahnrad und wähle **Import und Export** in der Liste.
- **Auf einem breiten Bildschirm:** Du kannst auch auf **Importieren** neben dem Suchfeld klicken.
- **Im Popup der Erweiterung:** Klicke zuerst auf **Vollansicht öffnen**.

Du siehst eine Liste, bevor etwas gespeichert wird. Sie nennt, was y3p nicht übernehmen kann, etwa Codes, die Verwendungen zählen (HOTP), und die von Steam. Behalte dafür die andere App.

### Google Authenticator {#google-authenticator}

1. Öffne auf dem Smartphone das Menü der App, dann **Konten übertragen**, **Konten exportieren**. Wähle höchstens 3 Konten auf einmal: Dann sind die QR-Codes leichter zu lesen.
2. Wähle in y3p **Google Authenticator**, dann **Kamera starten**, und erlaube die Kamera.
3. Halte das Smartphone 15 bis 25 cm vor die Kamera. Wenn es mehrere QR-Codes gibt, zeige einen nach dem anderen.

**Ist y3p auf demselben Smartphone?** Mach einen Screenshot von jedem QR-Code, wenn das Smartphone das zulässt, und klicke auf **Bild öffnen oder einfügen**. Oder importiere auf einem Computer und [synchronisiere](./sync.md).

### 2FAS {#2fas}

1. Öffne auf dem Smartphone **Einstellungen**, **2FAS Backup** und exportiere eine Datei, am besten mit Passwort. Übertrage sie auf das Gerät mit y3p.
2. Wähle in y3p **2FAS**, dann **Datei öffnen**. Wenn sie ein Passwort hat, gib es ein und klicke auf **Öffnen**.

### authenticator.cc {#authenticator-cc}

1. Öffne in dieser Erweiterung **Einstellungen**, **Sicherung** und lade eine Datei herunter. Wenn du dort ein Passwort festgelegt hast, nimm die Datei mit dem Passwort.
2. Wähle in y3p **authenticator.cc**, dann **Datei öffnen**.

Ein Download ohne Passwort ist meist eine Textdatei, die keine hexadezimalen Schlüssel enthalten kann. Wenn y3p solche Einträge als ausgelassen nennt, lege in dieser Erweiterung ein Passwort fest und nimm die Datei mit dem Passwort.

### Bitwarden {#bitwarden}

1. Öffne in der Web-App von Bitwarden **Einstellungen**, **Export**. Auch die Erweiterung und die Desktop-App können exportieren.
2. Wähle das Format **.json (Encrypted)** und den Typ **Passwortgeschützt**, und gib ein neues Passwort für die Datei ein.
3. Wähle in y3p **Bitwarden**, dann **Datei öffnen**. Gib das Passwort der Datei ein und klicke auf **Öffnen**.

**Konto eingeschränkt** ist der falsche Typ: Eine solche Datei kann nur dein Bitwarden-Konto öffnen. y3p liest auch **.json** und **.csv**, aber diese sind nicht verschlüsselt: Lösche sie bald. **.json** ist die bessere der beiden: Die CSV-Datei enthält nur Logins und Notizen, ohne Passkeys, frühere Passwörter und die Regeln für Websites. **.zip** kann y3p nicht öffnen.

JSON übernimmt Passkeys, die ES256 auf P-256 verwenden. Der erste bleibt bei seinem Login, auch wenn dieser kein Passwort hat. Jeder weitere Passkey wird ein eigener Eintrag. Ein Einmalcode bekommt ebenfalls einen eigenen Eintrag, wenn es ein Passwort oder einen Passkey gibt. Notizen kommen mit, aus JSON auch frühere Passwörter. Archivierte Logins stehen in der Liste und sind zunächst nicht ausgewählt.

| In Bitwarden | In y3p |
|---|---|
| Website mit der Regel **Basis-Domain** | Diese Adresse und ihre Subdomains |
| **Host**, **Beginnt mit** oder **Exakt**, oder keine eigene Regel | Nur diese Adresse. y3p achtet auf den Host, nicht auf den Pfad |
| **Regulärer Ausdruck** oder **Nie** | Ausgelassen |

Für eine Website ohne eigene Regel gilt deine Standardeinstellung in Bitwarden, und die steht nicht in der Datei.

**Das bleibt in Bitwarden:** Passkeys, die y3p nicht lesen kann, benutzerdefinierte Felder, Karten, Identitäten, sichere Notizen, SSH-Schlüssel, angehängte Dateien und Codes von Steam. Die Liste nennt jeden Eintrag, dem etwas fehlt. Sie sagt auch, ob es Ordner oder Sammlungen gab. Favoriten und die Frage nach dem Master-Passwort vor dem Öffnen eines Eintrags werden ebenfalls nicht übernommen.

**Teilt eine Organisation Logins mit dir?** Im Export deines eigenen Tresors fehlen sie. Die Organisation hat einen eigenen Export.

### Deine Codes prüfen {#check-your-codes}

1. Sieh die Liste durch und klicke auf **Importieren**. Auf der Schaltfläche steht auch, wie viele Codes es sind.
2. Klicke auf **Backup exportieren** und [speichere die verschlüsselte Datei](./backup.md#export). Bis dahin sind die neuen Codes nur auf diesem Gerät.
3. Öffne **Codes** und vergleiche einige mit der anderen App. Beide müssen zur selben Zeit dasselbe anzeigen.
4. Wenn nichts ausgelassen wurde, lösche die Exportdatei und jedes Bild der QR-Codes, auch aus dem Papierkorb und aus einer Cloud, die sie kopiert hat. Jeder, der sie hat, kann deine Codes erzeugen.

**Behalte die andere App**, mit ihren Codes darin.

::: warning Wurde etwas ausgelassen?
Dann ist die Exportdatei oder ein Bild vielleicht die einzige Kopie davon. Bewahre sie an einem sicheren Ort auf und lösche sie erst, wenn du sie nicht mehr brauchst.
:::

## Passwörter aus einer CSV-Datei {#csv}

**Eine CSV-Datei ist nicht verschlüsselt.** Jeder, der sie hat, kann deine Passwörter lesen. Speichere sie nicht in einem Ordner, der synchronisiert oder geteilt wird.

1. Exportiere die Passwörter im anderen Browser oder in der anderen App als CSV. In Chrome geht das unter `chrome://password-manager/settings`.
2. Öffne in y3p [den Import](#apps), wähle **Passwörter (CSV)**, dann **Datei öffnen**.
3. Sieh die Liste durch und klicke auf **Importieren**. Auf der Schaltfläche steht auch, wie viele Einträge es sind.
4. Klicke auf **Backup exportieren** und [speichere die verschlüsselte Datei](./backup.md#export).
5. Melde dich mit den neuen Passwörtern auf einigen Websites an.
6. Wenn etwas ausgelassen wurde, kopiere aus der CSV-Datei, was du brauchst: Sie ist vielleicht die einzige Kopie. Lösche die Datei danach, auch aus dem Papierkorb.

y3p liest die Dateien von Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane und Proton Pass. Für eine andere App muss die erste Zeile diese Spaltennamen enthalten: `password`, und einen Namen oder eine Website. Für Bitwarden ist [die JSON-Datei](#bitwarden) besser.

| In y3p | Spalte in der Datei |
|---|---|
| Passwort | `password` |
| Name | `name` oder `title` |
| Website | `url` oder `website` |
| Konto | `username`, oder `email`, wenn diese Spalte leer ist |
| Notizen | `note`, `notes` oder `extra` |
| Ein Code, als eigener Eintrag | `otpauth`, `totp` oder `otpsecret`, mit einem Einrichtungslink |

**Nichts anderes aus der Datei wird übernommen**, etwa Ordner und Kreditkarten. Die Liste warnt dich vor solchen Spalten. Sie nennt auch Einträge ohne Passwort und Websites, die y3p nicht übernehmen kann, etwa solche mit `http`.

## Eine Datei von y3p {#json}

Die JSON-Datei aus [**Ohne Verschlüsselung exportieren**](#move-out) kann wieder zurückkommen. Öffne [den Import](#apps), wähle **y3p (JSON)**, dann **Datei öffnen**. Die Datei ist nicht verschlüsselt: Lösche sie, wenn du sie nicht mehr brauchst.

**JSON bewahrt keine Zusatzsperren auf.** Füge die [Zusatzsperre](./extra-lock.md) nach dem Import jedem Eintrag erneut hinzu, der sie braucht. Um die Sperren zu behalten, stelle stattdessen ein verschlüsseltes Backup wieder her.

Frühere Versionen kommen auch mit, allerdings mit dem Datum des Imports. Was im Papierkorb war, steht in der Liste und ist zunächst nicht ausgewählt.

Die Datei enthält kein Kit und keine Geräte. Um einen ganzen Tresor zurückzubekommen, [stelle ein verschlüsseltes Backup wieder her](./backup.md#restore).

## Ein einzelner QR-Code {#qr-code}

- **Auf einer Website, mit der Erweiterung:** Öffne dort das Popup und klicke auf **Diese Seite nach einem QR-Code absuchen**.
- **Auf Papier oder einem anderen Bildschirm:** Klicke unter **Codes** auf die Plus-Schaltfläche **Code hinzufügen**, dann auf **QR-Code lesen** und **Kamera verwenden**. Vom Popup aus öffnet sich dafür die Vollansicht.
- **Auf dem Smartphone, das du in der Hand hältst:** Mach einen Screenshot. Klicke auf **Code hinzufügen**, **QR-Code lesen** und **Bild öffnen**.

Klicke dann auf **Speichern**. Lösche den Screenshot, sobald der Code funktioniert.

## In eine andere App umziehen {#move-out}

::: warning Diese Dateien sind nicht verschlüsselt
Jeder, der eine bekommt, kann sie lesen. Speichere sie nicht in einem Ordner, der synchronisiert oder geteilt wird. Keine davon ist ein Backup: Nur [ein verschlüsseltes](./backup.md#export) bringt einen Tresor mit seinem Kit und seinen Geräten zurück.
:::

| Auswahl | Die Datei enthält | Es fehlt |
|---|---|---|
| **Alles, als JSON** | Passwörter, Passkeys, Codes, Wiederherstellungscodes, Tokens, Notizen, frühere Versionen und den Papierkorb | Das Kit, die Geräte und die Zusatzsperren |
| **Nur die Passwörter, als CSV** | Passwörter mit Namen, Konten, Websites und Notizen | Passkeys, Codes, Wiederherstellungscodes, Tokens, frühere Versionen und der Papierkorb |
| **Nur die Codes, als Einrichtungslinks** | Einen `otpauth://`-Link für jeden Code, mit Namen und Konto | Alles andere, auch Notizen und Websites |

1. Öffne **Einstellungen → Import und Export → Ohne Verschlüsselung exportieren**.
2. Wähle eine der drei Möglichkeiten, gib dein Master-Passwort ein und klicke auf **Weiter**.
3. Lies, was die Datei enthalten wird, und klicke auf **Ohne Verschlüsselung speichern**.
4. Öffne die Datei in der anderen App. Sobald alles da ist, lösche die Datei, auch aus dem Papierkorb.

**Die CSV-Datei** ist für die meisten Passwortmanager und Browser, etwa Bitwarden, 1Password, Chrome und Firefox. Wenn die andere App fragt, woher die Datei kommt, wähle Chrome. Aus einem Eintrag mit mehreren Websites wird für jede ein eigener.

**Die Einrichtungslinks** sind Text, den viele Authenticator-Apps lesen können. **Die JSON-Datei** kann [nach y3p zurückkommen](#json), und ihr [Format](../../../../spec/export.md) ist für andere Programme aufgeschrieben (auf Englisch).
