# Passkeys für Websites

Mit einem Passkey meldest du dich ohne Passwort bei einer Website an. Die Erweiterung kann Passkeys erstellen, sie in deinem Tresor aufbewahren und dich damit anmelden.

Auf dieser Seite geht es um Passkeys für Websites. Der Passkey, der [y3p selbst entsperrt](./start.md#passkey), ist ein anderer: Ihn bewahrt dein Gerät oder dein Browser auf, nicht der Tresor.

## Bevor du anfängst {#before}

Eine Website kann jederzeit nach einem Passkey fragen. y3p bemerkt das auf einem von zwei Wegen:

| | Was du tust | Wo es funktioniert |
|---|---|---|
| **Ein Klick** | Öffne y3p auf der Seite, bevor du auf die Passkey-Schaltfläche der Website klickst | Chrome: in diesem Tab, solange du auf derselben Website bleibst. Firefox: nur, bis die Seite neu lädt |
| **Automatisch** | Wähle **Dauerhaften Websitezugriff aktivieren** während der Einrichtung oder später unter **Einstellungen → Ausfüllen** | Auf allen Websites. Lade bereits geöffnete Seiten neu |

Der dauerhafte Websitezugriff ist zunächst ausgeschaltet. Wenn du ihn einschaltest, fragt dein Browser nach Zugriff auf alle Websites. y3p nutzt diesen Zugriff für Passkey-Anfragen, Domain-Prüfungen und Meldungen zu deinen Passkeys. Damit erscheint auch der [Schnellzugriff neben Eingabefeldern](./fill.md#quick-button) automatisch, wenn er eingeschaltet ist. [Was es dabei liest](../privacy.md#websites-screen-and-camera), steht in der Datenschutzerklärung (auf Englisch).

Wenn du ihn ausschaltest, gibt y3p den Zugriff zurück. Wenn du über einen Server oder S3 [synchronisierst](./sync.md), fragt dein Browser danach vielleicht noch einmal nach dessen Adresse. Erlaube sie, sonst pausiert der Sync.

## Einen Passkey erstellen {#create}

1. Melde dich bei der Website an und suche in den Einstellungen deines Kontos nach dem Bereich für Passkeys, oft unter „Sicherheit“.
2. Öffne auf dieser Seite y3p über die Symbolleiste und entsperre deinen Tresor. Wenn der dauerhafte Websitezugriff eingeschaltet und dein Tresor offen ist, kannst du diesen Schritt überspringen.
3. Wähle auf der Website die Option zum Hinzufügen eines Passkeys.
4. Ein kleines Fenster von y3p fragt **Passkey erstellen?** Prüfe die Website und das Konto, wähle einen Tresor, wenn du mehrere hast, und klicke auf **Passkey erstellen**.

Der Passkey ist ein eigener Eintrag unter **Passwörter**. Wenn du für dieses Konto auch ein Passwort hast, zeigt jeder der beiden Einträge den anderen unter **Dasselbe Konto**.

**Behalte eine weitere Anmeldemöglichkeit,** mindestens bis du dich einmal mit dem Passkey angemeldet hast. Und [exportiere ein neues Backup](./backup.md#export): In älteren fehlt der Passkey.

## Anmelden {#sign-in}

1. Ohne dauerhaften Websitezugriff klicke zuerst in der Symbolleiste auf die Schaltfläche von y3p.
2. Klicke auf die Passkey-Schaltfläche der Website.
3. Das Fenster von y3p öffnet sich. Sieh dir die Website an, wähle das Konto, wenn es mehrere gibt, und klicke auf **Anmelden**.

- **Ist dein Tresor schon offen?** Dann genügt ein Klick auf **Anmelden**, auch wenn die Website eine Bestätigung deiner Identität verlangt. y3p teilt ihr mit, dass deine Identität bestätigt wurde, weil du den Tresor entsperrt hast. Solange er offen ist, kann sich also jeder an deinem Computer dort anmelden. Gib einem Passkey die [Zusatzsperre](#extra-lock), wenn y3p jedes Mal fragen soll.
- **Ist y3p gesperrt?** Das Fenster bittet dich, es zu entsperren, wenn einer deiner Tresore Passkeys hat. Sonst übernimmt der Browser.
- **Willst du einen anderen Passkey verwenden,** etwa einen auf deinem Smartphone oder einem Sicherheitsschlüssel? Klicke auf **Browser oder Sicherheitsschlüssel verwenden**.
- **Manche Websites fragen schon beim Laden der Seite,** um Passkeys im Anmeldefeld anzubieten. Wenn y3p entsperrt ist und einen hat, erscheint eine Zahl auf seiner Schaltfläche: Öffne y3p und klicke auf **Mit Passkey anmelden**. Ohne dauerhaften Websitezugriff öffne y3p einmal auf dieser Seite, öffne es dann erneut und klicke auf **Seite neu laden**. In Firefox geht es nur mit dieser Einstellung.

::: warning y3p fragt nie in einer Webseite nach deinem Master-Passwort
Es fragt nur in seinem eigenen Fenster, in seinem Popup und in seiner Vollansicht. Wenn eine Website ein Feld zeigt, das wie y3p aussieht, gib dort nichts ein.
:::

## Mit der Zusatzsperre {#extra-lock}

Auch ein Passkey kann die [Zusatzsperre](./extra-lock.md) haben. y3p fragt dann jedes Mal, wenn du dich damit anmeldest. Wenn du in Chrome [Biometrie oder einen Passkey zum Entsperren von y3p](./start.md#passkey) eingerichtet hast, startet **Anmelden** diese Prüfung direkt. Brich sie ab, um stattdessen dein Master-Passwort oder ein normales Wiederherstellungs-Kit zu verwenden. In Firefox brauchst du eines von diesen beiden.

**Prüfe sowohl das Passwort als auch den Passkey.** Wenn sie sich einen importierten Eintrag teilen, schützt eine Sperre beide. Wenn es getrennte Einträge sind, sperre jeden einzeln. y3p schlägt passende Einträge vor, wenn Konto und Website übereinstimmen, kann aber einen übersehen, wenn die Anmeldung eine andere Adresse nutzt.

## Auf deinen anderen Geräten {#devices}

Der [Sync](./sync.md) bringt deine Passkeys auf deine anderen Geräte, wie alles im Tresor. Du kannst dich überall dort damit anmelden, wo die Erweiterung läuft. Die [Web-App](./web.md) zeigt sie an, kann dich damit aber nicht bei Websites anmelden. Auf einem Smartphone geht es also noch nicht.

## Einen Passkey entfernen {#remove}

**Wenn du dich nur damit anmelden kannst, richte zuerst auf der Website eine weitere Anmeldemöglichkeit ein.**

1. Entferne den Passkey auf der Website, in den Einstellungen deines Kontos.
2. Verschiebe seinen Eintrag in y3p in den Papierkorb.

Der Papierkorb allein reicht nicht: Die Website nimmt diesen Passkey weiterhin an, und jemand mit einer alten Kopie deines Tresors könnte ihn verwenden.

## Ein Passkey für mehrere Domains {#related-origins}

Manche Firmen lassen dich einen Passkey für `example.com` auf `https://shop.example.org` verwenden. Ist der dauerhafte Websitezugriff eingeschaltet, prüft y3p die öffentliche Liste unter `https://example.com/.well-known/webauthn`, bevor es dir anbietet, diesen Passkey zu erstellen oder zu verwenden. Die Liste muss die genaue Adresse der anfragenden Website enthalten, einschließlich eines etwaigen besonderen Ports.

Prüfe beide Namen im Fenster von y3p, bevor du bestätigst. Wenn dir einer davon nicht bekannt vorkommt, brich ab.

Das funktioniert nur auf einer obersten HTTPS-Seite. In Firefox braucht es außerdem die für den Sync erteilten Datenberechtigungen. Wenn die Prüfung fehlschlägt oder zu lange dauert, übernimmt der Browser die Anfrage.

## Wenn eine Website eine Änderung meldet {#signals}

Manche Websites teilen dem Browser mit, wenn sie einen Passkey nicht mehr annehmen oder den Namen eines Kontos ändern. In Browsern, die diese Meldungen unterstützen, öffne y3p innerhalb von 15 Minuten auf derselben Website und entsperre den passenden Tresor. Klicke auf **Ansehen**, um den Eintrag zu öffnen, oder auf **Schließen**, um den Hinweis auszublenden. Die Meldung allein benennt nichts um und löscht nichts.

Prüfe das Konto auf der Website, bevor du einen Passkey entfernst. Stelle sicher, dass du eine weitere Anmeldemöglichkeit hast.

## Was nicht geht {#limits}

- **Eine Anfrage, die begann, bevor du y3p geöffnet hast.** Schließe das Passkey-Fenster des Browsers, öffne y3p einmal und klicke noch einmal auf die Schaltfläche der Website.
- **Eine andere Adresse derselben Website.** Ohne dauerhaften Websitezugriff brauchst du beim Wechsel von `example.com` zu `login.example.com` einen weiteren Klick auf y3p.
- **Ein Anmeldefeld einer anderen Website innerhalb einer Seite.** Das geht nur in Chrome, nur mit dauerhaftem Websitezugriff und nur zum Anmelden.
- **Ein zweiter Passwortmanager.** Auf einer Seite kann nur einer antworten. Wenn y3p sagt **Hier verwaltet eine andere Erweiterung Passkeys**, schalte Passkeys in der anderen aus.
- **Websites, die ein bestimmtes Gerät verlangen.** Manche Banken und Arbeitgeber lehnen Passkeys ab, die sich kopieren lassen, und das gilt für die in y3p.
- **Apps außerhalb des Browsers** und Seiten, auf denen keine Erweiterungen laufen dürfen, etwa der Chrome Web Store.
- **Passkeys von anderswo.** y3p kann sie aus [Bitwarden](./import.md#bitwarden) und aus [seiner eigenen JSON-Datei](./import.md#json) übernehmen. Für alle anderen erstelle auf der Website einen neuen.

Wenn y3p etwas nicht kann, überlässt es die Anfrage dem Browser. Du kannst dann einen Passkey verwenden, der dort, auf deinem Smartphone oder auf einem Sicherheitsschlüssel gespeichert ist.

## Was eine Website erfährt {#websites-learn}

- **Wenn du einen Passkey erstellst oder verwendest,** bekommt die Website einen öffentlichen Schlüssel oder eine Signatur und die Konto-ID, die sie selbst gewählt hat. Den privaten Schlüssel bekommt sie nie. Einige wenige Websites fragen auch nach einem Geheimnis, das aus dem Passkey entsteht, um etwas zu verschlüsseln.
- **Sie kann erkennen, dass du y3p verwendest.** Jeder Passkey sagt, dass er von y3p stammt. Eine Website, auf der y3p aktiv ist, kann das auch ohne Passkey bemerken.
