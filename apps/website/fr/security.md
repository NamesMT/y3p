# Comment y3p vous protège

Votre appareil chiffre vos entrées avant de les enregistrer ou de les synchroniser. y3p ne nous envoie jamais votre coffre, votre mot de passe maître ni votre kit.

[Ce contre quoi y3p ne protège pas](./guide/limits.md) · [Signaler un problème en privé](../../../SECURITY.md) (en anglais)

## Qui peut voir quoi ? {#who-can-see-what}

| Quelqu’un a | Ce qu’il peut faire |
|---|---|
| **Un fichier de votre stockage** | Il ne peut ni lire vos entrées, ni deviner votre mot de passe : il lui manque la [clé secrète](#master-password). |
| **Votre appareil, ou une copie de son disque** | Il ne peut pas lire vos entrées tant que le coffre est verrouillé. Mais il peut faire des essais sans limite pour deviner votre mot de passe. |
| **Votre coffre tant qu’il est ouvert** | Tout lire et tout modifier. Seuls les secrets protégés par un [verrou supplémentaire](./guide/extra-lock.md) restent illisibles, mais il est possible de les remplacer ou de les supprimer. |
| **Un kit normal, et une sauvegarde ou un fichier de votre stockage** | Tout lire, sans votre mot de passe. |
| **Un kit strict, et une sauvegarde ou un fichier de votre stockage** | Il ne peut pas lire vos entrées sans le mot de passe de l’époque de ce fichier. Mais il peut faire des essais sans limite pour le deviner. |

**Quiconque gère votre stockage** voit aussi votre adresse internet (IP), quand vous synchronisez, combien d’appareils vous avez et la taille des fichiers. Il peut supprimer des fichiers, retenir les nouveaux ou en fournir d’anciens. y3p vous prévient si un fichier manque ou est plus ancien qu’un fichier connu de vos appareils. Il ne peut pas vous prévenir pour un fichier plus récent qu’ils ne connaissent pas encore. Chaque appareil a le coffre entier.

La [politique de confidentialité](./privacy.md) (en anglais) énumère tout ce qui est stocké et envoyé.

## Qui peut modifier l’application ? {#who-can-change-the-app}

- **L’extension depuis un dossier :** la personne qui vous a donné les fichiers, et quiconque peut les modifier sur votre ordinateur.
- **Une extension du Chrome Web Store :** la personne qui l’y publie. Chrome vérifie sa signature.
- **[L’application web](./guide/web.md) :** quiconque contrôle son hébergement, à chaque mise à jour de l’application. Une copie modifiée pourrait lire votre mot de passe. L’application ne charge aucun script depuis d’autres sites.

Vous pouvez [vérifier les fichiers de l’application web](../../web/README.md#check-a-deployment) (en anglais) avec les empreintes publiées à chaque déploiement. GitHub les conserve pendant 90 jours.

## Votre mot de passe maître et la clé secrète {#master-password}

**Argon2id** transforme votre mot de passe maître en clé. Chaque essai demande 64 Mio de mémoire.

Chaque coffre a aussi une **clé secrète** aléatoire, et le mot de passe n’ouvre rien sans elle. Elle se trouve sur vos appareils, dans un kit **strict** et dans les codes d’association, mais jamais dans les fichiers de votre stockage.

**Une copie du disque de votre appareil peut contenir à la fois le coffre chiffré et sa clé secrète.** Seul votre mot de passe maître le protège alors : prenez-en donc un long, comme 5 mots au hasard.

Un kit **normal** contient à la place un code aléatoire, qui ouvre le coffre sans le mot de passe. [Gardez-le loin de votre sauvegarde](./guide/backup.md#save-your-kit).

## Vos entrées {#entries}

Elles sont chiffrées avec **XChaCha20-Poly1305**, avec une nouvelle clé pour chaque fichier. Si quelqu’un sans la clé du coffre modifie un fichier, y3p le remarque et le refuse.

[Le début de chaque fichier](../../../spec/format.md#3-file-layout) (en anglais) n’est pas chiffré. Il contient des identifiants aléatoires, le nombre de fois où l’appareil a enregistré, s’il existe un kit normal, et à peu près quand le mot de passe ou le kit a changé pour la dernière fois. Les fichiers grandissent par paliers de 32 Kio : leur taille ne dit donc que grossièrement ce qu’ils contiennent.

## Quand deux appareils ne sont pas d’accord {#two-devices}

Chaque appareil n’écrit que son propre fichier et lit ceux des autres. Si deux appareils modifient le même mot de passe, le même code, le même jeton ou la même note, y3p garde les deux versions et vous les montre. S’ils modifient le même nom, le même compte ou le même site web, seule la modification la plus récente reste.

Un appareil que vous retirez ne peut pas revenir de lui-même, et y3p ne reprend ce qu’il enregistre ensuite que si vous l’acceptez. Il garde ce qu’il a déjà : après un vol, changez donc aussi vos mots de passe importants sur leurs sites web, et configurez-y à nouveau les codes à deux facteurs. [Toutes les étapes](./guide/sync.md#remove-a-device).

## Sites web, codes QR et importations {#websites}

L’extension ne [remplit](./guide/fill.md) qu’à votre demande, uniquement sur les sites web que vous avez autorisés pour cette entrée, pour toujours ou une fois, et jamais dans un champ qu’une page affiche depuis un autre site web.

Elle ne vous connecte avec une [clé d’accès](./guide/passkeys.md) qu’après un clic sur un bouton dans y3p, sur le site d’origine ou sur un [site associé](./guide/passkeys.md#related-origins) que celui-ci autorise explicitement. C’est le navigateur qui indique quel site demande, pas la page. Le site web reçoit une signature, jamais la clé privée.

Les codes QR et les fichiers d’autres applications sont lus à part du reste, sans accès au réseau. Cette partie ne reçoit jamais votre mot de passe maître ni un coffre ouvert, et elle ne voit votre kit que si vous le scannez ou ouvrez une image de celui-ci.

## Comment y3p est vérifié {#checked}

- Des milliers de tests automatisés, y compris dans de vrais navigateurs.
- Des données aléatoires et endommagées sont soumises à ce qui lit les coffres, les codes, les images et les fichiers d’autres applications.
- De nombreux appareils simulés modifient un coffre au hasard sur un réseau défaillant. Aucune valeur enregistrée ne doit être perdue.
- [Un second programme](../../../tools/second-reader/README.md) (en anglais), écrit uniquement à partir du [format public](../../../spec/README.md) (en anglais), doit lire et écrire les mêmes octets. Il existe des [fichiers de test](../../../vectors/README.md) (en anglais) pour votre propre programme.
- Des modèles d’IA de plusieurs fournisseurs relisent le code, séparément les uns des autres.

**Ce qui manque encore :** un audit par des experts en sécurité indépendants. [Vous pouvez aider](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it) (en anglais).

Le format est public, donc vos données ne dépendent pas de cette application. Il peut encore changer jusqu’à la première version publiée. Ensuite, toute version plus récente de y3p ouvre les anciens coffres.
