# Wovor es nicht schützt

## Auf deinem Gerät {#on-your-device}

- **Ein Computer mit Schadsoftware.** Sie kann lesen, was du tippst, kopierst und siehst, und den Tresor, solange er offen ist.
- **Jemand an deinem Computer, während ein Tresor offen ist.** Diese Person kann alles sehen, außer den Geheimnissen hinter einer [Zusatzsperre](./extra-lock.md). Vor einem neuen Passwort oder Kit, einem weiteren Gerät und Änderungen am Sync fragt y3p nach dem Master-Passwort. Das hält jemanden mit wenig Zeit auf, aber niemanden, der den Schlüssel aus dem Speicher des Browsers liest. Sperre den Tresor oder den Computer, bevor du gehst.
- **Jemand, der dein Gerät entsperren kann,** wenn du [mit Biometrie oder einem Passkey entsperrst](./start.md#passkey). Wer die PIN kennt oder einen Fingerabdruck oder ein Gesicht darauf gespeichert hat, kann den Tresor ebenfalls öffnen.
- **Die Zwischenablage.** Andere Programme können sie lesen. y3p kann sie nicht mehr leeren, nachdem du Chrome oder den Tab der Web-App geschlossen hast, aus dem du kopiert hast. Die Web-App leert sie oft erst, wenn du zu ihrem Tab zurückkehrst. Auch der Zwischenablageverlauf von Windows kann eine Kopie behalten.
- **Ein Browser, der deinen Tresor löscht.** Er kann alles löschen, was die [Web-App](./web.md#keep-your-vault) speichert. Bewahre ein [Backup und sein Kit](./backup.md) entfernt von diesem Gerät auf.

## Wenn du dich anmeldest {#signing-in}

- **Eine gefälschte Website.** Die Erweiterung füllt dort nichts aus, außer du erlaubst es selbst. Sie kann dich nicht daran hindern, ein Passwort oder einen Code hineinzukopieren.
- **Ein gefälschtes y3p.** Eine Website kann ein Feld zeichnen, das wie y3p aussieht. y3p fragt nie in einer Webseite nach deinem Master-Passwort, sondern nur in seinem eigenen Fenster, Popup und seiner Vollansicht.
- **Passkeys, die sich kopieren lassen.** Ein [Passkey in deinem Tresor](./passkeys.md) liegt auf jedem Gerät, das ihn synchronisiert, und in deinen Backups. Wer den Tresor öffnet, kann sich damit anmelden. Manche Banken lehnen solche Passkeys ab. Einer auf einem Sicherheitsschlüssel lässt sich nicht kopieren.
- **Websites, die y3p bemerken.** Passkeys sagen, dass sie von y3p stammen, und eine Website, auf der y3p aktiv ist, kann das bemerken. Indem sie nach einem Passkey fragt, kann sie auch herausfinden, ob du hier vielleicht einen für sie hast.
- **Ein Tresor für beides.** Wenn Passwörter und Codes im selben Tresor sind, hat jeder, der ihn öffnet, beides. Das gilt auch für Passkeys, die oft keinen Code brauchen. [Zwei Tresore](./start.md#first-run) mit verschiedenen Master-Passwörtern sind sicherer.

## Wenn etwas verloren geht oder gestohlen wird {#lost-or-stolen}

- **Ein einfaches Master-Passwort.** Wer dein Gerät oder eine Kopie seiner Festplatte hat, kann unbegrenzt raten. Das gilt auch für jemanden mit einem strengen Kit und einem Backup oder einer Datei aus deinem Speicher. Nimm ein [langes](../security.md#master-password).
- **Ein normales Kit und ein Backup in denselben Händen.** Zusammen öffnen sie den Tresor, ohne Passwort. Dasselbe gilt für das Kit und eine Datei aus deinem Speicher. [Bewahre sie an verschiedenen Orten auf](./backup.md#save-your-kit).
- **Ein gestohlenes Gerät, das synchronisiert.** Es hat den ganzen Tresor, hinter deinem Master-Passwort. Wer den Tresor öffnet, kann auch ändern oder löschen, was in deinem Speicher ist. In Google Drive und OneDrive kann diese Person die Dateien löschen, ohne den Tresor zu öffnen, wenn der Browser dort angemeldet ist. [Was nach einem Diebstahl zu tun ist](./sync.md#remove-a-device).
- **Kopien, die jemand schon hat.** Ein neues Master-Passwort, ein neues Kit oder das Entfernen eines Geräts ändert sie nicht. Das alte Passwort oder Kit öffnet sie weiterhin. [Was dann zu tun ist](./backup.md#someone-may-have-it).
- **Wenn du alles verlierst.** Niemand kann dein Master-Passwort zurücksetzen. Wenn alle deine Geräte weg sind, brauchst du dein Kit und ein [Backup](./backup.md#restore) oder deine [synchronisierten Dateien](./sync.md#no-device-left). Ein strenges Kit braucht zusätzlich das Passwort.
