# Remplir les sites web

Seule l’extension peut remplir les sites web. Dans l’application web, copiez plutôt. Pour vous connecter sans mot de passe, consultez [Clés d’accès pour les sites web](./passkeys.md).

## Autoriser un site web {#allow}

Une entrée a ses propres sites web, et y3p la remplit là. Sur tout autre site, [il demande d’abord](#new-website). Il y a deux autres façons d’en ajouter un :

- **Dans l’entrée :** saisissez l’adresse sous **Site web** et enregistrez. Sous **Correspondance**, choisissez **Et les sous-domaines** si elle vaut aussi pour des adresses comme `login.example.com`.
- **Dans le pop-up :** copiez un code pendant que vous êtes sur le site web. Si y3p demande s’il peut y remplir l’entrée, vérifiez l’adresse et cliquez sur **Autoriser**.

## Remplir une connexion {#fill}

| Avec | Faites ceci |
|---|---|
| **Le pop-up** | Cliquez sur **Remplir sur** suivi du nom du site web. |
| **L’icône y3p** | Cliquez dans un champ de mot de passe ou de code, puis sur l’icône à côté, et choisissez une entrée dans le pop-up. |
| **Le clavier** | Appuyez sur <kbd>Alt</kbd>+<kbd>Maj</kbd>+<kbd>F</kbd>. La page est remplie aussitôt si une seule entrée convient et qu’elle n’a pas le [verrou supplémentaire](./extra-lock.md). Sinon, le pop-up s’ouvre : tapez pour rechercher, choisissez avec les flèches et appuyez sur Entrée. |
| **Le bouton droit de la souris** | Cliquez dans le champ et choisissez **Remplir avec y3p**. Le pop-up s’ouvre : cliquez sur une entrée. |

y3p n’envoie jamais de formulaire : cliquez vous-même sur le bouton du site web.

**Pour le bouton droit de la souris**, activez d’abord **Paramètres → Remplissage → Remplir depuis le menu du clic droit**.

**Sous Windows**, Alt+Maj peut aussi changer la langue du clavier. Choisissez d’autres touches sur `chrome://extensions/shortcuts`. Dans Firefox, voyez [ici](./firefox.md#differences).

### Le bouton d’accès rapide {#quick-button}

**Afficher le bouton d’accès rapide près des champs** est activé dès le départ. Ouvrez d’abord y3p sur la page depuis la barre d’outils ou appuyez sur <kbd>Alt</kbd>+<kbd>Maj</kbd>+<kbd>F</kbd>. Le raccourci peut aussi remplir aussitôt une entrée qui convient. Pour générer un mot de passe sans rien remplir, ouvrez y3p depuis la barre d’outils.

Avec l’[accès permanent aux sites](./passkeys.md#before), le bouton apparaît automatiquement. Vous pouvez modifier chaque réglage indépendamment lors de la configuration ou dans **Paramètres → Remplissage**.

L’icône apparaît sur la page principale, à côté du champ de mot de passe ou de code dans lequel vous avez cliqué. Appuyez sur Échap pour la masquer. Choisissez le compte dans le pop-up de y3p, même si un seul convient. Si une seule entrée convient, le raccourci clavier ci-dessus peut la remplir en une étape.

Pour créer un mot de passe, cliquez sur l’icône à côté d’un champ de mot de passe, puis sur **Générer un mot de passe → Utiliser ce mot de passe**. Vérifiez le site web, saisissez le nom de votre compte et cliquez sur **Enregistrer**. Cela crée une entrée dans le coffre choisi. Votre compte sur le site web n’est pas modifié. Si le champ est prévu pour un nouveau mot de passe, copiez le mot de passe généré et collez-le dans le formulaire.

### Sur un nouveau site web {#new-website}

Vous avez ouvert le pop-up avec le bouton d’accès rapide, le clavier ou le bouton droit, et vous choisissez une entrée qui n’est pas encore pour ce site web. y3p la copie alors et demande :

- **Autoriser et remplir** ajoute le site web à l’entrée. Entrée, ou un second clic sur l’entrée, fait de même.
- **Remplir une fois** ne l’ajoute pas. <kbd>Ctrl</kbd>+clic sur l’entrée, ou <kbd>Ctrl</kbd>+<kbd>Entrée</kbd>, le fait aussitôt.

**Si l’entrée est déjà pour un autre site web, regardez bien l’adresse :** celui-ci est peut-être faux. y3p ne remplit alors qu’avec l’un de ces deux boutons.

## Enregistrer un identifiant {#save}

Saisissez votre compte et votre mot de passe sur le site web. Avant de les envoyer, ouvrez y3p depuis la barre d’outils et cliquez sur **Enregistrer l’identifiant de cette page**. Vérifiez le formulaire et cliquez sur **Enregistrer**.

**Pour que y3p le propose de lui-même,** activez l’[accès permanent aux sites](./passkeys.md#before) et **Proposer d’enregistrer les identifiants**, lors de la configuration ou dans **Paramètres → Remplissage**. Quand vous vous êtes connecté, inscrit ou avez changé un mot de passe, une petite barre sur la page demande s’il faut enregistrer l’identifiant. Cliquez sur **Enregistrer** : y3p s’ouvre. Mettez à jour une entrée existante ou choisissez **Enregistrer comme nouvelle entrée**.

- **Quand y3p est verrouillé,** il le demande aussi, car il ne peut pas savoir si l’identifiant est déjà enregistré. Déverrouillez-le pour l’enregistrer.
- Après **Pas maintenant**, y3p ne demande plus rien sur ce site web jusqu’à la fermeture du navigateur.
- Si vous ne répondez pas dans les 5 minutes ou si un coffre est verrouillé, y3p oublie l’identifiant.
- y3p ne demande rien dans les fenêtres privées, ni pour un cadre de connexion qui appartient à un autre site web.

**Le navigateur demande aussi ?** Désactivez l’enregistrement dans les paramètres de son propre gestionnaire de mots de passe.

## Pourquoi rien n’a-t-il été rempli ? {#why-not}

- **L’adresse n’est pas l’un des sites web de l’entrée.** Comparez-les lettre par lettre. Si vous ne connaissez pas l’adresse, c’est peut-être un faux site web : ne l’autorisez pas.
- **La page n’utilise pas https.** y3p n’y remplit rien, car d’autres personnes sur le réseau pourraient le lire.
- **Le champ de connexion appartient à un autre site web.** Certaines pages en affichent un en leur sein. y3p ne le remplit pas.
- **y3p n’a rien trouvé à remplir.** Il laisse de côté les champs dont il n’est pas sûr. Copiez plutôt.
- **C’est une page de Chrome lui-même.** Les extensions ne peuvent pas y remplir.
- **Plusieurs entrées conviennent, le coffre est verrouillé, ou l’entrée a le verrou supplémentaire.** Le raccourci ouvre alors le pop-up, où vous déverrouillez et choisissez.

La copie fonctionne toujours, y compris sur un faux site web. **Regardez l’adresse avant de coller.**
