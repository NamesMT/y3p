# Synchronisation

Vos appareils partagent un coffre par un endroit que vous choisissez. Chacun a le coffre entier.

**Appareil perdu ?** [Retirez-le](#remove-a-device). **Plus aucun appareil ?** [Récupérez votre coffre](#no-device-left).

::: warning La synchronisation n’est pas une sauvegarde
Ce que vous supprimez va partout, et un stockage peut perdre des fichiers. Gardez aussi un [kit de récupération et un fichier de sauvegarde](./backup.md).
:::

## Choisir où synchroniser {#where}

| Endroit | Ce qu’il vous faut | Si vous perdez tous vos appareils, il vous faut votre kit et |
|---|---|---|
| **Un serveur y3p** | Une invitation de la personne qui le gère, ou [votre propre serveur](../server.md) (en anglais) | Un code d’appareil fourni par cette personne |
| **Stockage compatible S3** | Un bucket, et une clé qui n’a accès qu’à ce bucket | Son adresse, sa région, son bucket et son dossier, et une clé |
| **Google Drive** | Un compte Google | Le même compte |
| **OneDrive** | Un compte Microsoft | Le même compte |

Pour S3, notez ces paramètres maintenant et gardez-les loin de vos appareils.

Quiconque gère cet endroit ne peut pas lire votre coffre. Il peut voir quand et d’où vous synchronisez, combien d’appareils vous avez, et la taille des fichiers.

**Avec l’application web,** regardez d’abord [ce qui y change](./web.md#sync) : S3 nécessite une règle CORS, et la connexion à Google ou Microsoft peut échouer sur un iPhone. Un y3p que vous avez compilé vous-même ne propose Google Drive et OneDrive qu’avec vos propres ID client.

## Connecter votre premier appareil {#first-device}

1. Ouvrez **Paramètres → Synchronisation** et cliquez sur **Configurer la synchronisation**.
2. Choisissez l’endroit, cliquez sur **Continuer** et remplissez ce qui est demandé.
3. Cliquez sur **Connecter**. Si Chrome demande si y3p peut accéder à cette adresse, autorisez-le. Pour Google Drive ou OneDrive, le bouton est **Connecter Google Drive** ou **Connecter OneDrive** : connectez-vous, et laissez y3p y utiliser ses propres fichiers.
4. Attendez **Connecté**. Ce n’est qu’à ce moment que y3p a envoyé le coffre et l’a relu.

Chaque coffre est synchronisé séparément.

## Ajouter un autre appareil {#another-device}

**Sur le premier appareil**

1. Cliquez sur **Ajouter un autre appareil**, ou plus tard sur **Paramètres → Synchronisation → Ajouter un appareil**.
2. Envoyez-vous le **Code d’association**, ou enregistrez-le dans un fichier.
3. Laissez le **mot de passe d’association** à l’écran. **Ne l’envoyez jamais**, pas même à vous-même.

**Sur le nouvel appareil**

1. Cliquez sur **Rejoindre un coffre synchronisé** sur la première page, ou dans **Paramètres → Gérer les coffres**.
2. Choisissez **Avec un autre appareil**. Saisissez le code et le mot de passe d’association, et cliquez sur **Continuer**.
3. Vérifiez l’adresse ou le compte que y3p affiche : ne continuez que si vous les connaissez. Saisissez le mot de passe maître du coffre et cliquez sur **Rejoindre**.

**Un code d’un serveur y3p** fonctionne une seule fois, pendant 10 minutes. **Un code pour S3 n’expire pas tout seul**, et il contient la clé de votre stockage : supprimez le message ou le fichier quand vous avez terminé. **Un code pour Google Drive ou OneDrive** ne contient aucun identifiant de connexion : le nouvel appareil se connecte au même compte.

## Vérifier que cela fonctionne {#check}

y3p synchronise tant que le coffre est déverrouillé et que y3p est visible, pas dans un onglet en arrière-plan. Attendez que la ligne sous le nom du coffre commence par **Synchronisé**. Si cette ligne est un bouton, cliquez dessus : y3p a besoin de vous.

**Paramètres → Synchronisation** indique quand le coffre a été synchronisé pour la dernière fois et, si cela ne fonctionne pas en ce moment, pourquoi. Tant que cela ne fonctionne pas de nouveau, vos modifications restent sur cet appareil.

**Après un nouveau mot de passe maître ou kit,** vos autres appareils demandent le nouveau. Tant que vous ne l’y avez pas saisi, l’ancien ouvre toujours le coffre sur l’appareil en question.

**Si deux appareils ont le même nom,** renommez-en un dans **Paramètres → Synchronisation**. Cela arrive aussi après la copie d’un ordinateur ou de son profil de navigateur. Si vous n’avez rien copié et n’avez ajouté aucun appareil, quelqu’un d’autre a peut-être votre coffre : [retirez cet appareil](#remove-a-device).

**Un nouveau mot de passe, kit ou appareil qui ne vient pas de vous ?** Quelqu’un d’autre a peut-être l’un de vos appareils. [Retirez chacun](#remove-a-device) de ceux que vous ne connaissez pas ou n’avez plus, définissez aussitôt un autre mot de passe maître, et lisez [ce qu’il faut faire d’autre](./backup.md#someone-may-have-it).

## Plus aucun appareil ? {#no-device-left}

Il vous faut le **kit de récupération le plus récent** du coffre. Un kit normal l’ouvre seul. **Un kit strict a aussi besoin du mot de passe maître actuel**, mais un kit strict plus ancien fonctionne aussi. Le mot de passe sans kit ne suffit pas.

1. Préparez ce que le [tableau ci-dessus](#where) indique pour votre stockage. Pour un serveur y3p, demandez à la personne qui le gère le [code d’appareil](../server.md#commands) (en anglais) quand vous en êtes à l’étape 3 : il fonctionne une seule fois, pendant 10 minutes.
2. [Installez y3p](./start.md) sur un nouvel appareil. Sur la première page, cliquez sur **Rejoindre un coffre synchronisé**.
3. Choisissez **Avec le kit de récupération** et cliquez sur **Continuer**. Choisissez où se trouve le coffre, remplissez ce que y3p demande ou connectez-vous, et cliquez à nouveau sur **Continuer**.
4. Saisissez le **Code du kit** et cliquez sur **Rejoindre**. Avec un kit strict, y3p demande ensuite aussi le mot de passe maître.
5. Si vous avez oublié le mot de passe maître, verrouillez le coffre et cliquez sur **Utiliser le code du kit de récupération** sur l’écran de verrouillage. Avec un kit normal, y3p demande ensuite un nouveau mot de passe.
6. [Retirez l’appareil perdu](#remove-a-device).

Vous pouvez aussi [restaurer une sauvegarde](./backup.md#restore), avec le kit de son époque.

## Retirer un appareil perdu ou volé {#remove-a-device}

::: warning Le retirer ne supprime pas ce qu’il contient
Quiconque l’a peut essayer de deviner votre mot de passe maître sans limite. Changez vos mots de passe importants sur leurs sites web, et configurez-y à nouveau les codes à deux facteurs.
:::

1. Sur un autre appareil, ouvrez **Paramètres → Synchronisation → Appareils**. Cliquez sur **Retirer** à côté de celui qui est perdu.
2. Choisissez **Il est perdu ou volé** et cliquez sur **Retirer**.
3. Mettez fin à son accès à votre stockage, comme ci-dessous. D’ici là, il peut toujours modifier ou supprimer les fichiers qui s’y trouvent, et quiconque ouvre le coffre dessus peut lire ce qui est nouveau.
4. Si quelqu’un connaît peut-être votre mot de passe maître, ou si le coffre était ouvert sur l’appareil, [copiez tout dans un nouveau coffre](./backup.md#someone-may-have-it).

| Endroit | Que faire |
|---|---|
| **Un serveur y3p** | Rien de plus : son accès a pris fin. Si un voleur a d’abord retiré vos appareils, la personne qui gère le serveur peut [mettre fin à tous les accès](../server.md#commands) (en anglais). Puis [reconnectez chacun de vos appareils](../server.md#connect-a-device-again) (en anglais), avec votre kit. |
| **Stockage compatible S3** | Créez-y une nouvelle clé et [donnez-la à y3p](#another-storage-or-a-new-key). Supprimez tout de suite l’ancienne clé. |
| **Google Drive, OneDrive** | Déconnectez l’appareil dans votre compte [Google](https://myaccount.google.com/device-activity) ou [Microsoft](https://account.microsoft.com/devices) et changez-y le mot de passe. Ou [déplacez le coffre](#another-storage-or-a-new-key) vers un serveur y3p ou S3. |

## Google Drive et OneDrive {#google-drive-and-onedrive}

y3p crée le dossier **y3p** dans Google Drive, ou **Apps/y3p** dans OneDrive (où « Apps » peut porter un nom dans votre langue). Il ne peut pas voir vos autres fichiers. Ne renommez pas et ne déplacez pas le dossier, ni ce qu’il contient.

**Si y3p vous demande de vous reconnecter,** cliquez sur **Se connecter**. Cela peut arriver si vous vous êtes déconnecté de Google ou de Microsoft dans ce navigateur. Dans l’application web, attendez-vous à cela environ une fois par heure.

**Si le dossier est dans la corbeille de Google Drive ou de OneDrive,** y3p affiche **Le coffre n’est plus là**. Vos entrées sont toujours sur cet appareil. Exportez une sauvegarde, restaurez le dossier, puis cliquez sur **Réessayer**.

**Après un nouveau mot de passe maître,** Google et Microsoft peuvent garder un certain temps des versions antérieures des fichiers. Celles-ci s’ouvrent avec l’ancien mot de passe. Si quelqu’un le connaît et peut accéder à ce compte, changez aussi vos mots de passe importants sur leurs sites web.

## Un autre stockage, ou une nouvelle clé {#another-storage-or-a-new-key}

Sur un seul appareil, ouvrez **Paramètres → Synchronisation → Changer de stockage ou d’accès** et choisissez :

- **Un autre stockage ou serveur :** y3p lit l’ancien endroit une dernière fois et déplace tout. Dans S3, choisissez un dossier sans fichiers de ce coffre. Si l’ancien endroit a disparu pour de bon, [arrêtez la synchronisation](#stop) ici et configurez-la au nouvel endroit.
- **Une autre clé pour le même stockage** (S3) : créez d’abord la nouvelle clé. Supprimez l’ancienne quand tous vos appareils ont la nouvelle, ou tout de suite si quelqu’un d’autre l’a peut-être.
- **Le même serveur a une autre adresse :** faites-le sur chaque appareil.

Après un déplacement ou une nouvelle clé, vos autres appareils doivent suivre :

1. Sur le premier appareil, choisissez **Donner un code de mise à jour à un autre appareil** sous **Changer de stockage ou d’accès**. Un serveur y3p demande un code pour chaque appareil.
2. Sur l’autre appareil, choisissez **J’ai un code de mise à jour** au même endroit. Lisez le mot de passe du code sur le premier écran, et **ne l’envoyez jamais**.
3. Pour S3, supprimez le message avec le code : il contient la clé de votre stockage.

Tant qu’un appareil n’a pas suivi, ce que vous y enregistrez reste dessus, et sera synchronisé plus tard. Si l’un d’eux a été volé avant d’avoir suivi, [retirez-le](#remove-a-device), et mettez aussi fin à son accès à l’ancien endroit. Quand tous les appareils ont suivi, y3p propose **Supprimer les anciens fichiers**.

## Arrêter la synchronisation {#stop}

Ouvrez **Paramètres → Synchronisation → Arrêter la synchronisation**. Chaque appareil garde le coffre qu’il a.

- **Uniquement sur cet appareil :** vos autres appareils continuent.
- **Sur tous les appareils** (serveur y3p) : plus personne n’y a accès, mais les fichiers chiffrés restent sur le serveur.
- **Sur tous les appareils, et supprimer les fichiers :** exportez d’abord une sauvegarde. Avec S3, Google Drive ou OneDrive, arrêtez d’abord la synchronisation sur vos autres appareils, ou ils risquent de renvoyer le coffre. Dans Google Drive et OneDrive, les fichiers vont à la corbeille.

Si aucun appareil n’utilise plus Google Drive ou OneDrive, retirez l’autorisation que vous avez donnée, chez [Google](https://myaccount.google.com/connections) ou [Microsoft](https://account.live.com/consent/Manage). Faites-le en dernier : cela met fin à la synchronisation sur tous vos appareils.
