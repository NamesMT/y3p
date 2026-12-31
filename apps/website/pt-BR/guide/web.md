# O app web

[web.y3p.app](https://web.y3p.app) funciona no Chrome 157, no Firefox 151 e no Safari 26, ou em versões mais recentes, também offline. Ele pode sincronizar com a [extensão](./start.md#choose-an-app). Só a extensão consegue preencher sites ou entrar neles com [chaves de acesso](./passkeys.md), e é menos provável que seu navegador exclua um cofre nela. [Quem pode alterar o app?](../security.md#who-can-change-the-app) diz o que mais é diferente.

## Instale o y3p {#install}

::: warning No iPhone ou iPad, ou no Safari no Mac, instale-o antes de criar um cofre
No navegador, seu cofre pode ser excluído após 7 dias sem uma visita. O app instalado não tem esse limite, mas começa vazio.
:::

Abra [web.y3p.app](https://web.y3p.app) e depois:

| Onde | Como |
|---|---|
| **iPhone ou iPad** | Escolha **Compartilhar → Adicionar à Tela de Início** |
| **Safari no Mac** | Escolha **Arquivo → Adicionar ao Dock** |
| **Outros navegadores** | Clique em **Instalar como PWA** na primeira página ou procure “Instalar” ou “Adicionar à tela inicial” no menu do navegador |

Agora abra o y3p pelo novo ícone dele e [crie seu primeiro cofre](./start.md#first-run). Se você já tiver um, [restaure um backup](./backup.md#restore) ou entre em um cofre sincronizado, [com outro dispositivo](./sync.md#another-device) ou [sem nenhum](./sync.md#no-device-left).

Se seu navegador não conseguir instalá-lo, o y3p também funciona em uma guia. Nesse caso, um backup é ainda mais importante.

## Mantenha seu cofre {#keep-your-vault}

Seu navegador pode excluir tudo o que um site salva, por exemplo quando falta espaço ou quando você limpa os dados de navegação. Sua senha mestra sozinha não consegue recuperar um cofre.

Por isso, o y3p mostra **Este navegador pode excluir este cofre** até que uma destas condições seja cumprida:

- Você salvou seu kit de recuperação e o y3p verificou seu [backup](./backup.md#export). No Firefox e no Safari, escolha novamente o arquivo baixado para o y3p poder verificá-lo.
- Você [sincroniza](./sync.md), e o y3p verificou que o kit salvo abre a cópia sincronizada, ou outro dispositivo também tem o cofre.

**Seu cofre sumiu?** Na primeira página, escolha [**Restaurar um backup**](./backup.md#restore). Se você o sincronizava, escolha **Entrar em um cofre sincronizado**, [com outro dispositivo](./sync.md#another-device) ou [sem nenhum](./sync.md#no-device-left).

## Enquanto você trabalha {#while-you-work}

- Desbloqueie cada guia separadamente.
- Recarregar uma guia a bloqueia.
- O y3p só consegue limpar a área de transferência enquanto a guia da qual você copiou estiver aberta e, muitas vezes, só quando você volta a ela.
- Quando uma nova versão estiver pronta, **Atualizar** salva os formulários abertos como rascunhos e bloqueia seus cofres.

## Sincronização {#sync}

A [sincronização](./sync.md) funciona como na extensão, com estas diferenças:

- **Um servidor y3p** permite o app web por padrão. Se você alterou `--origins`, inclua `https://web.y3p.app`.
- **O Google Drive e o OneDrive** pedem que você faça login novamente cerca de uma vez por hora, cada um na própria janela. Até você fazer login, as alterações ficam neste dispositivo. No iPhone, fazer login a partir do app da Tela de Início pode falhar. Um servidor y3p ou S3 funciona lá sem essa janela.
- **Armazenamento compatível com S3** precisa desta regra CORS no bucket. Você ainda precisa da sua chave.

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
