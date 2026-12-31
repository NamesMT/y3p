# Ce contre quoi y3p ne protège pas

## Sur votre appareil {#on-your-device}

- **Un ordinateur avec un logiciel malveillant.** Celui-ci peut lire ce que vous saisissez, copiez et voyez, et le coffre tant qu’il est ouvert.
- **Quelqu’un devant votre ordinateur pendant qu’un coffre est ouvert.** Cette personne peut tout voir, sauf les secrets protégés par un [verrou supplémentaire](./extra-lock.md). y3p demande le mot de passe maître avant un nouveau mot de passe ou kit, un autre appareil ou un changement de synchronisation. Cela arrête quelqu’un de pressé, mais pas une personne qui lit la clé dans la mémoire du navigateur. Verrouillez le coffre ou l’ordinateur avant de partir.
- **Quelqu’un qui peut déverrouiller votre appareil,** si vous [déverrouillez par biométrie ou avec une clé d’accès](./start.md#passkey). Quiconque connaît son code PIN, ou y a enregistré une empreinte ou un visage, peut aussi ouvrir le coffre.
- **Le presse-papiers.** D’autres programmes peuvent le lire. y3p ne peut plus l’effacer après que vous avez fermé Chrome, ou l’onglet de l’application web depuis lequel vous avez copié. L’application web ne l’efface souvent que lorsque vous revenez à son onglet. L’historique du presse-papiers de Windows peut aussi en garder une copie.
- **Un navigateur qui supprime votre coffre.** Il peut supprimer tout ce que [l’application web](./web.md#keep-your-vault) enregistre. Gardez une [sauvegarde et son kit](./backup.md) loin de cet appareil.

## Quand vous vous connectez {#signing-in}

- **Un faux site web.** L’extension n’y remplit rien, sauf si vous l’autorisez vous-même. Elle ne peut pas vous empêcher d’y copier un mot de passe ou un code.
- **Un faux y3p.** Un site web peut dessiner un cadre qui ressemble à y3p. y3p ne demande jamais votre mot de passe maître dans une page web, seulement dans sa propre fenêtre, son pop-up et sa page complète.
- **Des clés d’accès copiables.** Une [clé d’accès dans votre coffre](./passkeys.md) est sur chaque appareil qui le synchronise, et dans vos sauvegardes. Quiconque ouvre le coffre peut se connecter avec elle. Certaines banques refusent de telles clés d’accès. Une clé sur une clé de sécurité ne peut pas être copiée.
- **Des sites web qui remarquent y3p.** Les clés d’accès disent qu’elles viennent de y3p, et un site web où y3p est actif peut le remarquer. En demandant une clé d’accès, il peut aussi savoir si vous en avez peut-être une pour lui ici.
- **Un seul coffre pour les deux.** Si les mots de passe et les codes sont dans le même coffre, quiconque l’ouvre a les deux. C’est vrai aussi pour les clés d’accès, qui n’ont souvent pas besoin de code. [Deux coffres](./start.md#first-run) avec des mots de passe maîtres différents sont plus sûrs.

## En cas de perte ou de vol {#lost-or-stolen}

- **Un mot de passe maître facile.** Quiconque a votre appareil ou une copie de son disque peut faire des essais sans limite pour le deviner. Il en va de même pour quiconque a un kit strict ainsi qu’une sauvegarde ou un fichier de votre stockage. Prenez-en un [long](../security.md#master-password).
- **Un kit normal et une sauvegarde dans les mêmes mains.** Ensemble, ils ouvrent le coffre, sans mot de passe. Il en va de même du kit et d’un fichier de votre stockage. [Gardez-les à des endroits différents](./backup.md#save-your-kit).
- **Un appareil volé qui synchronise.** Il a le coffre entier, protégé par votre mot de passe maître. Quiconque ouvre ce coffre peut aussi modifier ou supprimer ce qui est dans votre stockage. Dans Google Drive et OneDrive, un voleur peut supprimer les fichiers sans ouvrir le coffre, si le navigateur y est connecté. [Que faire après un vol](./sync.md#remove-a-device).
- **Des copies que quelqu’un a déjà.** Un nouveau mot de passe maître, un nouveau kit ou le retrait d’un appareil ne les change pas. L’ancien mot de passe ou kit les ouvre toujours. [Que faire alors](./backup.md#someone-may-have-it).
- **Tout perdre.** Personne ne peut réinitialiser votre mot de passe maître. S’il ne vous reste aucun appareil, il vous faut votre kit, et une [sauvegarde](./backup.md#restore) ou vos [fichiers synchronisés](./sync.md#no-device-left). Un kit strict demande aussi le mot de passe.
