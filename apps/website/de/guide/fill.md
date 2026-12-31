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
| **Mit der Tastatur** | Drücke <kbd>Alt</kbd>+<kbd>Umschalt</kbd>+<kbd>F</kbd>. Das füllt sofort aus, wenn genau ein Eintrag passt und er keine [Zusatzsperre](./extra-lock.md) hat. Sonst öffnet sich das Popup: Tippe, um zu suchen, wähle mit den Pfeiltasten und drücke die Eingabetaste. |
| **Mit der rechten Maustaste** | Klicke in das Feld und wähle **Mit y3p ausfüllen**. Das Popup öffnet sich: Klicke auf einen Eintrag. |

y3p sendet nie ein Formular ab: Klicke selbst auf die Schaltfläche der Website.

**Für die rechte Maustaste** schalte zuerst **Einstellungen → Ausfüllen → Über das Kontextmenü ausfüllen** ein.

**Unter Windows** kann Alt+Umschalt auch die Tastatursprache wechseln. Wähle unter `chrome://extensions/shortcuts` andere Tasten. Für Firefox steht es [hier](./firefox.md#differences).

### Auf einer neuen Website {#new-website}

Du hast das Popup mit der Tastatur oder der rechten Maustaste geöffnet und wählst einen Eintrag, der noch nicht für diese Website ist. Dann kopiert y3p ihn und fragt:

- **Erlauben und ausfüllen** fügt die Website zum Eintrag hinzu. Die Eingabetaste oder ein zweiter Klick auf den Eintrag tut dasselbe.
- **Einmal ausfüllen** fügt sie nicht hinzu. <kbd>Strg</kbd>+Klick auf den Eintrag oder <kbd>Strg</kbd>+<kbd>Eingabe</kbd> tut das sofort.

**Wenn der Eintrag schon zu einer anderen Website gehört, sieh dir die Adresse genau an:** Diese hier kann gefälscht sein. y3p füllt dann nur mit einer dieser beiden Schaltflächen aus.

## Warum hat es nicht ausgefüllt? {#why-not}

- **Die Adresse gehört nicht zu den Websites des Eintrags.** Vergleiche sie Buchstabe für Buchstabe. Wenn du die Adresse nicht kennst, ist es vielleicht eine gefälschte Website: Erlaube sie nicht.
- **Die Seite hat kein https.** y3p füllt dort nicht aus, weil andere im Netzwerk mitlesen könnten.
- **Das Anmeldefeld gehört zu einer anderen Website.** Manche Seiten betten ein solches Feld ein. y3p füllt es nicht aus.
- **y3p hat nichts zum Ausfüllen gefunden.** Felder, bei denen es sich nicht sicher ist, lässt es aus. Kopiere stattdessen.
- **Es ist eine Seite von Chrome selbst.** Erweiterungen können dort nicht ausfüllen.
- **Mehrere Einträge passen, der Tresor ist gesperrt, oder der Eintrag hat die Zusatzsperre.** Dann öffnen die Tasten das Popup, wo du entsperrst und auswählst.

Kopieren funktioniert immer, auch auf einer gefälschten Website. **Sieh dir die Adresse an, bevor du einfügst.**
