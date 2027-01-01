# Importação e exportação

## Importe de outro app {#apps}

Abra **Configurações → Importação e exportação → Importar de outro app**.

- **No celular,** clique na engrenagem no topo e escolha **Importação e exportação** na lista.
- **Em uma tela larga,** você também pode clicar em **Importar** ao lado do campo de pesquisa.
- **No pop-up da extensão,** clique em **Abrir a página completa** primeiro.

Você vê uma lista antes que qualquer coisa seja salva. Ela indica o que o y3p não consegue importar, como códigos que contam os usos (HOTP) e os do Steam. Mantenha o outro app para esses.

### Google Authenticator {#google-authenticator}

1. No celular, abra o menu do app, **Transferir contas**, **Exportar contas**. Escolha no máximo 3 contas por vez: assim fica mais fácil ler os QR codes.
2. No y3p, escolha **Google Authenticator**, depois **Ligar câmera**, e permita o uso da câmera.
3. Segure o celular na frente da câmera, a uma distância de 15 a 25 cm. Se houver vários QR codes, mostre um depois do outro.

**O y3p está no mesmo celular?** Tire uma captura de tela de cada QR code, se o celular permitir, e clique em **Abrir ou colar uma imagem**. Ou importe em um computador e [sincronize](./sync.md).

### 2FAS {#2fas}

1. No celular, abra **Configurações**, **Backup 2FAS** e exporte um arquivo, de preferência com senha. Traga-o para o dispositivo com o y3p.
2. No y3p, escolha **2FAS**, depois **Abrir o arquivo**. Se ele tiver uma senha, digite-a e clique em **Abrir**.

### authenticator.cc {#authenticator-cc}

1. Nessa extensão, abra **Configurações**, **Backup** e baixe um arquivo. Se você definiu uma senha lá, escolha o arquivo com senha.
2. No y3p, escolha **authenticator.cc**, depois **Abrir o arquivo**.

O download sem senha costuma ser um arquivo de texto, que não consegue conter chaves hexadecimais. Se o y3p indicar esses itens como não importados, defina uma senha nessa extensão e use o arquivo com senha.

### Bitwarden {#bitwarden}

1. No app da web do Bitwarden, abra **Configurações**, **Exportação**. A extensão e o app para computador também conseguem exportar.
2. Escolha o formato **.json (Encrypted)** e o tipo **Protegida por senha**, e digite uma senha nova para o arquivo.
3. No y3p, escolha **Bitwarden**, depois **Abrir o arquivo**. Digite a senha do arquivo e clique em **Abrir**.

**Restrita à conta** é o tipo errado: só a sua conta do Bitwarden consegue abrir um arquivo assim. O y3p também lê **.json** e **.csv**, mas esses não são criptografados: exclua-os logo. Dos dois, **.json** é melhor: o arquivo CSV só tem credenciais e anotações, sem chaves de acesso, senhas anteriores e regras dos sites. O y3p não consegue abrir **.zip**.

O JSON traz chaves de acesso que usam ES256 em P-256. A primeira fica junto com a credencial dela, mesmo que não tenha senha. Cada chave de acesso adicional vira um item separado. Um código de uso único também ganha um item próprio se houver uma senha ou uma chave de acesso. As notas também vêm e, do JSON, as senhas anteriores. As credenciais arquivadas ficam na lista, sem estar escolhidas no início.

| No Bitwarden | No y3p |
|---|---|
| Site com a regra **Domínio base** | Este endereço e seus subdomínios |
| **Servidor**, **Começa com** ou **Exato**, ou nenhuma regra própria | Só este endereço. O y3p olha o servidor, não o caminho |
| **Expressão regular** ou **Nunca** | Fica de fora |

Um site sem regra própria segue o seu padrão no Bitwarden, que não está no arquivo.

**Isto fica no Bitwarden:** chaves de acesso que o y3p não consegue ler, campos personalizados, cartões, identidades, anotações seguras, chaves SSH, arquivos anexados e códigos do Steam. A lista indica cada item em que falta algo. Ela também diz se havia pastas ou coleções. Os favoritos e o pedido da senha mestra antes de abrir um item também não são importados.

**Uma organização compartilha credenciais com você?** Elas não estão na exportação do seu próprio cofre. A organização tem uma exportação própria.

### Confira seus códigos {#check-your-codes}

1. Confira a lista e clique em **Importar**. O botão também diz quantos códigos são.
2. Clique em **Exportar um backup** e [salve o arquivo criptografado](./backup.md#export). Até lá, os novos códigos estão só neste dispositivo.
3. Abra **Códigos** e compare alguns com o outro app. Os dois precisam mostrar o mesmo código ao mesmo tempo.
4. Se nada ficou de fora, exclua o arquivo de exportação e todas as imagens dos QR codes, também da lixeira e de qualquer nuvem que os tenha copiado. Qualquer pessoa que os tenha pode gerar seus códigos.

**Mantenha o outro app**, com os códigos nele.

::: warning Algo ficou de fora?
Então o arquivo de exportação ou uma imagem pode ser a única cópia disso. Guarde em um lugar seguro e exclua só quando não precisar mais.
:::

## Senhas de um arquivo CSV {#csv}

**Um arquivo CSV não é criptografado.** Qualquer pessoa que o tenha pode ler suas senhas. Não o salve em uma pasta sincronizada ou compartilhada.

1. No outro navegador ou app, exporte as senhas como CSV. No Chrome, isso fica em `chrome://password-manager/settings`.
2. No y3p, abra [a importação](#apps), escolha **Senhas (CSV)** e depois **Abrir o arquivo**.
3. Confira a lista e clique em **Importar**. O botão também diz quantos itens são.
4. Clique em **Exportar um backup** e [salve o arquivo criptografado](./backup.md#export).
5. Faça login em alguns sites com as novas senhas.
6. Se algo ficou de fora, copie o que você precisa do arquivo CSV: ele pode ser a única cópia. Depois exclua o arquivo, também da lixeira.

O y3p lê os arquivos do Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane e Proton Pass. Para outro app, a primeira linha precisa ter estes nomes de colunas: `password`, e um nome ou um site. Para o Bitwarden, [o arquivo JSON](#bitwarden) é melhor.

| No y3p | Coluna no arquivo |
|---|---|
| Senha | `password` |
| Nome | `name` ou `title` |
| Site | `url` ou `website` |
| Conta | `username`, ou `email` se `username` estiver vazio |
| Notas | `note`, `notes` ou `extra` |
| Um código, como item próprio | `otpauth`, `totp` ou `otpsecret`, com um link de configuração |

**Nada mais do arquivo é importado**, como pastas e cartões de crédito. A lista avisa sobre essas colunas. Ela também indica os itens sem senha e os sites que o y3p não consegue importar, como os que usam `http`.

## Um arquivo do y3p {#json}

O arquivo JSON de [**Exportar sem criptografia**](#move-out) pode voltar. Abra [a importação](#apps), escolha **y3p (JSON)** e depois **Abrir o arquivo**. O arquivo não é criptografado: exclua-o quando não precisar mais.

**O JSON não preserva os bloqueios extras.** Depois de importar, [adicione o bloqueio extra](./extra-lock.md) de novo a cada item que precisar dele. Para manter os bloqueios, restaure um backup criptografado em vez disso.

As versões anteriores também voltam, mas com a data da importação. O que estava na lixeira aparece na lista e não vem selecionado de início.

O arquivo não tem kit nem dispositivos. Para recuperar um cofre inteiro, [restaure um backup criptografado](./backup.md#restore).

## Um único QR code {#qr-code}

- **Em um site, com a extensão:** abra o pop-up lá e clique em **Procurar um QR code nesta página**.
- **Em papel ou em outra tela:** em **Códigos**, clique no botão com o sinal de mais **Adicionar um código**, depois em **Ler um QR code** e **Usar a câmera**. A partir do pop-up, isso abre a página completa.
- **No celular que você está segurando:** tire uma captura de tela. Clique em **Adicionar um código**, **Ler um QR code** e **Abrir uma imagem**.

Depois clique em **Salvar**. Exclua a captura de tela quando o código funcionar.

## Migre para outro app {#move-out}

::: warning Esses arquivos não são criptografados
Qualquer pessoa que obtiver um deles pode lê-lo. Não o salve em uma pasta sincronizada ou compartilhada. Nenhum deles é um backup: só [um backup criptografado](./backup.md#export) traz de volta um cofre com o kit e os dispositivos.
:::

| Escolha | Contém | Não contém |
|---|---|---|
| **Tudo, em JSON** | Senhas, chaves de acesso, códigos, códigos de recuperação, tokens, notas, versões anteriores e a lixeira | O kit, os dispositivos e os bloqueios extras |
| **Só as senhas, em CSV** | Senhas com nomes, contas, sites e notas | Chaves de acesso, códigos, códigos de recuperação, tokens, versões anteriores e a lixeira |
| **Só os códigos, como links de configuração** | Um link `otpauth://` para cada código, com o nome e a conta dele | Todo o resto, inclusive notas e sites |

1. Abra **Configurações → Importação e exportação → Exportar sem criptografia**.
2. Escolha uma das três opções, digite sua senha mestra e clique em **Continuar**.
3. Leia o que o arquivo vai conter e clique em **Salvar sem criptografia**.
4. Abra o arquivo no outro app. Assim que tudo estiver lá, exclua o arquivo, também da lixeira.

**O arquivo CSV** serve para a maioria dos gerenciadores de senhas e navegadores, como Bitwarden, 1Password, Chrome e Firefox. Se o outro app perguntar de onde vem o arquivo, escolha Chrome. Um item com vários sites vira um item para cada site.

**Os links de configuração** são um texto que muitos apps autenticadores conseguem ler. **O arquivo JSON** pode [voltar para o y3p](#json), e o [formato](../../../../spec/export.md) (em inglês) dele está documentado para outros programas.
