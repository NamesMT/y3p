# y3p dans Firefox

L’extension fonctionne aussi dans Firefox 153 ou une version plus récente, sur un ordinateur. Cette page ne dit que ce qui y change : pour le reste, suivez les [Premiers pas](./start.md). Sur un téléphone, utilisez l’[application web](./web.md).

## L’installer {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info L’extension n’est pas encore dans la boutique de Mozilla
En attendant, utilisez l’[application web](./web.md#install) dans Firefox. Vous pourrez ensuite synchroniser votre coffre avec l’extension.
:::

</div>

1. Ouvrez <a :href="$frontmatter.firefoxStore">la page de y3p sur addons.mozilla.org</a>. Regardez l’adresse : elle doit commencer par `https://addons.mozilla.org/`.
2. Cliquez sur **Ajouter à Firefox**, puis sur **Ajouter**.
3. Cliquez sur la pièce de puzzle dans la barre d’outils, puis sur la roue dentée à côté de y3p, et choisissez **Épingler à la barre d’outils**.
4. Cliquez sur le bouton y3p dans la barre d’outils, puis sur **Configurer y3p**, et [créez votre premier coffre](./start.md#first-run).

Firefox met y3p à jour tout seul.

::: warning Ne supprimez jamais y3p
Si vous supprimez l’extension de Firefox, cela efface vos coffres et tout ce que y3p a dans ce navigateur. [Exportez d’abord une sauvegarde](./backup.md#export).
:::

## Ce que Firefox vous demande {#permissions}

- **À l’installation,** Firefox indique que y3p peut ajouter des données dans le presse-papiers, ce qu’il lui faut pour copier, et qu’il n’a pas besoin de collecter de données.
- **Quand vous configurez la [synchronisation](./sync.md),** Firefox demande si y3p peut accéder à l’adresse de votre stockage, et s’il peut collecter des informations d’authentification et des données personnelles. Pour Google Drive et OneDrive, il ne pose que la seconde question.
- **Quand vous activez [Fonctionner sur tous les sites](./passkeys.md#before),** Firefox demande l’accès à tous les sites web.
- **Quand vous scannez avec la caméra,** Firefox demande si y3p peut l’utiliser.

Firefox emploie ces mots dès que des données quittent le navigateur, même si elles vont sur votre propre serveur. **Nous n’en recevons rien.** y3p envoie votre coffre chiffré, et seulement au stockage que vous avez choisi. Cliquez sur **Autoriser**, sinon y3p ne peut pas synchroniser.

Pour retirer une autorisation, ouvrez `about:addons`, choisissez y3p, puis **Autorisations et données**. Sans elles, y3p ne synchronise plus jusqu’à ce que vous les accordiez à nouveau. Quand vous arrêtez de synchroniser le dernier coffre, y3p les rend de lui-même.

## Ce qui change par rapport à Chrome {#differences}

- **Pas de déverrouillage par biométrie ou clé d’accès.** Firefox ne le propose pas encore aux extensions : vous saisissez donc votre mot de passe maître. L’[application web le peut](./start.md#passkey).
- **Les [clés d’accès pour les sites web](./passkeys.md) demandent plus de clics.** Sans **Fonctionner sur tous les sites**, rouvrez y3p à chaque chargement de la page. Les demandes qu’un site web fait pendant le chargement nécessitent ce réglage, et les cadres de connexion d’un autre site web dans une page ne fonctionnent pas du tout.
- **Pas de fenêtres privées.** y3p n’y fonctionne pas, ni si Firefox est réglé pour ne jamais conserver l’historique.
- **Les sauvegardes vont dans vos téléchargements.** Choisissez ensuite le fichier une nouvelle fois, pour que y3p puisse le vérifier. Il ne compte qu’à ce moment-là.
- **D’autres touches pour remplir :** ouvrez `about:addons`, cliquez sur la roue dentée et choisissez **Gérer les raccourcis d’extensions**.
- **Pages où y3p ne peut pas remplir :** celles de Firefox lui-même et certaines de Mozilla, comme addons.mozilla.org. Copiez plutôt.
- **Moins de protection contre les fichiers malveillants.** Une partie séparée de y3p lit les images et les fichiers que vous importez. Dans Chrome, le navigateur la coupe du réseau et de vos coffres. Dans Firefox, y3p le fait lui-même, et c’est moins solide. N’importez que des fichiers auxquels vous faites confiance.
