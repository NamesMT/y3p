# Websites ausfüllen

Nur die Erweiterung kann Websites ausfüllen. In der Web-App kopierst du stattdessen. Um dich ohne Passwort anzumelden, lies [Passkeys für Websites](./passkeys.md).

## Eine Website erlauben {#allow}

Zu einem Eintrag gehören Websites, und dort füllt y3p ihn aus. Auf jeder anderen [fragt es zuerst](#new-website). Es gibt zwei weitere Wege, eine hinzuzufügen:

- **Im Eintrag:** Gib die Adresse unter **Website** ein und speichere. Wähle unter **Gilt für** die Option **Auch Subdomains**, wenn sie auch für Adressen wie `login.example.com` gilt.
- **Im Popup:** Kopiere einen Code, während du auf der Website bist. Wenn y3p fragt, ob es dort ausfüllen darf, prüfe die Adresse und klicke auf **Erlauben**.

## Eine Anmeldung ausfüllen {#fill}

| Womit | Tu dies |
|---|---|
| **Mit dem Popup** | Klicke auf **Auf … ausfüllen** mit dem Namen der Website. |
| **Mit dem y3p-Symbol** | Klicke in ein Passwort- oder Codefeld, dann auf das Symbol daneben, und wähle im Popup einen Eintrag. |
| **Mit der Tastatur** | Drücke <kbd>Alt</kbd>+<kbd>Umschalt</kbd>+<kbd>F</kbd>. Das füllt sofort aus, wenn genau ein Eintrag passt und er keine [Zusatzsperre](./extra-lock.md) hat. Sonst öffnet sich das Popup: Tippe, um zu suchen, wähle mit den Pfeiltasten und drücke die Eingabetaste. |
| **Mit der rechten Maustaste** | Klicke in das Feld und wähle **Mit y3p ausfüllen**. Das Popup öffnet sich: Klicke auf einen Eintrag. |

y3p sendet nie ein Formular ab: Klicke selbst auf die Schaltfläche der Website.

**Für die rechte Maustaste** schalte zuerst **Einstellungen → Ausfüllen → Über das Kontextmenü ausfüllen** ein.

**Unter Windows** kann Alt+Umschalt auch die Tastatursprache wechseln. Wähle unter `chrome://extensions/shortcuts` andere Tasten. Für Firefox steht es [hier](./firefox.md#differences).

### Der Schnellzugriff {#quick-button}

**Schnellzugriff neben Eingabefeldern anzeigen** ist von Anfang an eingeschaltet. Öffne zuerst y3p auf der Seite über die Symbolleiste oder drücke <kbd>Alt</kbd>+<kbd>Umschalt</kbd>+<kbd>F</kbd>. Das Tastenkürzel kann auch sofort einen passenden Eintrag ausfüllen. Um ein Passwort zu generieren, ohne etwas auszufüllen, öffne y3p über die Symbolleiste.

Mit [dauerhaftem Websitezugriff](./passkeys.md#before) erscheint das Symbol automatisch. Du kannst beide Einstellungen unabhängig voneinander ändern, während der Einrichtung oder unter **Einstellungen → Ausfüllen**.

Das Symbol erscheint auf der Hauptseite neben dem Passwort- oder Codefeld, in das du geklickt hast. Mit Escape blendest du es aus. Wähle das Konto im Popup von y3p, auch wenn nur eines passt. Passt genau ein Eintrag, füllt ihn das Tastenkürzel oben in einem Schritt aus.

Um ein Passwort zu erstellen, klicke auf das Symbol neben einem Passwortfeld und dann auf **Passwort generieren → Dieses Passwort verwenden**. Prüfe die Website, gib deinen Kontonamen ein und klicke auf **Speichern**. Das legt einen Eintrag im gewählten Tresor an. Dein Konto auf der Website ändert sich dadurch nicht. Ist ein Feld für ein neues Passwort bestimmt, kopiere das generierte Passwort und füge es in das Formular ein.

### Auf einer neuen Website {#new-website}

Du hast das Popup mit dem Schnellzugriff, der Tastatur oder der rechten Maustaste geöffnet und wählst einen Eintrag, der noch nicht für diese Website ist. Dann kopiert y3p ihn und fragt:

- **Erlauben und ausfüllen** fügt die Website zum Eintrag hinzu. Die Eingabetaste oder ein zweiter Klick auf den Eintrag tut dasselbe.
- **Einmal ausfüllen** fügt sie nicht hinzu. <kbd>Strg</kbd>+Klick auf den Eintrag oder <kbd>Strg</kbd>+<kbd>Eingabe</kbd> tut das sofort.

**Wenn der Eintrag schon zu einer anderen Website gehört, sieh dir die Adresse genau an:** Diese hier kann gefälscht sein. y3p füllt dann nur mit einer dieser beiden Schaltflächen aus.

## Anmeldedaten speichern {#save}

Gib Konto und Passwort auf der Website ein. Öffne y3p über die Symbolleiste, bevor du sie abschickst, und klicke auf **Anmeldedaten von dieser Seite speichern**. Prüfe das Formular und klicke auf **Speichern**.

**Damit y3p von selbst fragt,** schalte den [dauerhaften Websitezugriff](./passkeys.md#before) und **Anbieten, Anmeldedaten zu speichern** ein, während der Einrichtung oder unter **Einstellungen → Ausfüllen**. Wenn du dich anmeldest, registrierst oder ein Passwort änderst, fragt danach eine kleine Leiste auf der Seite, ob die Anmeldedaten gespeichert werden sollen. Klicke auf **Speichern**, und y3p öffnet sich. Aktualisiere einen vorhandenen Eintrag oder wähle **Als neuen Eintrag speichern**.

- **Solange y3p gesperrt ist,** fragt es auch, denn dann kann es nicht wissen, ob die Anmeldedaten schon gespeichert sind. Entsperre es zum Speichern.
- Nach **Jetzt nicht** fragt y3p auf dieser Website nicht mehr, bis du den Browser schließt.
- Wenn du 5 Minuten nicht antwortest oder ein Tresor gesperrt wird, vergisst y3p die Anmeldedaten.
- In privaten Fenstern und bei einem Anmeldefeld einer anderen Website fragt y3p nicht.

**Fragt der Browser auch?** Schalte das Speichern in den Einstellungen seines eigenen Passwortmanagers aus.

## Warum hat es nicht ausgefüllt? {#why-not}

- **Die Adresse gehört nicht zu den Websites des Eintrags.** Vergleiche sie Buchstabe für Buchstabe. Wenn du die Adresse nicht kennst, ist es vielleicht eine gefälschte Website: Erlaube sie nicht.
- **Die Seite hat kein https.** y3p füllt dort nicht aus, weil andere im Netzwerk mitlesen könnten.
- **Das Anmeldefeld gehört zu einer anderen Website.** Manche Seiten betten ein solches Feld ein. y3p füllt es nicht aus.
- **y3p hat nichts zum Ausfüllen gefunden.** Felder, bei denen es sich nicht sicher ist, lässt es aus. Kopiere stattdessen.
- **Es ist eine Seite von Chrome selbst.** Erweiterungen können dort nicht ausfüllen.
- **Mehrere Einträge passen, der Tresor ist gesperrt, oder der Eintrag hat die Zusatzsperre.** Dann öffnen die Tasten das Popup, wo du entsperrst und auswählst.

Kopieren funktioniert immer, auch auf einer gefälschten Website. **Sieh dir die Adresse an, bevor du einfügst.**
