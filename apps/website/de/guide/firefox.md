# y3p in Firefox

Die Erweiterung funktioniert auch in Firefox 153 oder neuer auf einem Computer. Hier steht nur, was dort anders ist: Alles andere findest du unter [Erste Schritte](./start.md). Auf einem Smartphone nimmst du die [Web-App](./web.md).

## Installieren {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info Die Erweiterung ist noch nicht im Store von Mozilla
Nutze bis dahin die [Web-App](./web.md#install) in Firefox. Später kannst du deinen Tresor mit der Erweiterung synchronisieren.
:::

</div>

1. Öffne <a :href="$frontmatter.firefoxStore">die Seite von y3p auf addons.mozilla.org</a>. Prüfe die Adresse: Sie muss mit `https://addons.mozilla.org/` beginnen.
2. Klicke auf **Zu Firefox hinzufügen** und dann auf **Hinzufügen**.
3. Klicke in der Symbolleiste auf das Puzzleteil, dann auf das Zahnrad neben y3p, und wähle **An Symbolleiste anheften**.
4. Klicke in der Symbolleiste auf die Schaltfläche von y3p, dann auf **y3p einrichten**, und [erstelle deinen ersten Tresor](./start.md#first-run).

Firefox aktualisiert y3p von selbst.

::: warning Entferne y3p nie
Wenn du die Erweiterung aus Firefox entfernst, löscht das deine Tresore und alles andere, was y3p in diesem Browser hat. [Exportiere vorher ein Backup](./backup.md#export).
:::

## Was Firefox dich fragt {#permissions}

- **Beim Installieren** sagt Firefox, dass y3p die Zwischenablage ändern kann, was es zum Kopieren braucht, und dass es keine Datenerhebung benötigt.
- **Wenn du die [Synchronisierung](./sync.md) einrichtest,** fragt Firefox, ob y3p auf die Adresse deines Speichers zugreifen darf und ob es Authentifizierungs-Informationen und personenbezogene Daten sammeln darf. Bei Google Drive und OneDrive stellt es nur die zweite Frage.
- **Wenn du [Dauerhaften Websitezugriff aktivieren](./passkeys.md#before) einschaltest,** fragt Firefox nach Zugriff auf alle Websites.
- **Wenn du mit der Kamera scannst,** fragt Firefox, ob y3p sie benutzen darf.

So nennt Firefox es immer, wenn Daten den Browser verlassen, auch wenn sie an deinen eigenen Server gehen. **Wir bekommen nichts davon.** y3p sendet deinen verschlüsselten Tresor, und nur an den Speicher, den du gewählt hast. Klicke auf **Erlauben**, sonst kann y3p nicht synchronisieren.

Um etwas zurückzunehmen, öffne `about:addons`, wähle y3p und dann **Berechtigungen und Daten**. Dann synchronisiert y3p nicht mehr, bis du es wieder erlaubst. Wenn du die Synchronisierung des letzten Tresors beendest, gibt y3p beides von selbst zurück.

## Was anders ist als in Chrome {#differences}

- **Kein Entsperren mit Biometrie oder Passkey.** Firefox bietet das Erweiterungen noch nicht an, deshalb gibst du dein Master-Passwort ein. Die [Web-App kann es](./start.md#passkey).
- **[Passkeys für Websites](./passkeys.md) brauchen mehr Klicks.** Ohne diese Einstellung öffne y3p nach jedem Laden der Seite erneut. Anfragen, die eine Website schon beim Laden stellt, brauchen diese Einstellung, und Anmeldefelder einer anderen Website innerhalb einer Seite funktionieren gar nicht.
- **Keine privaten Fenster.** Dort funktioniert y3p nicht, und auch dann nicht, wenn Firefox so eingestellt ist, dass es nie eine Chronik anlegt.
- **Backups landen in deinen Downloads.** Wähle die Datei danach noch einmal aus, damit y3p sie prüfen kann. Erst dann zählt sie.
- **Andere Tasten zum Ausfüllen:** Öffne `about:addons`, klicke auf das Zahnrad und wähle **Tastenkombinationen von Erweiterungen verwalten**.
- **Seiten, auf denen y3p nicht ausfüllen kann:** die von Firefox selbst und einige von Mozilla, etwa addons.mozilla.org. Kopiere dort stattdessen.
- **Weniger Schutz vor bösartigen Dateien.** Ein eigener Teil von y3p liest die Bilder und Dateien, die du importierst. In Chrome trennt der Browser ihn vom Netzwerk und von deinen Tresoren. In Firefox macht y3p das selbst, und das ist schwächer. Importiere nur Dateien, denen du vertraust.
