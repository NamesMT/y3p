# Primeiros passos

## Escolha um app {#choose-an-app}

| App | Para quem é |
|---|---|
| **Extensão do Chrome** | [Chrome 157](../../../../docs/chrome-versions.md "O Chrome 150 a 156 também funciona, com menos recursos. Por exemplo, o y3p não consegue limpar sozinho da área de transferência as senhas copiadas.") ou mais recente no computador. Ela consegue [preencher sites](./fill.md) e [entrar com chaves de acesso](./passkeys.md), e é menos provável que o Chrome exclua seu cofre nela. [Instale-a](#install) |
| **App web** | Uma alternativa rápida para todas as plataformas, no celular e no computador. No iPhone ou iPad, ou no Safari no Mac, instale-o **antes** de criar um cofre. [Instale o app web](./web.md#install) |

**Firefox no computador?** Também existe uma extensão para ele: [y3p no Firefox](./firefox.md) diz em que ponto ela está e o que muda.

**Já tem um cofre?** Baixe o app primeiro. Depois, na primeira página dele, escolha:

- **Restaurar um backup**, se você tiver um arquivo de backup e o kit dele. [Como restaurar](./backup.md#restore)
- **Entrar em um cofre sincronizado**, se você o sincroniza. [Com outro dispositivo](./sync.md#another-device), ou [sem nenhum](./sync.md#no-device-left)

## Instale pela Chrome Web Store {#install}

1. Abra [a página do y3p na Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Confira o endereço: ele precisa começar com `https://chromewebstore.google.com/` e terminar com `jdinbnhdmjdijmhglhphihcplkpapakl`.
2. Clique em **Usar no Chrome** e confirme.
3. Clique na peça de quebra-cabeça na barra de ferramentas e fixe o y3p.
4. Clique no botão do y3p na barra de ferramentas e depois em **Configurar o y3p**. A primeira página é aberta.

O Chrome atualiza o y3p sozinho.

::: warning Nunca remova o y3p
Remover a extensão do Chrome exclui seus cofres e tudo o mais que o y3p tem neste navegador. [Exporte um backup](./backup.md#export) antes.
:::

## Carregue-a a partir de uma pasta {#load-it-from-a-folder}

Você só precisa disto para uma versão que não está na loja, ou para uma que você mesmo criou. Nesse caso, é você quem atualiza o y3p. Baixe `y3p-extension-<version>.zip` nas [versões do y3p](https://github.com/NamesMT/y3p/releases), ou [crie-o você mesmo](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md) (em inglês).

1. Descompacte o zip em um lugar definitivo, como `C:\y3p` no Windows. O Chrome lê os arquivos de lá sempre que é iniciado.
2. Abra `chrome://extensions` e ative o **Modo do desenvolvedor** no canto superior direito. Deixe-o ativado: sem ele, o Chrome desativa o y3p.
3. Clique em **Carregar sem compactação** e escolha a pasta que contém `manifest.json`.
4. Confira o ID abaixo do nome “y3p authenticator - oficial”. Ele precisa ser `jdinbnhdmjdijmhglhphihcplkpapakl`. Ele é o mesmo onde quer que a pasta esteja, e seus cofres pertencem a ele.
5. Clique na peça de quebra-cabeça na barra de ferramentas e fixe o y3p.
6. Clique no botão do y3p na barra de ferramentas e depois em **Configurar o y3p**. A primeira página é aberta.

## Crie seu primeiro cofre {#first-run}

Daqui em diante, a extensão e o app web são iguais.

1. Escolha uma aparência e clique em **Criar um cofre**.
2. Dê um nome ao cofre e a este dispositivo.
3. Clique em **Sugerir 5 palavras aleatórias**, anote as palavras e digite-as mais uma vez. Ou digite duas vezes uma senha mestra sua, com pelo menos 8 caracteres. **Ninguém pode redefini-la.**
4. Para manter códigos e senhas separados, ative **Criar em seguida um cofre separado para senhas**. Esse cofre precisa de outra senha e do próprio kit e backup.
5. Clique em **Criar cofre**.

## Salve seu kit {#save-your-kit}

Um kit de recuperação é um código no papel. Sem ele, um backup só abre neste dispositivo, mesmo se você souber sua senha mestra.

1. Escolha **Normal** ou **Estrito** e clique em **Mostrar meu kit**. Um kit normal ajuda se você esquecer sua senha. Um estrito sempre precisa também da senha. [Compare os dois](./backup.md#save-your-kit)
2. Clique em **Imprimir kit** ou anote o código.
3. Clique em **Já salvei**, digite o grupo que o y3p pedir e clique em **Confirmar**.

## Desbloquear com biometria/chave de acesso {#passkey}

O app web e a extensão do Chrome também podem ser desbloqueados com biometria ou uma chave de acesso. Sua impressão digital, seu rosto ou um PIN passam a bastar. A chave de acesso pode ficar, por exemplo, no Windows Hello, no Gerenciador de Senhas do Google ou nas Chaves do iCloud, ou em uma chave de segurança.

Esta chave de acesso abre apenas o y3p. As [chaves de acesso para sites](./passkeys.md) são outras: o y3p as guarda no cofre e faz login em sites com elas.

1. Abra **Configurações**, depois **Desbloqueio**, e ative **Desbloquear com biometria/chave de acesso**.
2. Digite sua senha mestra e clique em **Ativar**. O navegador pergunta onde salvar a chave de acesso e pede sua impressão digital, seu rosto ou seu PIN.

- **Quem puder desbloquear seu dispositivo poderá abrir o cofre,** inclusive os itens com o [bloqueio extra](./extra-lock.md). Deixe isso desativado se outras pessoas souberem o PIN do dispositivo ou da chave de acesso, ou tiverem uma impressão digital salva nele.
- O y3p continua pedindo sua senha mestra de tempos em tempos para que você não se esqueça dela.
- Isso vale para um cofre em um dispositivo. Uma nova senha mestra desativa a opção.
- Se você desativar, uma chave de acesso chamada “y3p” pode continuar no seu gerenciador de senhas. Ela não abre mais nada, e você pode excluí-la por lá.

É preciso um navegador e um sistema recentes, e nem todo lugar para chaves de acesso consegue fazer isso. Se o seu não conseguir, o y3p avisa e você pode escolher outro.

## Adicione seu primeiro item {#first-entry}

1. Clique no botão com o sinal de mais ao lado do campo de pesquisa.
2. Digite um **Nome** e a **Chave de configuração** que o site mostra.
3. Clique em **Salvar**.

Você também pode [escanear um QR code](./import.md#qr-code) ou [trazer seus códigos e senhas de outro app](./import.md). Para uma senha, abra **Senhas** primeiro.

Para copiar um item, clique nele no pop-up da extensão ou toque nele na lista no celular. Em uma janela larga, clique nele e depois em **Copiar**.

## Salve os códigos de recuperação de um site {#recovery-codes}

Muitos sites dão códigos para entrar sem a sua segunda etapa. Guarde-os com o item:

1. Abra o item na página inteira e clique em **Editar** e depois em **Adicionar códigos de recuperação**.
2. Cole os códigos, um por linha. Se eles vieram com números ou em colunas, clique em **Remover números e separar colunas**.
3. Clique em **Salvar**.

Para ver e copiar os códigos, clique em **Mostrar** abaixo de **Códigos de recuperação**. Marque **Usado** ao lado de cada código que você usou.

**Guarde também uma cópia em outro lugar,** por exemplo em papel. Se você perder seu cofre, os códigos que só estão nele não vão ajudar. Eles não são o seu [kit de recuperação](./backup.md#save-your-kit), que abre o y3p.

## Faça um backup {#make-a-backup}

[Exporte um backup](./backup.md#export) agora, antes de depender do y3p. Você concluiu quando aparecer **Backup salvo**. Guarde o arquivo e o kit em lugares diferentes, longe deste dispositivo.

Depois, você pode [configurar a sincronização](./sync.md).

## Mude mais opções {#advanced}

Em **Configurações → Avançado** fica o que a maioria das pessoas nunca precisa mudar:

- **Espera até os botões de chave de acesso funcionarem:** meio segundo no início. Evita que um clique destinado ao site responda ao y3p por acidente. Só na extensão.
- **Ocultar senhas exibidas após:** 30 segundos no início. Vale também para os códigos, tokens e notas que você exibir.
- **Lembrar minha senha mestra:** a cada 7 dias no início. Vale se você desbloqueia com biometria/chave de acesso.
- **Limpar itens copiados após:** no app web. Na extensão, fica em **Preenchimento**.

## Atualize a extensão {#update}

O Chrome atualiza a extensão da loja sozinho. Só se você a carregou a partir de uma pasta:

::: warning Nunca clique em Remover
**Remover** no Chrome exclui seus cofres e tudo o mais que o y3p tem neste computador.
:::

1. [Exporte um backup](./backup.md#export).
2. Substitua os arquivos na pasta do y3p pelos da nova [versão](https://github.com/NamesMT/y3p/releases).
3. Abra `chrome://extensions` e clique na seta circular no cartão do y3p.
