# Websites ausfüllen

Nur die Erweiterung kann Websites ausfüllen. In der Web-App kopierst du stattdessen.

## Eine Website erlauben {#allow}

y3p füllt einen Eintrag nur auf den Websites aus, die zu diesem Eintrag gehören. Es gibt zwei Wege, eine hinzuzufügen:

- **Im Eintrag:** Gib die Adresse unter **Website** ein und speichere. Wähle unter **Gilt für** die Option **Auch Subdomains**, wenn sie auch für Adressen wie `login.example.com` gilt.
- **Im Popup:** Kopiere einen Code, während du auf der Website bist. Wenn y3p fragt, ob es dort ausfüllen darf, prüfe die Adresse und klicke auf **Erlauben**.

## Eine Anmeldung ausfüllen {#fill}

| Womit | Tu dies |
|---|---|
| **Mit dem Popup** | Klicke auf **Auf … ausfüllen** mit dem Namen der Website. |
| **Mit der Tastatur** | Drücke <kbd>Alt</kbd>+<kbd>Umschalt</kbd>+<kbd>F</kbd>. Das füllt sofort aus, wenn genau ein Eintrag passt. Sonst öffnet sich das Popup. |
| **Mit der rechten Maustaste** | Klicke in das Feld und wähle **Mit y3p ausfüllen**. Das Popup öffnet sich, und ein Klick auf einen Eintrag füllt ihn aus. Wenn der Eintrag nicht für diese Website ist, fragt y3p zuerst. |

y3p sendet nie ein Formular ab: Klicke selbst auf die Schaltfläche der Website.

**Für die rechte Maustaste** schalte zuerst **Einstellungen → Ausfüllen → Über das Kontextmenü ausfüllen** ein.

**Unter Windows** kann Alt+Umschalt auch die Tastatursprache wechseln. Wähle unter `chrome://extensions/shortcuts` andere Tasten.

## Warum hat es nicht ausgefüllt? {#why-not}

- **Die Adresse gehört nicht zu den Websites des Eintrags.** Vergleiche sie Buchstabe für Buchstabe. Wenn du die Adresse nicht kennst, ist es vielleicht eine gefälschte Website: Erlaube sie nicht.
- **Die Seite hat kein https.** y3p füllt dort nicht aus, weil andere im Netzwerk mitlesen könnten.
- **Das Anmeldefeld gehört zu einer anderen Website.** Manche Seiten betten ein solches Feld ein. y3p füllt es nicht aus.
- **y3p hat nichts zum Ausfüllen gefunden.** Felder, bei denen es sich nicht sicher ist, lässt es aus. Kopiere stattdessen.
- **Es ist eine Seite von Chrome selbst.** Erweiterungen können dort nicht ausfüllen.
- **Mehrere Einträge passen, oder der Tresor ist gesperrt.** Dann öffnen die Tasten das Popup, wo du entsperrst und auswählst.

Kopieren funktioniert immer, auch auf einer gefälschten Website. **Sieh dir die Adresse an, bevor du einfügst.**
