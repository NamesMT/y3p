# Como ele protege você

Seu dispositivo criptografa seus itens antes de salvá-los ou sincronizá-los. O y3p nunca nos envia seu cofre, sua senha mestra nem seu kit.

[Do que ele não protege](./guide/limits.md) · [Relate um problema em privado](../../../SECURITY.md) (em inglês)

## Quem pode ver o quê? {#who-can-see-what}

| Alguém tem | O que pode fazer |
|---|---|
| **Um arquivo do seu armazenamento** | Não pode ler seus itens nem adivinhar sua senha: falta a [chave secreta](#master-password). |
| **Seu dispositivo, ou uma cópia do disco dele** | Não pode ler seus itens enquanto o cofre estiver bloqueado. Mas pode tentar adivinhar sua senha sem limite. |
| **Seu cofre enquanto está aberto** | Pode ler e alterar tudo. Só não pode ler os segredos com [bloqueio extra](./guide/extra-lock.md), mas pode substituí-los ou excluí-los. |
| **Um kit normal, e um backup ou um arquivo do seu armazenamento** | Pode ler tudo, sem sua senha. |
| **Um kit estrito, e um backup ou um arquivo do seu armazenamento** | Não pode ler seus itens sem a senha da época daquele arquivo. Mas pode tentar adivinhá-la sem limite. |

**Quem administra seu armazenamento** também vê seu endereço de internet (IP), quando você sincroniza, quantos dispositivos tem e o tamanho dos arquivos. Pode excluir arquivos, reter arquivos novos ou entregar arquivos antigos. O y3p avisa se faltar um arquivo ou se houver um mais antigo do que os que seus dispositivos conhecem. Não consegue avisar sobre um mais novo que eles ainda não conhecem. Cada dispositivo tem o cofre inteiro.

A [política de privacidade](./privacy.md) (em inglês) lista tudo o que é armazenado e enviado.

## Quem pode alterar o app? {#who-can-change-the-app}

- **A extensão carregada de uma pasta:** quem lhe entregou os arquivos e quem pode alterá-los no seu computador.
- **Uma extensão da Chrome Web Store:** quem a publica lá. O Chrome verifica a assinatura dela.
- **[O app web](./guide/web.md):** quem controla o servidor dele, toda vez que o app é atualizado. Uma cópia alterada poderia ler sua senha. O app não carrega scripts de outros sites.

Você pode [conferir os arquivos do app web](../../web/README.md#check-a-deployment) (em inglês) usando as somas de verificação divulgadas a cada publicação. O GitHub as mantém por 90 dias.

## Sua senha mestra e chave secreta {#master-password}

O **Argon2id** transforma sua senha mestra em uma chave. Cada tentativa precisa de 64 MiB de memória.

Cada cofre também tem uma **chave secreta** aleatória, e a senha não abre nada sem ela. Ela fica nos seus dispositivos, em um kit **estrito** e nos códigos de pareamento, mas nunca nos arquivos do seu armazenamento.

**Uma cópia do disco do seu dispositivo pode ter tanto o cofre criptografado quanto a chave secreta dele.** Então só sua senha mestra o protege; por isso, escolha uma longa, como 5 palavras aleatórias.

Um kit **normal** tem um código aleatório em vez disso, que abre o cofre sem a senha. [Guarde-o longe do seu backup](./guide/backup.md#save-your-kit).

## Seus itens {#entries}

Eles são criptografados com **XChaCha20-Poly1305**, com uma chave nova para cada arquivo. Se alguém sem a chave do cofre alterar um arquivo, o y3p percebe e o recusa.

[O início de cada arquivo](../../../spec/format.md#3-file-layout) (em inglês) não é criptografado. Ele tem IDs aleatórios, quantas vezes o dispositivo salvou, se há um kit normal e aproximadamente quando a senha ou o kit mudou pela última vez. Os arquivos crescem em etapas de 32 KiB, então o tamanho deles diz só aproximadamente quanto há neles.

## Quando dois dispositivos discordam {#two-devices}

Cada dispositivo grava só o próprio arquivo e lê os dos outros. Se dois dispositivos mudarem a mesma senha, o mesmo código, token ou nota, o y3p guarda as duas versões e as mostra a você. Se mudarem o mesmo nome, a mesma conta ou o mesmo site, só a alteração mais recente fica.

Um dispositivo que você remove não consegue voltar por conta própria, e o y3p só incorpora o que ele salvar depois se você disser que sim. Ele mantém o que já tem: depois de um roubo, mude também suas senhas importantes nos respectivos sites e configure de novo os códigos de dois fatores lá. [Todos os passos](./guide/sync.md#remove-a-device).

## Sites, QR codes e importações {#websites}

A extensão [preenche](./guide/fill.md) só quando você pede, só nos sites que você permitiu para aquele item, para sempre ou uma vez, e nunca em uma caixa de outro site que uma página exibe.

Ela só faz login com uma [chave de acesso](./guide/passkeys.md) depois que você clica em um botão no y3p, e só no site original ou em um [site relacionado](./guide/passkeys.md#related-origins) autorizado expressamente pelo original. Quem informa qual site está pedindo é o navegador, não a página. O site recebe uma assinatura, nunca a chave privada.

QR codes e arquivos de outros apps são lidos separados do resto, sem acesso à rede. Essa parte nunca recebe sua senha mestra nem um cofre aberto, e só vê seu kit se você o escanear ou abrir uma imagem dele.

## Como é verificado {#checked}

- Milhares de testes automatizados, inclusive em navegadores reais.
- As partes que leem cofres, códigos, imagens e arquivos de outros apps são testadas com dados aleatórios e danificados.
- Muitos dispositivos simulados alteram um cofre aleatoriamente em uma rede ruim. Nenhum valor salvo pode se perder.
- [Um segundo programa](../../../tools/second-reader/README.md) (em inglês), escrito só a partir do [formato público](../../../spec/README.md) (em inglês), precisa ler e gravar os mesmos bytes. Existem [arquivos de teste](../../../vectors/README.md) (em inglês) para o seu próprio programa.
- Modelos de IA de vários provedores revisam o código, separadamente uns dos outros.

**O que ainda falta:** uma auditoria feita por especialistas em segurança independentes. [Você pode ajudar](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it) (em inglês).

O formato é público, então seus dados não dependem deste app. Até o primeiro lançamento, ele ainda pode mudar. A partir daí, todo y3p mais novo abre os cofres anteriores.
