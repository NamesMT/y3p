# Clés d’accès pour les sites web

Avec une clé d’accès, vous vous connectez à un site web sans mot de passe. L’extension peut créer des clés d’accès, les garder dans votre coffre et vous connecter avec elles.

Cette page parle des clés d’accès pour les sites web. Celle qui [déverrouille y3p lui-même](./start.md#passkey) en est une autre : c’est votre appareil ou votre navigateur qui la garde, pas le coffre.

## Avant de commencer {#before}

Un site web peut demander une clé d’accès à tout moment. y3p le remarque de l’une de ces deux façons :

| | Ce que vous faites | Où cela fonctionne |
|---|---|---|
| **Un clic** | Ouvrez y3p sur la page, avant de cliquer sur le bouton de clé d’accès du site web | Chrome : dans cet onglet, tant que vous restez sur le même site web. Firefox : seulement jusqu’au prochain chargement de la page |
| **Automatique** | Sélectionnez **Activer l’accès permanent aux sites** lors de la configuration ou plus tard dans **Paramètres → Remplissage** | Sur tous les sites web. Rechargez les pages déjà ouvertes |

L’accès permanent aux sites est désactivé au départ. Quand vous l’activez, votre navigateur demande l’accès à tous les sites web. y3p se sert de cet accès pour les demandes de clés d’accès, les vérifications de domaines et les signalements concernant vos clés d’accès. Il permet aussi au [bouton d’accès rapide](./fill.md#quick-button) d’apparaître automatiquement s’il est activé. [Ce qu’il lit](../privacy.md#websites-screen-and-camera) est dans la politique de confidentialité (en anglais).

Si vous le désactivez, y3p rend cet accès. Si vous [synchronisez](./sync.md) par un serveur ou S3, votre navigateur peut alors redemander l’accès à son adresse. Autorisez-le, sinon la synchronisation se met en pause.

## Créer une clé d’accès {#create}

1. Connectez-vous au site web et cherchez la section des clés d’accès dans les paramètres de votre compte, souvent sous « Sécurité ».
2. Sur cette page, ouvrez y3p depuis la barre d’outils et déverrouillez votre coffre. Si l’accès permanent aux sites est activé et que votre coffre est ouvert, vous pouvez passer cette étape.
3. Sur le site web, choisissez d’ajouter une clé d’accès.
4. Une petite fenêtre de y3p demande **Créer une clé d’accès ?** Vérifiez le site web et le compte, choisissez un coffre si vous en avez plusieurs, et cliquez sur **Créer la clé d’accès**.

La clé d’accès est une entrée à part, sous **Mots de passe**. Si vous avez aussi un mot de passe pour ce compte, chacune des deux entrées montre l’autre sous **Même compte**.

**Gardez un autre moyen de vous connecter,** au moins jusqu’à ce que vous vous soyez connecté une fois avec la clé d’accès. Et [exportez une nouvelle sauvegarde](./backup.md#export) : les anciennes n’ont pas la clé d’accès.

## Se connecter {#sign-in}

1. Sans accès permanent aux sites, cliquez d’abord sur le bouton y3p dans la barre d’outils.
2. Cliquez sur le bouton de clé d’accès du site web.
3. La fenêtre de y3p s’ouvre. Vérifiez le site web, choisissez le compte s’il y en a plusieurs, et cliquez sur **Se connecter**.

- **Votre coffre est déjà ouvert ?** Il suffit de cliquer sur **Se connecter**, même si le site web exige une vérification de votre identité. y3p lui indique que votre identité est vérifiée, car vous avez déverrouillé le coffre. Tant qu’il est ouvert, toute personne devant votre ordinateur peut donc se connecter au site. Ajoutez le [verrou supplémentaire](#extra-lock) à une clé d’accès si vous voulez que y3p vous demande confirmation à chaque fois.
- **y3p est verrouillé ?** La fenêtre vous demande de le déverrouiller, si l’un de vos coffres a des clés d’accès. Sinon, le navigateur prend le relais.
- **Vous voulez une autre clé d’accès,** par exemple sur votre téléphone ou sur une clé de sécurité ? Cliquez sur **Utiliser le navigateur ou une clé de sécurité**.
- **Certains sites web demandent pendant le chargement de la page,** pour proposer des clés d’accès dans le champ de connexion. Si y3p est déverrouillé et en a une, un nombre apparaît sur son bouton : ouvrez y3p et cliquez sur **Se connecter avec une clé d’accès**. Sans accès permanent aux sites, ouvrez y3p une fois sur cette page, puis rouvrez-le et cliquez sur **Recharger la page**. Dans Firefox, il faut ce réglage.

::: warning y3p ne demande jamais votre mot de passe maître dans une page web
Il ne le demande que dans sa propre fenêtre, dans son pop-up et dans sa page complète. Si un site web affiche un cadre qui ressemble à y3p, n’y saisissez rien.
:::

## Avec le verrou supplémentaire {#extra-lock}

Une clé d’accès peut aussi avoir le [verrou supplémentaire](./extra-lock.md). y3p vous interroge alors chaque fois que vous vous connectez avec elle. Dans Chrome, si vous avez configuré [la biométrie ou une clé d’accès pour déverrouiller y3p](./start.md#passkey), **Se connecter** lance directement cette vérification. Annulez-la pour utiliser plutôt votre mot de passe maître ou un kit de récupération normal. Dans Firefox, utilisez l’un de ces deux moyens.

**Vérifiez à la fois le mot de passe et la clé d’accès.** S’ils partagent une entrée importée, un seul verrou protège les deux. S’il s’agit d’entrées séparées, verrouillez chacune d’elles. y3p suggère les entrées correspondantes lorsque le compte et le site web correspondent, mais peut en manquer une si la connexion utilise une autre adresse.

## Sur vos autres appareils {#devices}

La [synchronisation](./sync.md) apporte vos clés d’accès à vos autres appareils, comme tout ce qui est dans le coffre. Vous pouvez vous connecter avec elles partout où l’extension fonctionne. L’[application web](./web.md) les affiche, mais ne peut pas vous connecter à des sites web avec elles. Sur un téléphone, cela ne marche donc pas encore.

## Supprimer une clé d’accès {#remove}

**Si c’est votre seul moyen de connexion, ajoutez-en d’abord un autre sur le site web.**

1. Supprimez la clé d’accès sur le site web, dans les paramètres de votre compte.
2. Mettez son entrée dans y3p à la corbeille.

La corbeille seule ne suffit pas : le site web accepte encore cette clé d’accès, et une personne qui a une ancienne copie de votre coffre pourrait l’utiliser.

## Une clé d’accès pour plusieurs domaines {#related-origins}

Une entreprise peut vous permettre d’utiliser une clé d’accès de `example.com` sur `https://shop.example.org`. Lorsque l’accès permanent aux sites est activé, y3p vérifie la liste publique à l’adresse `https://example.com/.well-known/webauthn` avant de vous proposer de créer ou d’utiliser cette clé d’accès. La liste doit contenir l’adresse exacte du site qui fait la demande, y compris tout port particulier.

Vérifiez les deux noms dans la fenêtre de y3p avant d’approuver. Si vous ne reconnaissez pas l’un d’eux, annulez.

Cela ne fonctionne que sur une page HTTPS de premier niveau. Dans Firefox, il faut aussi que les autorisations de données accordées pour la synchronisation soient actives. Si la vérification échoue ou prend trop de temps, le navigateur traite la demande.

## Quand un site signale un changement {#signals}

Certains sites web préviennent le navigateur lorsqu’ils cessent d’accepter une clé d’accès ou changent le nom d’un compte. Dans les navigateurs qui prennent en charge ces signalements, ouvrez y3p sur le même site dans les 15 minutes et déverrouillez le coffre correspondant. Cliquez sur **Vérifier** pour voir l’entrée ou sur **Fermer** pour masquer l’avis. Le signalement seul ne renomme et ne supprime jamais rien.

Vérifiez le compte sur le site web avant de supprimer une clé d’accès. Assurez-vous d’avoir un autre moyen de vous connecter.

## Ce qui ne fonctionne pas {#limits}

- **Une demande commencée avant que vous ouvriez y3p.** Fermez la fenêtre de clés d’accès du navigateur, ouvrez y3p une fois, et cliquez de nouveau sur le bouton du site web.
- **Une autre adresse du même site web.** Sans accès permanent aux sites, passer de `example.com` à `login.example.com` demande un nouveau clic sur y3p.
- **Un cadre de connexion d’un autre site web dans une page.** Cela ne marche que dans Chrome, seulement avec l’accès permanent aux sites, et seulement pour se connecter.
- **Un second gestionnaire de mots de passe.** Un seul peut répondre sur une page. Si y3p affiche **Une autre extension gère les clés d’accès ici**, désactivez-les dans l’autre.
- **Les sites web qui exigent un appareil précis.** Certaines banques et certains employeurs refusent les clés d’accès qui peuvent être copiées, comme celles de y3p.
- **Les applications hors du navigateur,** et les pages où les extensions n’ont pas le droit de fonctionner, comme le Chrome Web Store.
- **Les clés d’accès venues d’ailleurs.** y3p peut les reprendre de [Bitwarden](./import.md#bitwarden) et de [son propre fichier JSON](./import.md#json). Pour toutes les autres, créez-en une nouvelle sur le site web.

Si y3p ne peut pas faire quelque chose, il laisse la demande au navigateur. Vous pouvez alors utiliser une clé d’accès enregistrée là, sur votre téléphone ou sur une clé de sécurité.

## Ce qu’un site web apprend {#websites-learn}

- **Quand vous créez ou utilisez une clé d’accès,** le site web reçoit une clé publique ou une signature, et l’identifiant de compte qu’il a choisi lui-même. Il ne reçoit jamais la clé privée. Quelques sites web demandent aussi un secret tiré de la clé d’accès, pour chiffrer quelque chose.
- **Il peut savoir que vous utilisez y3p.** Chaque clé d’accès dit qu’elle a été créée par y3p. Un site web où y3p est actif peut aussi le remarquer sans clé d’accès.
