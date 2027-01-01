# Die Zusatzsperre

Sie ist für die Einträge, die dir am wichtigsten sind, etwa deine Bank und deine E-Mail. y3p verschlüsselt ihre Geheimnisse noch einmal: Passwort, Passkey, Einrichtungsschlüssel, Token, Wiederherstellungscodes und Notizen. Danach fragt es jedes Mal, bevor es sie verwendet, auch bei offenem Tresor. Wer deinen Tresor offen vorfindet, kann sie also nicht lesen.

Kein Eintrag hat sie, bis du sie hinzufügst.

## Zu einem Eintrag hinzufügen {#add}

1. Öffne den Eintrag in der Vollansicht und klicke darunter auf **Zusatzsperre hinzufügen**. Im Popup der Erweiterung klicke zuerst auf **Vollansicht öffnen**.
2. Lies, was die Sperre tut und was sie nicht rückgängig macht, und klicke auf **Weiter**.
3. Gib dein Master-Passwort ein und klicke auf **Zusatzsperre hinzufügen**. Ein normales Kit geht auch, ebenso [Biometrie/Passkey](./start.md#passkey), wenn du das eingeschaltet hast.

Danach:

- **[Exportiere ein neues Backup](./backup.md#export)** und lass deine anderen Geräte [synchronisieren](./sync.md). Ältere Dateien enthalten die Geheimnisse weiterhin ohne diese Sperre.
- **Hatte vorher jemand anderes deinen Tresor offen?** Dann ändere auch das Passwort auf der Website und richte die Codes dort neu ein.
- **Wenn y3p eine frühere Kopie auf diesem Gerät nicht sperren konnte,** sagt es das. Es bietet an, sie zu löschen, außer wenn der Tresor sich noch mit dem alten Passwort oder Kit öffnet.
- **Hat das Konto ein Passwort und einen Passkey?** Eine Sperre schützt beide, wenn sie sich einen Eintrag teilen. Bei getrennten Einträgen sperrst du jeden einzeln. y3p bietet an, [beide zu sperren](./passkeys.md#extra-lock), wenn Konto und Website übereinstimmen. Prüfe jeden Eintrag auch dann, wenn es keinen Vorschlag gab.
- **Wenn du „Ein Teil dieses Eintrags ist nicht gesperrt“ siehst,** hat ein anderes Gerät den Eintrag gespeichert, bevor es von der Sperre wusste. Klicke auf **Auch diesen Teil sperren**.

Um sie zu beenden, klicke an derselben Stelle auf **Zusatzsperre entfernen**. Auch dafür fragt y3p. Frühere Versionen der Geheimnisse bleiben gesperrt.

## Wann y3p fragt {#when}

Jedes Mal, wenn du ein Geheimnis des Eintrags anzeigst, kopierst, ausfüllst oder änderst, auch bei jedem Code und jedes Mal, wenn du dich mit seinem [Passkey](./passkeys.md) anmeldest. Dein Master-Passwort, ein normales Kit oder Biometrie/Passkey öffnet es. Ein strenges Kit reicht nicht.

- **y3p merkt sich deine Antwort nicht.** Nur solange du den Eintrag bearbeitest oder seine früheren Versionen ansiehst, reicht eine Antwort, bis du sie schließt.
- **Vor dem Ausfüllen** nennt y3p den Eintrag und die Website. Mach nur weiter, wenn beide stimmen. Das Tastenkürzel füllt einen solchen Eintrag nie sofort aus: Es öffnet das Popup, wo du auf den Eintrag klickst.
- **Bei vielen Einträgen auf einmal,** etwa bei einem Export ohne Verschlüsselung, fragt y3p einmal. Diese Datei enthält die Geheimnisse ganz ohne Sperre.
- **Es fragt nicht,** wenn du den Namen oder das Konto änderst oder den Eintrag löschst. Es fragt aber, wenn du eine Website hinzufügst.

## Was lesbar bleibt {#readable}

Bei offenem Tresor: Name, Konto, Symbol und Websites, wann ein Token abläuft und wann jedes Geheimnis geändert wurde. Bei einem Passkey auch die Website, das Konto und wann er erstellt wurde. Bei Wiederherstellungscodes, wie viele benutzt sind. Du brauchst das, um den Eintrag zu finden, und y3p, um ihn auszufüllen. Schreib also nichts Geheimes in den Namen oder das Konto.

## Wovor sie nicht schützt {#limits}

- **Alte Dateien.** Frühere Backups und Exporte, alte Versionen in deinem Speicher und Geräte, die seitdem nicht synchronisiert haben, enthalten die Geheimnisse weiterhin ohne diese Sperre.
- **Was jemand schon vorher gesehen hat.**
- **Ein einfaches Master-Passwort.** Wer deinen Tresor offen hat, kann es unbegrenzt oft raten. Die Sperre ist nur so stark wie [dieses Passwort](../security.md#master-password).
- **Ein altes Passwort oder ein normales Kit in fremden Händen.** Zusammen mit einer Datei des Tresors aus dieser Zeit öffnet es auch diese Einträge, selbst spätere. Da hilft nur [ein neuer Tresor](./backup.md#someone-may-have-it).
- **Jemand, der deine Biometrie oder deinen Passkey verwenden kann.** Auf vielen Computern reicht die PIN des Geräts.
- **Änderungen.** Wer in deinen offenen Tresor gelangt, kann diese Geheimnisse nicht lesen, aber ersetzen oder löschen. Auch den Namen oder die Websites könnte diese Person ändern. Sieh dir also genau an, was y3p fragt.
- **Schadsoftware.** Sie kann lesen, was du tippst, und die Geheimnisse, wenn du den Eintrag öffnest.
- **Ein Eintrag, der zurückkommt.** Wenn ein Gerät einen Eintrag sperrt und ein anderes ihn endgültig löscht, kann ein drittes, das von beidem nichts wusste, ihn ohne die Sperre zurückbringen.

Wenn du dein Master-Passwort und dein Kit verlierst, kann auch diese Einträge niemand mehr öffnen.
