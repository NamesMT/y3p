# Kit et sauvegarde

**Il vous faut les deux.** Le fichier de sauvegarde contient vos entrées, et seul le kit de récupération l’ouvre sur un autre appareil. Le mot de passe maître seul ne l’ouvre pas. Gardez-les séparément, et ne laissez ni l’un ni l’autre uniquement sur cet appareil.

**Appareil perdu ?** [Restaurez une sauvegarde](#restore). **Mot de passe perdu ?** [Voyez ce qui peut encore aider](#forgot-password).

## Enregistrer votre kit {#save-your-kit}

Vous choisissez un kit lorsque vous créez un coffre. Si vous avez sauté cette étape, cliquez sur **Enregistrer un kit de récupération** dans **Paramètres → Sauvegarde et récupération**. Chaque coffre a besoin de son propre kit et de sa propre sauvegarde.

| Kit | Ce qui ouvre une sauvegarde |
|---|---|
| **Normal** | Le kit seul. Il aide si vous oubliez votre mot de passe maître, mais quiconque a le kit et le fichier peut l’ouvrir. |
| **Strict** | Le kit et le mot de passe maître valable au moment de la sauvegarde. Si vous oubliez ce mot de passe, le kit ne peut pas aider. |

1. Choisissez-en un, et cliquez sur **Afficher mon kit**. y3p ne l’affiche que cette fois-ci.
2. Cliquez sur **Imprimer le kit**, ou notez le code. Ne le scannez qu’avec y3p : certaines autres applications envoient ce qu’elles lisent à un moteur de recherche.
3. Cliquez sur **Je l’ai enregistré**, saisissez le groupe que y3p demande, et cliquez sur **Confirmer**.

## Exporter une sauvegarde {#export}

1. Dans **Paramètres → Sauvegarde et récupération**, cliquez sur **Exporter une sauvegarde** ou **Exporter une nouvelle sauvegarde**.
2. Cliquez sur **Exporter une sauvegarde chiffrée**, et enregistrez le fichier. Gardez le nom que y3p propose, qui est nouveau à chaque fois.
3. y3p relit le fichier pour le vérifier. Chrome peut avertir que « ce site peut voir les modifications que vous apportez » : il s’agit de y3p, autorisez-le donc. Si vous voyez plutôt **Choisir un fichier**, choisissez la sauvegarde que vous venez de télécharger.
4. Attendez **Sauvegarde enregistrée**. Elle ne compte qu’à partir de là. Cliquez sur **Terminé**, et copiez le fichier sur une clé USB ou un autre ordinateur.

::: warning N’enregistrez jamais par-dessus une ancienne sauvegarde
Chrome vide d’abord l’ancien fichier. Si quelque chose tourne mal à ce moment-là, par exemple si le coffre se verrouille, vous n’avez plus ni l’ancienne sauvegarde ni la nouvelle.
:::

Exportez des sauvegardes même si vous synchronisez : ce que vous supprimez va sur tous les appareils, et un stockage peut perdre des fichiers.

## Restaurer une sauvegarde {#restore}

Il vous faut le fichier de sauvegarde et le kit valable au moment de la sauvegarde. Le nom que y3p a donné au fichier se termine par le nom court de ce kit et `.y3p`. **Essayez cette opération une fois avant d’en avoir besoin**, dans un autre profil de navigateur.

1. [Installez y3p](./start.md#choose-an-app) sur le nouvel appareil. Sur sa première page, cliquez sur **Restaurer une sauvegarde**, puis sur **Choisir un fichier**.
2. Saisissez le **Code du kit** et cliquez sur **Ouvrir la sauvegarde**, ou cliquez sur **Scanner plutôt le kit**. Pour un kit strict, y3p demande ensuite le mot de passe maître valable au moment de la sauvegarde.
3. Donnez un nom à l’appareil. Avec un kit normal, choisissez aussi un nouveau mot de passe maître.
4. Cliquez sur **Restaurer ce coffre**, et vérifiez que tout est là.

Si y3p a déjà un coffre sur cet appareil, **Restaurer une sauvegarde** se trouve dans **Paramètres → Sauvegarde et récupération**.

**Pas de fichier de sauvegarde ?** Si vous synchronisiez, le kit le plus récent peut aussi [ouvrir le coffre dans votre stockage](./sync.md#no-device-left).

## Mot de passe maître oublié ? {#forgot-password}

Personne ne peut le réinitialiser pour vous. Ces solutions peuvent encore aider :

- **Le coffre est encore ouvert sur l’un de vos appareils :** cliquez-y sur **Changer le mot de passe**, dans **Paramètres → Sauvegarde et récupération**. Quand y3p demande l’ancien, cliquez sur **Tout copier dans un nouveau coffre**.
- **Le coffre est verrouillé, et vous avez son kit le plus récent, un kit normal :** cliquez sur **Utiliser le code du kit de récupération** sur l’écran de verrouillage.
- **Vous avez une sauvegarde et son kit normal :** [restaurez-la](#restore) sur un autre appareil ou dans un autre profil de navigateur. Là où le coffre se trouve encore, y3p demande d’abord son mot de passe.

Un kit strict n’aide pas sans le mot de passe.

## Remplacer un kit ou un mot de passe {#replace}

Dans **Paramètres → Sauvegarde et récupération**, cliquez sur **Créer un nouveau kit** ou **Changer le mot de passe**. Puis [exportez une nouvelle sauvegarde](#export), car les anciennes ne changent pas :

- **Un kit normal** n’ouvre que les sauvegardes de sa propre époque. Gardez-le tant que vous gardez celles-ci.
- **Un kit strict**, ancien ou nouveau, ouvre toutes les sauvegardes de son coffre, mais seulement avec le mot de passe maître valable au moment de la sauvegarde en question.

**Si vous avez quitté la page avant d’avoir confirmé un nouveau kit,** créez-en un autre maintenant avec **Enregistrer un kit de récupération**. D’ici là, l’ancien kit ouvre toujours le coffre sur cet appareil, mais un ancien kit normal n’ouvre aucune sauvegarde que vous exportez maintenant.

## Quelqu’un a peut-être votre kit ou votre mot de passe {#someone-may-have-it}

**Un nouveau kit ou mot de passe ne suffit pas.** Quiconque a une ancienne copie du coffre peut toujours ouvrir cette copie. Et tout kit strict d’un coffre l’ouvre pour toujours, avec le mot de passe maître. Seul un nouveau coffre tient cette personne à l’écart, mais elle peut toujours ouvrir les copies qu’elle a déjà :

1. Dans **Paramètres → Sauvegarde et récupération**, cliquez sur **Créer un nouveau kit** ou **Changer le mot de passe**. Choisissez **Quelqu’un l’a peut-être** ou **Quelqu’un le connaît peut-être**, et cliquez sur **Continuer**.
2. Cliquez sur **Tout copier dans un nouveau coffre**. Le nouveau a besoin d’un autre mot de passe maître. L’ancien coffre reste tel qu’il était.
3. Enregistrez le kit du nouveau coffre, et exportez sa sauvegarde.
4. y3p affiche alors **Ce qu’il reste à faire** : la synchronisation pour le nouveau coffre, vos autres appareils et une liste des mots de passe, clés d’accès et codes à changer sur les sites web. Changez d’abord les plus importants. Pour chaque clé d’accès de site web, enregistrez une nouvelle clé et supprimez l’ancienne sur le site web. Cochez-la ensuite dans y3p. Pour les codes à deux facteurs, configurez-les à nouveau sur ces sites : les anciennes clés de configuration génèrent toujours les mêmes codes. Une entrée est cochée lorsque vous enregistrez son nouveau mot de passe ou code sur cet appareil, ou vous pouvez la cocher vous-même.

Vous n’avez pas à tout faire d’un coup : un message au-dessus de vos entrées ramène à **Ce qu’il reste à faire**. À la fin, cette page propose d’arrêter la synchronisation de l’ancien coffre, de supprimer ses fichiers du stockage et de le retirer de cet appareil.

Si un appareil a été volé, [retirez-le aussi de la synchronisation](./sync.md#remove-a-device).
