# Kit und Backup

**Du brauchst beides.** In der Backup-Datei sind deine Einträge, und nur das Wiederherstellungs-Kit öffnet sie auf einem anderen Gerät. Das Master-Passwort allein kann das nicht. Bewahre die beiden getrennt auf, und keines davon nur auf diesem Gerät.

**Gerät verloren?** [Backup wiederherstellen](#restore). **Passwort vergessen?** [Sieh, was noch hilft](#forgot-password).

## Dein Kit sichern {#save-your-kit}

Du wählst ein Kit, wenn du einen Tresor erstellst. Wenn du das übersprungen hast, klicke unter **Einstellungen → Backup und Wiederherstellung** auf **Wiederherstellungs-Kit sichern**. Jeder Tresor braucht ein eigenes Kit und Backup.

| Kit | Was ein Backup öffnet |
|---|---|
| **Normal** | Das Kit allein. Es hilft, wenn du dein Master-Passwort vergisst, aber jeder mit dem Kit und der Datei kann es öffnen. |
| **Streng** | Das Kit und das Master-Passwort aus der Zeit des Backups. Wenn du dieses Passwort vergisst, kann das Kit nicht helfen. |

1. Wähle eines und klicke auf **Mein Kit anzeigen**. y3p zeigt es nur dieses eine Mal.
2. Klicke auf **Kit drucken** oder schreib den Code auf. Scanne ihn nur mit y3p: Manche anderen Apps senden das Gelesene an eine Suchmaschine.
3. Klicke auf **Ich habe es gesichert**, gib die Gruppe ein, nach der y3p fragt, und klicke auf **Bestätigen**.

## Ein Backup exportieren {#export}

1. Klicke unter **Einstellungen → Backup und Wiederherstellung** auf **Backup exportieren** oder **Neues Backup exportieren**.
2. Klicke auf **Verschlüsseltes Backup exportieren** und speichere die Datei. Behalte den Namen, den y3p vorschlägt; er ist jedes Mal neu.
3. y3p liest die Datei zur Prüfung noch einmal. Chrome warnt vielleicht: „Website kann vorgenommene Änderungen sehen“: Das ist y3p, also erlaube es. Wenn du stattdessen **Datei wählen** siehst, wähle das Backup aus, das du gerade heruntergeladen hast.
4. Warte auf **Backup gespeichert**. Erst dann zählt es. Klicke auf **Fertig** und kopiere die Datei auf einen USB-Stick oder einen anderen Computer.

::: warning Speichere nie über ein altes Backup
Chrome leert zuerst die alte Datei. Wenn in diesem Moment etwas schiefgeht, etwa weil der Tresor gesperrt wird, hast du weder das alte noch das neue Backup.
:::

Exportiere auch dann Backups, wenn du synchronisierst: Was du löschst, verschwindet auf jedem Gerät, und ein Speicher kann Dateien verlieren.

## Ein Backup wiederherstellen {#restore}

Du brauchst die Backup-Datei und das Kit aus der Zeit des Backups. Der Name, den y3p der Datei gegeben hat, endet mit dem kurzen Namen dieses Kits und `.y3p`. **Probiere es einmal aus, bevor du es brauchst**, in einem anderen Browserprofil.

1. [Hol dir y3p](./start.md#choose-an-app) auf dem neuen Gerät. Klicke auf der ersten Seite auf **Backup wiederherstellen**, dann auf **Datei wählen**.
2. Gib den **Kit-Code** ein und klicke auf **Backup öffnen**, oder klicke auf **Stattdessen Kit scannen**. Bei einem strengen Kit fragt y3p dann nach dem Master-Passwort aus der Zeit des Backups.
3. Gib dem Gerät einen Namen. Bei einem normalen Kit wählst du außerdem ein neues Master-Passwort.
4. Klicke auf **Diesen Tresor wiederherstellen** und sieh nach, ob alles da ist.

Wenn y3p auf diesem Gerät schon einen Tresor hat, findest du **Backup wiederherstellen** unter **Einstellungen → Backup und Wiederherstellung**.

**Keine Backup-Datei?** Wenn du synchronisiert hast, kann das neueste Kit auch [den Tresor in deinem Speicher öffnen](./sync.md#no-device-left).

## Master-Passwort vergessen? {#forgot-password}

Niemand kann es für dich zurücksetzen. Diese Wege können noch helfen:

- **Der Tresor ist auf einem deiner Geräte noch offen:** Klicke dort unter **Einstellungen → Backup und Wiederherstellung** auf **Passwort ändern**. Wenn es nach dem alten fragt, klicke auf **Alles in einen neuen Tresor kopieren**.
- **Der Tresor ist gesperrt, und du hast sein neuestes Kit, ein normales:** Klicke auf dem Sperrbildschirm auf **Wiederherstellungs-Kit-Code verwenden**.
- **Du hast ein Backup und sein normales Kit:** [Stelle es](#restore) auf einem anderen Gerät oder in einem anderen Browserprofil wieder her. Wo der Tresor noch ist, fragt y3p zuerst nach seinem Passwort.

Ein strenges Kit hilft ohne das Passwort nicht.

## Ein Kit oder Passwort ersetzen {#replace}

Klicke unter **Einstellungen → Backup und Wiederherstellung** auf **Neues Kit erstellen** oder **Passwort ändern**. [Exportiere dann ein neues Backup](#export), denn ältere ändern sich nicht:

- **Ein normales Kit** öffnet nur die Backups aus seiner eigenen Zeit. Bewahre es so lange auf, wie du diese aufbewahrst.
- **Ein strenges Kit**, alt oder neu, öffnet jedes Backup seines Tresors, aber nur mit dem Master-Passwort aus der Zeit dieses Backups.

**Wenn du die Seite verlassen hast, bevor du ein neues Kit bestätigt hast,** erstelle jetzt noch eines, über **Wiederherstellungs-Kit sichern**. Bis dahin öffnet das alte Kit den Tresor auf diesem Gerät noch, aber ein altes normales Kit öffnet kein Backup, das du jetzt exportierst.

## Jemand hat vielleicht dein Kit oder Passwort {#someone-may-have-it}

**Ein neues reicht nicht.** Wer eine alte Kopie des Tresors hat, kann diese weiterhin öffnen. Und jedes strenge Kit eines Tresors öffnet ihn für immer, zusammen mit dem Master-Passwort. Nur ein neuer Tresor sperrt diese Personen aus, aber nicht aus den Kopien, die sie schon haben:

1. Klicke unter **Einstellungen → Backup und Wiederherstellung** auf **Neues Kit erstellen** oder **Passwort ändern**. Wähle **Jemand hat es vielleicht** oder **Jemand kennt es vielleicht** und klicke auf **Weiter**.
2. Klicke auf **Alles in einen neuen Tresor kopieren**. Der neue braucht ein anderes Master-Passwort. Der alte Tresor bleibt, wie er war.
3. Sichere das Kit des neuen Tresors und exportiere sein Backup.
4. y3p zeigt dann **Was noch zu tun ist**: die Synchronisierung für den neuen Tresor, deine anderen Geräte und eine Liste der Passwörter, Passkeys und Codes, die du auf den Websites ändern musst. Ändere zuerst die wichtigen. Registriere für jeden Website-Passkey auf der Website einen neuen und entferne dort den alten. Hake ihn danach in y3p ab. Richte Zwei-Faktor-Codes dort neu ein: Die alten Einrichtungsschlüssel erzeugen weiterhin dieselben Codes. Ein Eintrag wird abgehakt, wenn du das neue Passwort oder den neuen Code auf diesem Gerät speicherst, oder du hakst ihn selbst ab.

Du musst nicht alles auf einmal erledigen: Ein Hinweis über deinen Einträgen führt zurück zur Seite. Am Ende bietet sie an, die Synchronisierung des alten Tresors zu beenden, seine Dateien im Speicher zu löschen und ihn von diesem Gerät zu entfernen.

Wenn ein Gerät gestohlen wurde, [entferne es außerdem aus der Synchronisierung](./sync.md#remove-a-device).
