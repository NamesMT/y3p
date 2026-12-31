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
| **Le clavier** | Appuyez sur <kbd>Alt</kbd>+<kbd>Maj</kbd>+<kbd>F</kbd>. La page est remplie aussitôt si une seule entrée convient et qu’elle n’a pas le [verrou supplémentaire](./extra-lock.md). Sinon, le pop-up s’ouvre : tapez pour rechercher, choisissez avec les flèches et appuyez sur Entrée. |
| **Le bouton droit de la souris** | Cliquez dans le champ et choisissez **Remplir avec y3p**. Le pop-up s’ouvre : cliquez sur une entrée. |

y3p n’envoie jamais de formulaire : cliquez vous-même sur le bouton du site web.

**Pour le bouton droit de la souris**, activez d’abord **Paramètres → Remplissage → Remplir depuis le menu du clic droit**.

**Sous Windows**, Alt+Maj peut aussi changer la langue du clavier. Choisissez d’autres touches sur `chrome://extensions/shortcuts`. Dans Firefox, voyez [ici](./firefox.md#differences).

### Sur un nouveau site web {#new-website}

Vous avez ouvert le pop-up avec le clavier ou le bouton droit, et vous choisissez une entrée qui n’est pas encore pour ce site web. y3p la copie alors et demande :

- **Autoriser et remplir** ajoute le site web à l’entrée. Entrée, ou un second clic sur l’entrée, fait de même.
- **Remplir une fois** ne l’ajoute pas. <kbd>Ctrl</kbd>+clic sur l’entrée, ou <kbd>Ctrl</kbd>+<kbd>Entrée</kbd>, le fait aussitôt.

**Si l’entrée est déjà pour un autre site web, regardez bien l’adresse :** celui-ci est peut-être faux. y3p ne remplit alors qu’avec l’un de ces deux boutons.

## Pourquoi rien n’a-t-il été rempli ? {#why-not}

- **L’adresse n’est pas l’un des sites web de l’entrée.** Comparez-les lettre par lettre. Si vous ne connaissez pas l’adresse, c’est peut-être un faux site web : ne l’autorisez pas.
- **La page n’utilise pas https.** y3p n’y remplit rien, car d’autres personnes sur le réseau pourraient le lire.
- **Le champ de connexion appartient à un autre site web.** Certaines pages en affichent un en leur sein. y3p ne le remplit pas.
- **y3p n’a rien trouvé à remplir.** Il laisse de côté les champs dont il n’est pas sûr. Copiez plutôt.
- **C’est une page de Chrome lui-même.** Les extensions ne peuvent pas y remplir.
- **Plusieurs entrées conviennent, le coffre est verrouillé, ou l’entrée a le verrou supplémentaire.** Le raccourci ouvre alors le pop-up, où vous déverrouillez et choisissez.

La copie fonctionne toujours, y compris sur un faux site web. **Regardez l’adresse avant de coller.**
