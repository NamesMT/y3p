# Premiers pas

## Quelle application ? {#choose-an-app}

| Application | À qui elle s’adresse |
|---|---|
| **Extension Chrome** | [Chrome 157](../../../../docs/chrome-versions.md "Chrome 150 à 156 convient aussi, avec moins de fonctions. Par exemple, y3p ne peut pas effacer tout seul du presse-papiers les mots de passe copiés.") ou une version plus récente sur un ordinateur. Elle peut [remplir les sites web](./fill.md) et vous [connecter avec des clés d’accès](./passkeys.md), et Chrome risque moins d’y supprimer votre coffre. [L’installer](#install) |
| **Application web** | Une alternative rapide pour toutes les plateformes, sur téléphone et sur ordinateur. Sur un iPhone ou un iPad, ou dans Safari sur un Mac, installez-la **avant** de créer un coffre. [Installer l’application web](./web.md#install) |

**Firefox sur un ordinateur ?** Il existe aussi une extension pour lui : [y3p dans Firefox](./firefox.md) dit où elle en est et ce qui change.

**Vous avez déjà un coffre ?** Installez d’abord l’application. Puis, sur sa première page, choisissez :

- **Restaurer une sauvegarde**, si vous avez un fichier de sauvegarde et son kit. [Comment restaurer](./backup.md#restore)
- **Rejoindre un coffre synchronisé**, si vous le synchronisez. [Avec un autre appareil](./sync.md#another-device), ou [sans autre appareil](./sync.md#no-device-left)

## L’installer depuis le Chrome Web Store {#install}

1. Ouvrez [la page de y3p dans le Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Regardez l’adresse : elle doit commencer par `https://chromewebstore.google.com/` et se terminer par `jdinbnhdmjdijmhglhphihcplkpapakl`.
2. Cliquez sur **Ajouter à Google Chrome**, et confirmez.
3. Cliquez sur la pièce de puzzle dans la barre d’outils, et épinglez y3p.
4. Cliquez sur le bouton y3p dans la barre d’outils, puis sur **Configurer y3p**. La première page s’ouvre.

Chrome met y3p à jour tout seul.

::: warning Ne supprimez jamais y3p
Si vous supprimez l’extension de Chrome, cela efface vos coffres et tout ce que y3p a dans ce navigateur. [Exportez d’abord une sauvegarde](./backup.md#export).
:::

## La charger depuis un dossier {#load-it-from-a-folder}

Vous n’en avez besoin que pour une version absente du Store, ou pour une version que vous avez créée vous-même. Dans ce cas, c’est à vous de mettre y3p à jour. Téléchargez `y3p-extension-<version>.zip` depuis les [versions](https://github.com/NamesMT/y3p/releases), ou [créez-la vous-même](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md) (page en anglais).

1. Décompressez le fichier zip à un endroit qui ne bougera pas, comme `C:\y3p` sous Windows. Chrome y lit les fichiers à chaque démarrage.
2. Ouvrez `chrome://extensions`, et activez le **Mode développeur** en haut à droite. Laissez-le activé : sans lui, Chrome désactive y3p.
3. Cliquez sur **Charger l’extension non empaquetée**, et choisissez le dossier qui contient `manifest.json`.
4. Vérifiez l’ID sous le nom « y3p authenticator - officiel ». Il doit être `jdinbnhdmjdijmhglhphihcplkpapakl`. Il est le même quel que soit l’emplacement du dossier, et vos coffres y sont rattachés.
5. Cliquez sur la pièce de puzzle dans la barre d’outils, et épinglez y3p.
6. Cliquez sur le bouton y3p dans la barre d’outils, puis sur **Configurer y3p**. La première page s’ouvre.

## Créer votre premier coffre {#first-run}

À partir de là, l’extension et l’application web sont identiques.

1. Choisissez une apparence, et cliquez sur **Créer un coffre**.
2. Donnez un nom au coffre et à cet appareil.
3. Cliquez sur **Proposer 5 mots au hasard**, notez les mots et saisissez-les encore une fois. Ou saisissez deux fois votre propre mot de passe maître, d’au moins 8 caractères. **Personne ne peut le réinitialiser.**
4. Pour séparer les codes et les mots de passe, activez **Configurer ensuite un coffre séparé pour les mots de passe**. Ce coffre a besoin d’un autre mot de passe, ainsi que de son propre kit et de sa propre sauvegarde.
5. Cliquez sur **Créer le coffre**.

## Enregistrer votre kit {#save-your-kit}

Un kit de récupération est un code sur papier. Sans lui, une sauvegarde ne s’ouvre que sur cet appareil, même si vous connaissez votre mot de passe maître.

1. Choisissez **Normal** ou **Strict**, et cliquez sur **Afficher mon kit**. Un kit normal aide si vous oubliez votre mot de passe. Un kit strict demande toujours aussi le mot de passe. [Les comparer](./backup.md#save-your-kit)
2. Cliquez sur **Imprimer le kit**, ou notez le code.
3. Cliquez sur **Je l’ai enregistré**, saisissez le groupe que y3p demande, et cliquez sur **Confirmer**.

## Déverrouiller par biométrie/clé d’accès {#passkey}

L’application web et l’extension Chrome peuvent aussi se déverrouiller par biométrie ou avec une clé d’accès. Votre empreinte, votre visage ou un code PIN suffisent alors. La clé d’accès peut par exemple être enregistrée dans Windows Hello, le Gestionnaire de mots de passe de Google ou le Trousseau iCloud, ou sur une clé de sécurité.

Cette clé d’accès ouvre uniquement y3p. Les [clés d’accès pour les sites web](./passkeys.md) sont différentes : y3p les garde dans le coffre et vous connecte aux sites web avec elles.

1. Ouvrez **Paramètres**, puis **Déverrouillage**, et activez **Déverrouiller par biométrie/clé d’accès**.
2. Saisissez votre mot de passe maître, et cliquez sur **Activer**. Votre navigateur vous demande où enregistrer la clé d’accès, ainsi que votre empreinte, votre visage ou votre code PIN.

- **Toute personne pouvant déverrouiller votre appareil peut alors ouvrir le coffre,** y compris les entrées qui ont le [verrou supplémentaire](./extra-lock.md). Laissez cette option désactivée si d’autres personnes connaissent son code PIN ou celui de la clé d’accès, ou y ont enregistré leur empreinte.
- y3p continue de vous demander votre mot de passe maître de temps en temps pour que vous ne l’oubliiez pas.
- Cela vaut pour un seul coffre sur un seul appareil. Un nouveau mot de passe maître désactive cette option.
- Si vous la désactivez, une clé d’accès nommée « y3p » peut rester dans votre gestionnaire de mots de passe. Elle n’ouvre plus rien, et vous pouvez l’y supprimer.

Il faut un navigateur et un système récents, et tous les emplacements pour clés d’accès ne le permettent pas. Si le vôtre ne le peut pas, y3p vous le dit, et vous pouvez en choisir un autre.

## Ajouter votre première entrée {#first-entry}

1. Cliquez sur le bouton plus à côté du champ de recherche.
2. Saisissez un **Nom** et la **Clé de configuration** que le site web affiche.
3. Cliquez sur **Enregistrer**.

Vous pouvez aussi [scanner un code QR](./import.md#qr-code) ou [importer vos codes et vos mots de passe depuis une autre application](./import.md). Pour un mot de passe, ouvrez d’abord **Mots de passe**.

Pour copier une entrée, cliquez dessus dans le pop-up de l’extension, ou touchez-la dans la liste sur un téléphone. Dans une fenêtre large, cliquez dessus, puis sur **Copier**.

## Enregistrer les codes de récupération d’un site {#recovery-codes}

Beaucoup de sites web vous donnent des codes pour vous connecter sans votre seconde étape. Gardez-les avec l’entrée :

1. Ouvrez l’entrée dans la page complète, puis cliquez sur **Modifier** et sur **Ajouter des codes de récupération**.
2. Collez les codes, un par ligne. S’ils sont numérotés ou en colonnes, cliquez sur **Retirer les numéros et séparer les colonnes**.
3. Cliquez sur **Enregistrer**.

Pour les voir et les copier, cliquez sur **Afficher** sous **Codes de récupération**. Cochez **Utilisé** à côté de chaque code que vous avez utilisé.

**Gardez aussi une copie ailleurs,** par exemple sur papier. Si vous perdez votre coffre, les codes qui ne sont que dedans ne vous aideront pas. Ce n’est pas votre [kit de récupération](./backup.md#save-your-kit), qui ouvre y3p.

## Faire une sauvegarde {#make-a-backup}

[Exportez une sauvegarde](./backup.md#export) maintenant, avant de vous fier à y3p. Vous avez terminé lorsque vous voyez **Sauvegarde enregistrée**. Gardez le fichier et le kit à des endroits différents, loin de cet appareil.

Ensuite, vous pouvez [configurer la synchronisation](./sync.md).

## Modifier d’autres réglages {#advanced}

**Paramètres → Avancé** contient ce que la plupart des gens n’ont jamais besoin de modifier :

- **Délai avant que les boutons de clé d’accès fonctionnent :** une demi-seconde au départ. Ainsi, un clic destiné au site web ne répond pas à y3p par accident. Seulement dans l’extension.
- **Masquer les mots de passe affichés après :** 30 secondes au départ. Cela vaut aussi pour les codes, jetons et notes que vous affichez.
- **Me rappeler mon mot de passe maître :** tous les 7 jours au départ. Cela vaut si vous déverrouillez avec la biométrie/clé d’accès.
- **Effacer les éléments copiés après :** dans l’application web. Dans l’extension, ce réglage est sous **Remplissage**.

## Mettre à jour l’extension {#update}

Chrome met à jour tout seul l’extension du Store. Seulement si vous l’avez chargée depuis un dossier :

::: warning Ne cliquez jamais sur Supprimer
**Supprimer** dans Chrome efface vos coffres et toutes les autres données de y3p sur cet ordinateur.
:::

1. [Exportez une sauvegarde](./backup.md#export).
2. Remplacez les fichiers du dossier de y3p par ceux de la nouvelle [version](https://github.com/NamesMT/y3p/releases).
3. Ouvrez `chrome://extensions`, et cliquez sur la flèche circulaire sur la carte de y3p.
