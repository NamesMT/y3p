# L’application web

[web.y3p.app](https://web.y3p.app) fonctionne dans Chrome 157, Firefox 151, Safari 26 ou une version plus récente, y compris hors ligne. Elle peut se synchroniser avec l’[extension](./start.md#choose-an-app). Seule l’extension peut remplir les sites web ou vous y connecter avec des [clés d’accès](./passkeys.md), et votre navigateur risque moins de supprimer un coffre qui s’y trouve. [Qui peut modifier l’application ?](../security.md#who-can-change-the-app) explique ce qui change d’autre.

## Installer y3p {#install}

::: warning Sur un iPhone ou un iPad, ou dans Safari sur un Mac, installez-la avant de créer un coffre
Dans le navigateur, votre coffre peut être supprimé après 7 jours sans visite. L’application installée n’a pas cette limite, mais elle est vide au départ.
:::

Ouvrez [web.y3p.app](https://web.y3p.app), puis :

| Où | Comment |
|---|---|
| **iPhone ou iPad** | Choisissez **Partager → Sur l’écran d’accueil** |
| **Safari sur un Mac** | Choisissez **Fichier → Ajouter au Dock** |
| **Autres navigateurs** | Cliquez sur **Installer comme PWA** sur la première page, ou cherchez « Installer » ou « Ajouter à l’écran d’accueil » dans le menu du navigateur |

Ouvrez maintenant y3p depuis sa nouvelle icône, et [créez votre premier coffre](./start.md#first-run). Si vous en avez déjà un, [restaurez une sauvegarde](./backup.md#restore) ou rejoignez un coffre synchronisé, [avec un autre appareil](./sync.md#another-device) ou [sans autre appareil](./sync.md#no-device-left).

Si votre navigateur ne peut pas l’installer, y3p fonctionne aussi dans un onglet. Une sauvegarde compte alors encore plus.

## Garder votre coffre {#keep-your-vault}

Votre navigateur peut supprimer tout ce qu’un site web enregistre, par exemple quand l’espace vient à manquer ou quand vous effacez vos données de navigation. Votre mot de passe maître seul ne suffit pas à récupérer un coffre.

y3p affiche donc **Ce navigateur peut supprimer ce coffre** jusqu’à ce que l’une de ces conditions soit remplie :

- Vous avez enregistré votre kit de récupération, et y3p a vérifié votre [sauvegarde](./backup.md#export). Dans Firefox et Safari, sélectionnez à nouveau le fichier téléchargé pour que y3p puisse le vérifier.
- Vous [synchronisez](./sync.md), et y3p a vérifié que votre kit enregistré ouvre la copie synchronisée, ou un autre appareil a aussi le coffre.

**Votre coffre a disparu ?** Sur la première page, choisissez [**Restaurer une sauvegarde**](./backup.md#restore). Si vous le synchronisiez, choisissez **Rejoindre un coffre synchronisé**, [avec un autre appareil](./sync.md#another-device) ou [sans autre appareil](./sync.md#no-device-left).

## Pendant que vous travaillez {#while-you-work}

- Déverrouillez chaque onglet séparément.
- Recharger un onglet le verrouille.
- y3p ne peut effacer le presse-papiers que tant que l’onglet depuis lequel vous avez copié reste ouvert, et souvent seulement lorsque vous y revenez.
- Lorsqu’une nouvelle version est prête, **Mettre à jour** enregistre les formulaires ouverts comme brouillons et verrouille vos coffres.

## Synchronisation {#sync}

La [synchronisation](./sync.md) fonctionne comme dans l’extension, avec ces différences :

- **Un serveur y3p** autorise l’application web par défaut. Si vous avez modifié `--origins`, incluez `https://web.y3p.app`.
- **Google Drive et OneDrive** vous demandent de vous reconnecter environ une fois par heure, chacun dans sa propre fenêtre. Tant que vous ne l’avez pas fait, les modifications restent sur cet appareil. Sur un iPhone, la connexion depuis l’application de l’écran d’accueil peut échouer. Un serveur y3p ou S3 y fonctionne sans cette fenêtre.
- **Stockage compatible S3** nécessite cette règle CORS sur le bucket. Vous avez toujours besoin de votre clé.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
