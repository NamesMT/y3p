# Synchronisierung

Deine Geräte teilen sich einen Tresor über einen Ort, den du wählst. Jedes hat den ganzen Tresor.

**Gerät verloren?** [Entferne es](#remove-a-device). **Kein Gerät mehr übrig?** [Hol deinen Tresor zurück](#no-device-left).

::: warning Synchronisierung ist kein Backup
Was du löschst, verschwindet überall, und ein Speicher kann Dateien verlieren. Bewahre auch ein [Wiederherstellungs-Kit und eine Backup-Datei](./backup.md) auf.
:::

## Wählen, wo synchronisiert wird {#where}

| Ort | Was du brauchst | Wenn du alle Geräte verlierst, brauchst du dein Kit und |
|---|---|---|
| **Ein y3p-Server** | Eine Einladung vom Betreiber oder [deinen eigenen Server](../server.md) (auf Englisch) | Einen Gerätecode vom Betreiber |
| **S3-kompatibler Speicher** | Einen Bucket und einen Schlüssel, der nur diesen Bucket erreicht | Die Adresse, die Region, den Bucket und den Ordner sowie einen Schlüssel |
| **Google Drive** | Ein Google-Konto | Dasselbe Konto |
| **OneDrive** | Ein Microsoft-Konto | Dasselbe Konto |

Schreib dir bei S3 diese Einstellungen jetzt auf und bewahre sie entfernt von deinen Geräten auf.

Wer diesen Ort betreibt, kann deinen Tresor nicht lesen. Er sieht aber, wann und von wo du synchronisierst, wie viele Geräte du hast und wie groß die Dateien sind.

**Mit der Web-App** sieh dir zuerst an, [was dort anders ist](./web.md#sync): S3 braucht eine CORS-Regel, und die Anmeldung bei Google oder Microsoft klappt auf einem iPhone unter Umständen nicht. Ein selbst gebautes y3p bietet Google Drive und OneDrive nur mit eigenen Client-IDs an.

## Dein erstes Gerät verbinden {#first-device}

1. Öffne **Einstellungen → Synchronisierung** und klicke auf **Synchronisierung einrichten**.
2. Wähle den Ort, klicke auf **Weiter** und gib ein, wonach gefragt wird.
3. Klicke auf **Verbinden**. Wenn Chrome fragt, ob y3p auf die Adresse zugreifen darf, erlaube es. Bei Google Drive oder OneDrive heißt die Schaltfläche **Google Drive verbinden** oder **OneDrive verbinden**: Melde dich an und lass y3p dort seine eigenen Dateien verwenden.
4. Warte auf **Verbunden**. Erst dann hat y3p den Tresor hochgeladen und noch einmal gelesen.

Jeder Tresor wird einzeln synchronisiert.

## Ein weiteres Gerät hinzufügen {#another-device}

**Auf dem ersten Gerät**

1. Klicke auf **Weiteres Gerät hinzufügen** oder später auf **Einstellungen → Synchronisierung → Gerät hinzufügen**.
2. Schicke dir den **Kopplungscode** selbst oder speichere ihn als Datei.
3. Lass das **Kopplungspasswort** auf dem Bildschirm. **Verschicke es nie**, auch nicht an dich selbst.

**Auf dem neuen Gerät**

1. Klicke auf der ersten Seite oder unter **Einstellungen → Tresore verwalten** auf **Synchronisiertem Tresor beitreten**.
2. Wähle **Mit einem anderen Gerät**. Gib den Code und das Kopplungspasswort ein und klicke auf **Weiter**.
3. Prüfe die Adresse oder das Konto, die y3p anzeigt: Mach nur weiter, wenn du sie kennst. Gib das Master-Passwort des Tresors ein und klicke auf **Beitreten**.

**Ein Code für einen y3p-Server** funktioniert nur einmal und nur 10 Minuten lang. **Ein Code für S3 läuft nicht von selbst ab**, und er enthält den Schlüssel deines Speichers: Lösche die Nachricht oder Datei, wenn du fertig bist. **Ein Code für Google Drive oder OneDrive** enthält keine Anmeldung: Das neue Gerät meldet sich bei demselben Konto an.

## Prüfen, ob es funktioniert {#check}

y3p synchronisiert, solange der Tresor entsperrt und y3p sichtbar ist, nicht in einem Tab im Hintergrund. Warte, bis in der Zeile unter dem Namen des Tresors steht, wann er synchronisiert wurde, zum Beispiel „Vor 5 Minuten synchronisiert“. Wenn diese Zeile eine Schaltfläche ist, klicke sie an: y3p braucht dich.

**Einstellungen → Synchronisierung** sagt, wann der Tresor zuletzt synchronisiert wurde, und falls es gerade nicht klappt, warum. Bis es wieder klappt, bleiben deine Änderungen auf diesem Gerät.

**Nach einem neuen Master-Passwort oder Kit** fragen deine anderen Geräte nach dem neuen. Bis du es auf einem Gerät eingibst, öffnet dort noch das alte den Tresor.

**Wenn zwei Geräte denselben Namen haben,** benenne eines unter **Einstellungen → Synchronisierung** um. Das passiert auch, nachdem du einen Computer oder sein Browserprofil kopiert hast. Wenn du nichts kopiert und kein Gerät hinzugefügt hast, hat vielleicht jemand anderes deinen Tresor: [Entferne das fremde Gerät](#remove-a-device).

**Ein neues Passwort, Kit oder Gerät, das nicht von dir ist?** Vielleicht hat jemand anderes eines deiner Geräte. [Entferne jedes](#remove-a-device), das du nicht kennst oder nicht mehr hast, lege sofort ein anderes Master-Passwort fest und lies, [was sonst noch zu tun ist](./backup.md#someone-may-have-it).

## Kein Gerät mehr übrig? {#no-device-left}

Du brauchst das **neueste Wiederherstellungs-Kit** des Tresors. Ein normales Kit öffnet ihn allein. **Ein strenges Kit braucht zusätzlich das aktuelle Master-Passwort**, dafür funktioniert auch ein älteres strenges Kit. Das Passwort ohne Kit reicht nicht.

1. Halte bereit, was die [Tabelle oben](#where) für deinen Speicher nennt. Bei einem y3p-Server bitte den Betreiber um den [Gerätecode](../server.md#commands) (auf Englisch), wenn du bei Schritt 3 bist: Er funktioniert nur einmal und nur 10 Minuten lang.
2. [Installiere y3p](./start.md) auf einem neuen Gerät. Klicke auf der ersten Seite auf **Synchronisiertem Tresor beitreten**.
3. Wähle **Mit dem Wiederherstellungs-Kit** und klicke auf **Weiter**. Wähle, wo der Tresor liegt, gib ein, wonach y3p fragt, oder melde dich an, und klicke noch einmal auf **Weiter**.
4. Gib den **Kit-Code** ein und klicke auf **Beitreten**. Bei einem strengen Kit fragt y3p dann auch nach dem Master-Passwort.
5. Wenn du das Master-Passwort vergessen hast, sperre den Tresor und klicke auf dem Sperrbildschirm auf **Wiederherstellungs-Kit-Code verwenden**. Nach einem normalen Kit fragt y3p nach einem neuen Passwort.
6. [Entferne das verlorene Gerät](#remove-a-device).

Du kannst auch [ein Backup wiederherstellen](./backup.md#restore), mit dem Kit aus seiner Zeit.

## Ein verlorenes oder gestohlenes Gerät entfernen {#remove-a-device}

::: warning Entfernen löscht nicht, was auf dem Gerät ist
Wer das Gerät hat, kann unbegrenzt versuchen, dein Master-Passwort zu erraten. Ändere deine wichtigen Passwörter auf ihren Websites und richte dort die Zwei-Faktor-Codes neu ein.
:::

1. Öffne auf einem anderen Gerät **Einstellungen → Synchronisierung → Geräte**. Klicke neben dem verlorenen auf **Entfernen**.
2. Wähle **Es ist verloren oder gestohlen** und klicke auf **Entfernen**.
3. Beende seinen Zugang zu deinem Speicher, wie unten beschrieben. Bis dahin kann es die Dateien dort noch ändern oder löschen, und wer den Tresor darauf öffnet, kann lesen, was neu ist.
4. Wenn jemand dein Master-Passwort kennen könnte oder der Tresor auf dem Gerät offen war, [kopiere alles in einen neuen Tresor](./backup.md#someone-may-have-it).

| Ort | Was zu tun ist |
|---|---|
| **Ein y3p-Server** | Nichts weiter: Sein Zugang ist beendet. Wenn ein Dieb schneller war und deine Geräte entfernt hat, kann der Betreiber [jeden Zugang beenden](../server.md#commands) (auf Englisch). Dann [verbindest du jedes deiner Geräte neu](../server.md#connect-a-device-again) (auf Englisch), mit deinem Kit. |
| **S3-kompatibler Speicher** | Erstelle dort einen neuen Schlüssel und [gib ihn y3p](#another-storage-or-a-new-key). Lösche den alten Schlüssel sofort. |
| **Google Drive, OneDrive** | Melde das Gerät in deinem Konto bei [Google](https://myaccount.google.com/device-activity) oder [Microsoft](https://account.microsoft.com/devices) ab und ändere dort das Passwort. Oder [zieh mit dem Tresor um](#another-storage-or-a-new-key), auf einen y3p-Server oder S3. |

## Google Drive und OneDrive {#google-drive-and-onedrive}

y3p legt den Ordner **y3p** in Google Drive oder **Apps/y3p** in OneDrive an. Es kann deine anderen Dateien nicht sehen. Benenne den Ordner und das, was darin ist, nicht um und verschiebe sie nicht.

**Wenn y3p dich bittet, dich erneut anzumelden,** klicke auf **Anmelden**. Das kann passieren, nachdem du dich dort in diesem Browser abgemeldet hast. In der Web-App solltest du etwa einmal pro Stunde damit rechnen.

**Wenn der Ordner dort im Papierkorb ist,** sagt y3p **Der Tresor ist nicht mehr dort**. Deine Einträge sind noch auf diesem Gerät. Exportiere ein Backup, stelle den Ordner wieder her und klicke dann auf **Erneut versuchen**.

**Nach einem neuen Master-Passwort** können Google und Microsoft frühere Versionen der Dateien noch eine Weile behalten. Diese lassen sich mit dem alten Passwort öffnen. Wenn jemand es kennt und in dieses Konto kommt, ändere auch deine wichtigen Passwörter auf ihren Websites.

## Ein anderer Speicher oder ein neuer Schlüssel {#another-storage-or-a-new-key}

Öffne auf einem Gerät **Einstellungen → Synchronisierung → Umziehen oder Zugang ändern** und wähle:

- **Ein anderer Speicher oder Server:** y3p liest den alten Ort noch einmal und verschiebt alles. Wähle in S3 einen Ordner ohne Dateien dieses Tresors. Wenn es den alten Ort endgültig nicht mehr gibt, [beende hier die Synchronisierung](#stop) und richte sie am neuen ein.
- **Ein anderer Schlüssel für denselben Speicher** (S3): Erstelle zuerst den neuen Schlüssel. Lösche den alten, wenn alle deine Geräte den neuen haben, oder sofort, wenn jemand anderes den alten haben könnte.
- **Derselbe Server hat eine andere Adresse:** Mach das auf jedem Gerät.

Hol nach einem Umzug oder einem neuen Schlüssel deine anderen Geräte nach:

1. Wähle auf dem ersten Gerät unter **Umziehen oder Zugang ändern** die Option **Einem anderen Gerät einen Aktualisierungscode geben**. Ein y3p-Server braucht einen Code für jedes Gerät.
2. Wähle auf dem anderen Gerät an derselben Stelle **Ich habe einen Aktualisierungscode**. Lies das Passwort des Codes vom ersten Bildschirm ab, und **verschicke es nie**.
3. Lösche bei S3 die Nachricht mit dem Code: Sie enthält den Schlüssel deines Speichers.

Bis ein Gerät nachgezogen ist, bleibt alles, was du darauf speicherst, nur auf diesem Gerät und kommt später nach. Wenn eines gestohlen wurde, bevor es umgezogen ist, [entferne es](#remove-a-device) und beende auch seinen Zugang zum alten Ort. Wenn alle Geräte umgezogen sind, bietet y3p **Alte Dateien löschen** an.

## Synchronisierung beenden {#stop}

Öffne **Einstellungen → Synchronisierung → Synchronisierung beenden**. Jedes Gerät behält den Tresor, den es hat.

- **Nur auf diesem Gerät:** Deine anderen Geräte machen weiter.
- **Auf allen Geräten** (y3p-Server): Niemand kommt mehr hinein, aber die verschlüsselten Dateien bleiben dort.
- **Auf allen Geräten, und die Dateien löschen:** Exportiere zuerst ein Backup. Bei S3, Google Drive oder OneDrive beendest du die Synchronisierung zuerst auf deinen anderen Geräten, sonst laden sie den Tresor vielleicht wieder hoch. In Google Drive und OneDrive landen die Dateien im Papierkorb.

Wenn kein Gerät Google Drive oder OneDrive mehr nutzt, widerrufe bei [Google](https://myaccount.google.com/connections) oder [Microsoft](https://account.live.com/consent/Manage), was du erlaubt hast. Mach das zuletzt: Es beendet die Synchronisierung auf allen deinen Geräten.
