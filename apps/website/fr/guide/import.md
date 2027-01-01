# Importation et exportation

## Importer d’une autre application {#apps}

Ouvrez **Paramètres → Importation et exportation → Importer d’une autre application**.

- **Sur un téléphone,** appuyez sur l’engrenage en haut, et choisissez **Importation et exportation** dans la liste.
- **Sur un écran large,** vous pouvez aussi cliquer sur **Importer** à côté du champ de recherche.
- **Dans le pop-up de l’extension,** cliquez d’abord sur **Ouvrir la page complète**.

Vous voyez une liste avant que quoi que ce soit ne soit enregistré. Elle indique ce que y3p ne peut pas reprendre, comme les codes qui comptent les utilisations (HOTP) et ceux de Steam. Gardez l’autre application pour ceux-là.

### Google Authenticator {#google-authenticator}

1. Sur le téléphone, ouvrez son menu, **Transférer des comptes**, **Exporter des comptes**. Choisissez au plus 3 comptes à la fois : les codes QR sont alors plus faciles à lire.
2. Dans y3p, choisissez **Google Authenticator**, puis **Démarrer la caméra**, et autorisez la caméra.
3. Tenez le téléphone devant la caméra, à une distance de 15 à 25 cm. S’il y a plusieurs codes QR, montrez-les l’un après l’autre.

**y3p est sur le même téléphone ?** Faites une capture d’écran de chaque code QR, si le téléphone vous y autorise, et appuyez sur **Ouvrir ou coller une image**. Ou importez sur un ordinateur et [synchronisez](./sync.md).

### 2FAS {#2fas}

1. Sur le téléphone, ouvrez **Paramètres**, **Sauvegarde 2FAS**, et exportez un fichier, de préférence avec un mot de passe. Transférez-le sur l’appareil avec y3p.
2. Dans y3p, choisissez **2FAS**, puis **Ouvrir le fichier**. S’il a un mot de passe, saisissez-le et cliquez sur **Ouvrir**.

### authenticator.cc {#authenticator-cc}

1. Dans cette extension, ouvrez **Paramètres**, **Sauvegarde**, et téléchargez un fichier. Si vous y avez défini un mot de passe, prenez le fichier avec le mot de passe.
2. Dans y3p, choisissez **authenticator.cc**, puis **Ouvrir le fichier**.

Un téléchargement sans mot de passe est en général un fichier texte, qui ne peut pas contenir de clés hexadécimales. Si y3p indique que ces entrées sont laissées de côté, définissez un mot de passe dans cette extension et prenez le fichier avec le mot de passe.

### Bitwarden {#bitwarden}

1. Dans l’application web de Bitwarden, ouvrez **Paramètres**, **Export**. L’extension et l’application de bureau peuvent exporter aussi.
2. Choisissez le format **.json (Encrypted)** et le type **Protégé par mot de passe**, et saisissez un nouveau mot de passe pour le fichier.
3. Dans y3p, choisissez **Bitwarden**, puis **Ouvrir le fichier**. Saisissez le mot de passe du fichier et cliquez sur **Ouvrir**.

**Restreint à ce compte** n’est pas le bon type : seul votre compte Bitwarden peut ouvrir un tel fichier. y3p lit aussi **.json** et **.csv**, mais ceux-ci ne sont pas chiffrés : supprimez-les rapidement. Des deux, **.json** est préférable : le fichier CSV ne contient que les identifiants et les notes, sans les clés d’accès, les mots de passe antérieurs ni les règles des sites web. y3p ne peut pas ouvrir **.zip**.

JSON reprend les clés d’accès qui utilisent ES256 sur P-256. La première reste avec son identifiant, même s’il n’a pas de mot de passe. Chaque clé d’accès supplémentaire devient une entrée séparée. Un code à usage unique obtient aussi sa propre entrée s’il y a un mot de passe ou une clé d’accès. Les notes sont reprises aussi et, depuis JSON, les mots de passe antérieurs. Les identifiants archivés sont dans la liste, mais pas choisis au départ.

| Dans Bitwarden | Dans y3p |
|---|---|
| Site web avec la règle **Domaine de base** | Cette adresse et ses sous-domaines |
| **Hôte**, **Commence par** ou **Exact**, ou aucune règle propre | Seulement cette adresse. y3p regarde l’hôte, pas le chemin |
| **Expression régulière** ou **Jamais** | Laissé de côté |

Un site web sans règle propre suit votre réglage par défaut dans Bitwarden, qui n’est pas dans le fichier.

**Restent dans Bitwarden :** les clés d’accès que y3p ne peut pas lire, les champs personnalisés, les cartes, les identités, les notes sécurisées, les clés SSH, les fichiers joints et les codes de Steam. La liste indique chaque entrée à laquelle il manque quelque chose. Elle dit aussi s’il y avait des dossiers ou des collections. Les favoris et la demande du mot de passe maître avant d’ouvrir une entrée ne sont pas repris non plus.

**Une organisation partage des identifiants avec vous ?** Ils ne sont pas dans l’export de votre propre coffre. L’organisation a son propre export.

### Vérifier vos codes {#check-your-codes}

1. Parcourez la liste et cliquez sur **Importer**. Le bouton indique aussi le nombre de codes.
2. Cliquez sur **Exporter une sauvegarde** et [enregistrez le fichier chiffré](./backup.md#export). D’ici là, les nouveaux codes ne sont que sur cet appareil.
3. Ouvrez **Codes** et comparez-en quelques-uns avec l’autre application. Les deux doivent afficher la même chose au même moment.
4. Si rien n’a été laissé de côté, supprimez le fichier d’exportation et toutes les images des codes QR, y compris de la corbeille et d’un cloud qui les aurait copiées. Toute personne qui les a peut générer vos codes.

**Gardez l’autre application**, avec les codes qu’elle contient.

::: warning Quelque chose a été laissé de côté ?
Le fichier d’exportation ou une image peut alors en être la seule copie. Gardez-le en lieu sûr, et ne le supprimez que lorsque vous n’en avez plus besoin.
:::

## Mots de passe depuis un fichier CSV {#csv}

**Un fichier CSV n’est pas chiffré.** Quiconque l’a peut lire vos mots de passe. Ne l’enregistrez pas dans un dossier synchronisé ou partagé.

1. Dans l’autre navigateur ou application, exportez les mots de passe en CSV. Dans Chrome, cela se trouve à `chrome://password-manager/settings`.
2. Dans y3p, ouvrez [l’importation](#apps), choisissez **Mots de passe (CSV)**, puis **Ouvrir le fichier**.
3. Parcourez la liste et cliquez sur **Importer**. Le bouton indique aussi le nombre d’entrées.
4. Cliquez sur **Exporter une sauvegarde** et [enregistrez le fichier chiffré](./backup.md#export).
5. Connectez-vous à quelques sites web avec les nouveaux mots de passe.
6. Si quelque chose a été laissé de côté, copiez ce qu’il vous faut depuis le fichier CSV : il peut être la seule copie. Puis supprimez le fichier, y compris de la corbeille.

y3p lit les fichiers de Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane et Proton Pass. Pour une autre application, la première ligne doit contenir ces noms de colonnes : `password`, et un nom ou un site web. Pour Bitwarden, [son fichier JSON](#bitwarden) est préférable.

| Dans y3p | Colonne dans le fichier |
|---|---|
| Mot de passe | `password` |
| Nom | `name` ou `title` |
| Site web | `url` ou `website` |
| Compte | `username`, ou `email` si cette colonne est vide |
| Notes | `note`, `notes` ou `extra` |
| Un code, comme entrée à part | `otpauth`, `totp` ou `otpsecret`, avec un lien de configuration |

**Rien d’autre dans le fichier n’est repris**, par exemple ni les dossiers ni les cartes de crédit. La liste vous signale ces colonnes. Elle indique aussi les entrées sans mot de passe, et les sites web que y3p ne peut pas reprendre, comme ceux en `http`.

## Un fichier issu de y3p {#json}

Le fichier JSON de [**Exporter sans chiffrement**](#move-out) peut être réimporté. Ouvrez [l’importation](#apps), choisissez **y3p (JSON)**, puis **Ouvrir le fichier**. Le fichier n’est pas chiffré : supprimez-le quand vous n’en avez plus besoin.

**JSON ne conserve pas les verrous supplémentaires.** Après l’importation, [ajoutez de nouveau le verrou supplémentaire](./extra-lock.md) à chaque entrée qui en a besoin. Pour conserver les verrous, restaurez plutôt une sauvegarde chiffrée.

Les versions antérieures reviennent aussi, mais avec la date de l’importation. Ce qui était dans la corbeille figure dans la liste et n’est pas sélectionné au départ.

Le fichier n’a ni kit ni appareils. Pour récupérer un coffre entier, [restaurez une sauvegarde chiffrée](./backup.md#restore).

## Un seul code QR {#qr-code}

- **Sur un site web, avec l’extension :** ouvrez-y le pop-up et cliquez sur **Chercher un code QR sur cette page**.
- **Sur papier ou sur un autre écran :** sous **Codes**, appuyez sur le bouton plus **Ajouter un code**, puis sur **Lire un code QR** et **Utiliser la caméra**. Depuis le pop-up, cela ouvre la page complète.
- **Sur le téléphone que vous tenez :** faites une capture d’écran. Appuyez sur **Ajouter un code**, **Lire un code QR** et **Ouvrir une image**.

Puis appuyez sur **Enregistrer**. Supprimez la capture d’écran quand le code fonctionne.

## Partir vers une autre application {#move-out}

::: warning Ces fichiers ne sont pas chiffrés
Toute personne qui en obtient un peut le lire. Ne l’enregistrez pas dans un dossier synchronisé ou partagé. Aucun d’eux n’est une sauvegarde : seule [une sauvegarde chiffrée](./backup.md#export) ramène un coffre avec son kit et ses appareils.
:::

| Choix | Il contient | Il lui manque |
|---|---|---|
| **Tout, en JSON** | Mots de passe, clés d’accès, codes, codes de récupération, jetons, notes, versions antérieures et corbeille | Le kit, les appareils et les verrous supplémentaires |
| **Seulement les mots de passe, en CSV** | Mots de passe avec noms, comptes, sites web et notes | Clés d’accès, codes, codes de récupération, jetons, versions antérieures et corbeille |
| **Seulement les codes, en liens de configuration** | Un lien `otpauth://` pour chaque code, avec son nom et son compte | Tout le reste, y compris notes et sites web |

1. Ouvrez **Paramètres → Importation et exportation → Exporter sans chiffrement**.
2. Choisissez l’une des trois options, saisissez votre mot de passe maître et cliquez sur **Continuer**.
3. Lisez ce que le fichier contiendra, et cliquez sur **Enregistrer sans chiffrement**.
4. Ouvrez le fichier dans l’autre application. Dès que tout y est, supprimez le fichier, y compris de la corbeille.

**Le fichier CSV** convient à la plupart des gestionnaires de mots de passe et des navigateurs, comme Bitwarden, 1Password, Chrome et Firefox. Si l’autre application demande d’où vient le fichier, choisissez Chrome. Une entrée avec plusieurs sites web devient une entrée pour chacun.

**Les liens de configuration** sont du texte que beaucoup d’applications d’authentification savent lire. **Le fichier JSON** peut [revenir dans y3p](#json), et son [format](../../../../spec/export.md) est décrit par écrit pour d’autres programmes (en anglais).
