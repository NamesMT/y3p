# So schützt es dich

Dein Gerät verschlüsselt deine Einträge, bevor es sie speichert oder synchronisiert. y3p sendet uns nie deinen Tresor, dein Master-Passwort oder dein Kit.

[Wovor es nicht schützt](./guide/limits.md) · [Ein Problem vertraulich melden](../../../SECURITY.md) (auf Englisch)

## Wer kann was sehen? {#who-can-see-what}

| Jemand hat | Was er tun kann |
|---|---|
| **Eine Datei aus deinem Speicher** | Deine Einträge nicht lesen und dein Passwort nicht erraten: Ihm fehlt der [geheime Schlüssel](#master-password). |
| **Dein Gerät oder eine Kopie seiner Festplatte** | Deine Einträge nicht lesen, solange der Tresor gesperrt ist. Aber er kann unbegrenzt versuchen, dein Passwort zu erraten. |
| **Deinen Tresor, während er offen ist** | Alles lesen und ändern. Nur Geheimnisse hinter einer [Zusatzsperre](./guide/extra-lock.md) kann er nicht lesen, aber ersetzen oder löschen. |
| **Ein normales Kit und ein Backup oder eine Datei aus deinem Speicher** | Alles lesen, ohne dein Passwort. |
| **Ein strenges Kit und ein Backup oder eine Datei aus deinem Speicher** | Deine Einträge nicht lesen ohne das Passwort aus der Zeit dieser Datei. Aber er kann unbegrenzt versuchen, es zu erraten. |

**Wer deinen Speicher betreibt,** sieht außerdem deine Internetadresse (IP), wann du synchronisierst, wie viele Geräte du hast und wie groß die Dateien sind. Er kann Dateien löschen, neue zurückhalten oder alte herausgeben. y3p sagt dir, wenn eine Datei fehlt oder älter ist als eine, die deine Geräte kennen. Es kann dir nichts über eine neuere sagen, die sie noch nicht kennen. Jedes Gerät hat den ganzen Tresor.

Die [Datenschutzerklärung](./privacy.md) (auf Englisch) führt alles auf, was gespeichert und gesendet wird.

## Wer kann die App ändern? {#who-can-change-the-app}

- **Die Erweiterung aus einem Ordner:** wer dir die Dateien gegeben hat und wer sie auf deinem Computer ändern kann.
- **Eine Erweiterung aus dem Chrome Web Store:** wer sie dort veröffentlicht. Chrome prüft ihre Signatur.
- **[Die Web-App](./guide/web.md):** wer ihren Host kontrolliert, bei jedem Update der App. Eine veränderte Kopie könnte dein Passwort lesen. Die App lädt keine Skripte von anderen Websites.

Du kannst [die Dateien der Web-App prüfen](../../web/README.md#check-a-deployment) (auf Englisch), anhand der Prüfsummen, die bei jeder Bereitstellung veröffentlicht werden. GitHub bewahrt sie 90 Tage lang auf.

## Dein Master-Passwort und dein geheimer Schlüssel {#master-password}

**Argon2id** macht aus deinem Master-Passwort einen Schlüssel. Jeder Rateversuch braucht 64 MiB Speicher.

Jeder Tresor hat außerdem einen zufälligen **geheimen Schlüssel**, und das Passwort öffnet nichts ohne ihn. Er liegt auf deinen Geräten, in einem **strengen** Kit und in Kopplungscodes, aber nie in den Dateien deines Speichers.

**Eine Kopie der Festplatte deines Geräts kann sowohl den verschlüsselten Tresor als auch seinen geheimen Schlüssel enthalten.** Dann schützt ihn nur dein Master-Passwort; nimm also ein langes, etwa 5 zufällige Wörter.

Ein **normales** Kit hat stattdessen einen zufälligen Code, der den Tresor ohne das Passwort öffnet. [Bewahre es entfernt von deinem Backup auf](./guide/backup.md#save-your-kit).

## Deine Einträge {#entries}

Sie werden mit **XChaCha20-Poly1305** verschlüsselt, mit einem neuen Schlüssel für jede Datei. Wenn jemand ohne den Schlüssel des Tresors eine Datei ändert, bemerkt y3p das und lehnt sie ab.

[Der Anfang jeder Datei](../../../spec/format.md#3-file-layout) (auf Englisch) ist nicht verschlüsselt. Er enthält zufällige IDs, wie oft das Gerät gespeichert hat, ob es ein normales Kit gibt und ungefähr, wann das Passwort oder Kit zuletzt geändert wurde. Dateien wachsen in Schritten von 32 KiB, sodass ihre Größe nur grob verrät, wie viel darin ist.

## Wenn zwei Geräte sich widersprechen {#two-devices}

Jedes Gerät schreibt nur seine eigene Datei und liest die der anderen. Wenn zwei Geräte dasselbe Passwort, denselben Code, dasselbe Token oder dieselbe Notiz ändern, behält y3p beide Versionen und zeigt sie dir. Wenn sie denselben Namen, dasselbe Konto oder dieselbe Website ändern, bleibt nur die spätere Änderung.

Ein Gerät, das du entfernst, kann nicht von selbst zurückkommen, und was es später speichert, übernimmt y3p nur, wenn du das ausdrücklich willst. Das Gerät behält, was es schon hat: Ändere nach einem Diebstahl also auch deine wichtigen Passwörter auf ihren Websites und richte dort die Zwei-Faktor-Codes neu ein. [Alle Schritte](./guide/sync.md#remove-a-device).

## Websites, QR-Codes und Importe {#websites}

Die Erweiterung [füllt](./guide/fill.md) nur aus, wenn du es verlangst, nur auf Websites, die du für diesen Eintrag dauerhaft oder einmal erlaubt hast, und nie in ein Feld, das eine Seite von einer anderen Website anzeigt.

Sie meldet dich nur dann mit einem [Passkey](./guide/passkeys.md) an, wenn du in y3p auf eine Schaltfläche klickst, und nur auf der ursprünglichen Website oder einer von ihr ausdrücklich zugelassenen [weiteren Website](./guide/passkeys.md#related-origins). Der Browser nennt die anfragende Website, nicht die Seite selbst. Die Website bekommt eine Signatur, nie den privaten Schlüssel.

QR-Codes und Dateien anderer Apps werden getrennt vom Rest gelesen, ohne Zugriff auf das Netzwerk. Dieser Teil bekommt nie dein Master-Passwort oder einen offenen Tresor, und er sieht dein Kit nur, wenn du es scannst oder ein Bild davon öffnest.

## Wie es geprüft wird {#checked}

- Tausende automatisierte Tests, auch in echten Browsern.
- Zufällige und beschädigte Daten werden auf das losgelassen, was Tresore, Codes, Bilder und Dateien anderer Apps liest.
- Viele simulierte Geräte ändern einen Tresor zufällig über ein schlechtes Netzwerk. Kein gespeicherter Wert darf verloren gehen.
- [Ein zweites Programm](../../../tools/second-reader/README.md) (auf Englisch), das nur nach dem [öffentlichen Format](../../../spec/README.md) (auf Englisch) geschrieben wurde, muss dieselben Bytes lesen und schreiben. Für dein eigenes Programm gibt es [Testdateien](../../../vectors/README.md) (auf Englisch).
- KI-Modelle mehrerer Anbieter prüfen den Code, getrennt voneinander.

**Was noch fehlt:** eine Prüfung durch unabhängige Sicherheitsexperten. [Du kannst helfen](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it) (auf Englisch).

Das Format ist öffentlich, sodass deine Daten nicht von dieser App abhängen. Bis zur ersten Veröffentlichung kann es sich noch ändern. Danach öffnet jedes neuere y3p auch ältere Tresore.
