# Die Web-App

[web.y3p.app](https://web.y3p.app) funktioniert in Chrome 157, Firefox 151, Safari 26 oder neuer, auch offline. Sie lässt sich mit der [Erweiterung](./start.md#choose-an-app) synchronisieren. Nur die Erweiterung kann Websites ausfüllen oder dich dort mit [Passkeys](./passkeys.md) anmelden, und dort ist es weniger wahrscheinlich, dass dein Browser einen Tresor löscht. [Wer kann die App ändern?](../security.md#who-can-change-the-app) erklärt, was sonst noch anders ist.

## y3p installieren {#install}

::: warning Installiere sie auf einem iPhone oder iPad oder in Safari auf einem Mac, bevor du einen Tresor erstellst
Im Browser kann dein Tresor nach 7 Tagen ohne Besuch gelöscht werden. Für die installierte App gilt diese Grenze nicht, aber sie startet leer.
:::

Öffne [web.y3p.app](https://web.y3p.app) und dann:

| Wo | Wie |
|---|---|
| **iPhone oder iPad** | Wähle **Teilen → Zum Home-Bildschirm** |
| **Safari auf einem Mac** | Wähle **Ablage → Zum Dock hinzufügen** |
| **Andere Browser** | Klicke auf der ersten Seite auf **Als PWA installieren**, oder suche im Menü des Browsers nach „Installieren“ oder „Zum Startbildschirm hinzufügen“ |

Öffne y3p nun über sein neues Symbol und [erstelle deinen ersten Tresor](./start.md#first-run). Wenn du schon einen hast, [stelle ein Backup wieder her](./backup.md#restore) oder tritt einem synchronisierten Tresor bei, [mit einem anderen Gerät](./sync.md#another-device) oder [ohne eines](./sync.md#no-device-left).

Wenn dein Browser sie nicht installieren kann, funktioniert y3p auch in einem Tab. Dann ist ein Backup umso wichtiger.

## Deinen Tresor behalten {#keep-your-vault}

Dein Browser kann alles löschen, was eine Website speichert, etwa wenn der Speicherplatz knapp wird oder du deine Browserdaten löschst. Dein Master-Passwort allein bringt einen Tresor nicht zurück.

Deshalb zeigt y3p **Dieser Browser kann diesen Tresor löschen**, bis eines davon zutrifft:

- Du hast dein Wiederherstellungs-Kit gesichert, und y3p hat dein [Backup](./backup.md#export) geprüft. In Firefox und Safari wählst du die heruntergeladene Datei noch einmal aus, damit y3p sie prüfen kann.
- Du [synchronisierst](./sync.md), und y3p hat geprüft, dass dein gesichertes Kit die synchronisierte Kopie öffnet, oder auch ein anderes Gerät hat den Tresor.

**Ist dein Tresor weg?** Wähle auf der ersten Seite [**Backup wiederherstellen**](./backup.md#restore). Wenn du ihn synchronisiert hast, wähle **Synchronisiertem Tresor beitreten**, [mit einem anderen Gerät](./sync.md#another-device) oder [ohne eines](./sync.md#no-device-left).

## Während du arbeitest {#while-you-work}

- Entsperre jeden Tab einzeln.
- Ein Tab wird gesperrt, wenn du ihn neu lädst.
- y3p kann die Zwischenablage nur leeren, solange der Tab offen ist, aus dem du kopiert hast, und oft erst dann, wenn du zu ihm zurückkehrst.
- Wenn eine neue Version bereit ist, speichert **Aktualisieren** offene Formulare als Entwürfe und sperrt deine Tresore.

## Synchronisierung {#sync}

Die [Synchronisierung](./sync.md) funktioniert wie in der Erweiterung, mit diesen Unterschieden:

- **Ein y3p-Server** erlaubt die Web-App standardmäßig. Wenn du `--origins` geändert hast, nimm `https://web.y3p.app` mit auf.
- **Google Drive und OneDrive** bitten dich etwa einmal pro Stunde, dich erneut anzumelden, jeweils in einem eigenen Fenster. Bis du dich anmeldest, bleiben Änderungen auf diesem Gerät. Auf einem iPhone klappt die Anmeldung aus der Home-Bildschirm-App unter Umständen nicht. Ein y3p-Server oder S3 funktioniert dort ohne dieses Fenster.
- **S3-kompatibler Speicher** braucht diese CORS-Regel für den Bucket. Du brauchst weiterhin deinen Schlüssel.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
