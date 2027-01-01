# Le verrou supplémentaire

Il est fait pour les entrées qui comptent le plus, comme celles de votre banque et de votre messagerie. y3p chiffre une fois de plus leurs secrets : mot de passe, clé d’accès, clé de configuration, jeton, codes de récupération et notes. Il vous interroge ensuite chaque fois avant de les utiliser, même quand le coffre est ouvert. Une personne qui trouve votre coffre ouvert ne peut donc pas les lire.

Aucune entrée ne l’a tant que vous ne l’ajoutez pas.

## L’ajouter à une entrée {#add}

1. Ouvrez l’entrée dans la page complète, et cliquez en dessous sur **Ajouter le verrou supplémentaire**. Dans le pop-up de l’extension, cliquez d’abord sur **Ouvrir la page complète**.
2. Lisez ce que fait le verrou et ce qu’il ne peut pas annuler, et cliquez sur **Continuer**.
3. Saisissez votre mot de passe maître, et cliquez sur **Ajouter le verrou supplémentaire**. Un kit normal convient aussi, de même que la [biométrie/clé d’accès](./start.md#passkey) si vous l’avez activée.

Ensuite :

- **[Exportez une nouvelle sauvegarde](./backup.md#export),** et laissez vos autres appareils [se synchroniser](./sync.md). Les anciens fichiers contiennent encore les secrets sans ce verrou.
- **Quelqu’un d’autre a-t-il eu votre coffre ouvert avant ?** Changez alors aussi le mot de passe sur le site web, et configurez-y de nouveau les codes.
- **Si y3p n’a pas pu verrouiller une copie antérieure sur cet appareil,** il vous le dit. Il propose de la supprimer, sauf si le coffre s’ouvre encore avec l’ancien mot de passe ou kit.
- **Le compte a un mot de passe et une clé d’accès ?** Un seul verrou protège les deux s’ils partagent la même entrée. Pour des entrées séparées, verrouillez chacune d’elles. y3p propose de [verrouiller les deux](./passkeys.md#extra-lock) lorsque le compte et le site web correspondent. Vérifiez chaque entrée même s’il n’y a pas eu de suggestion.
- **Si vous voyez « Une partie de cette entrée n’est pas verrouillée »,** un autre appareil a enregistré l’entrée avant de connaître le verrou. Cliquez sur **Verrouiller aussi cette partie**.

Pour y mettre fin, cliquez au même endroit sur **Retirer le verrou supplémentaire**. y3p vous interroge aussi pour cela. Les versions antérieures des secrets restent verrouillées.

## Quand y3p vous interroge {#when}

Chaque fois que vous affichez, copiez, remplissez ou modifiez un secret de l’entrée, aussi pour chaque code et chaque fois que vous vous connectez avec sa [clé d’accès](./passkeys.md). Votre mot de passe maître, un kit normal ou la biométrie/clé d’accès l’ouvre. Un kit strict ne suffit pas.

- **y3p ne retient pas votre réponse.** Une seule réponse suffit uniquement pendant que vous modifiez l’entrée ou regardez ses versions antérieures, jusqu’à ce que vous les fermiez.
- **Avant de remplir,** y3p nomme l’entrée et le site web. Ne continuez que si les deux sont corrects. Le raccourci ne remplit jamais aussitôt une telle entrée : il ouvre le pop-up, où vous cliquez sur l’entrée.
- **Pour beaucoup d’entrées à la fois,** comme dans une exportation sans chiffrement, y3p vous interroge une seule fois. Ce fichier contient les secrets sans aucun verrou.
- **Il ne vous interroge pas** quand vous modifiez le nom ou le compte, ou supprimez l’entrée. Il le fait quand vous ajoutez un site web.

## Ce qui reste lisible {#readable}

Quand le coffre est ouvert : le nom, le compte, l’icône et les sites web, la date d’expiration d’un jeton, et la date de modification de chaque secret. Pour une clé d’accès, aussi le site web, le compte et la date de création. Pour les codes de récupération, combien ont été utilisés. Vous en avez besoin pour trouver l’entrée, et y3p pour la remplir. Ne mettez donc rien de secret dans le nom ni dans le compte.

## Ce contre quoi il ne protège pas {#limits}

- **Les anciens fichiers.** Les sauvegardes et exportations antérieures, les anciennes versions dans votre stockage et les appareils qui n’ont pas synchronisé depuis contiennent encore les secrets sans ce verrou.
- **Ce que quelqu’un a déjà vu avant.**
- **Un mot de passe maître facile.** Quiconque a votre coffre ouvert peut essayer des mots de passe sans limite. Le verrou n’est pas plus solide que [ce mot de passe](../security.md#master-password).
- **Un ancien mot de passe ou un kit normal en d’autres mains.** Avec un fichier du coffre de cette époque, il ouvre aussi ces entrées, même celles ajoutées plus tard. Seul [un nouveau coffre](./backup.md#someone-may-have-it) aide.
- **Quelqu’un qui peut utiliser votre biométrie ou votre clé d’accès.** Sur beaucoup d’ordinateurs, le code PIN de l’appareil suffit.
- **Les modifications.** Quiconque accède à votre coffre ouvert ne peut pas lire ces secrets, mais peut les remplacer ou les supprimer. Cette personne pourrait aussi modifier le nom ou les sites web. Regardez donc bien ce que y3p vous demande.
- **Les logiciels malveillants.** Ils peuvent lire ce que vous tapez, et les secrets quand vous ouvrez l’entrée.
- **Une entrée qui revient.** Si un appareil verrouille une entrée et qu’un autre la supprime définitivement, un troisième qui ignorait les deux peut la faire revenir sans le verrou.

Si vous perdez à la fois votre mot de passe maître et votre kit, personne ne peut ouvrir ces entrées non plus.
