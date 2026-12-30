# Sincronização

Seus dispositivos compartilham um cofre por meio de um lugar que você escolhe. Cada um tem o cofre inteiro.

**Perdeu um dispositivo?** [Remova-o](#remove-a-device). **Não restou nenhum dispositivo?** [Recupere seu cofre](#no-device-left).

::: warning Sincronização não é backup
O que você exclui vai para todos os lugares, e um armazenamento pode perder arquivos. Guarde também um [kit de recuperação e um arquivo de backup](./backup.md).
:::

## Escolha onde sincronizar {#where}

| Lugar | Do que você precisa | Se perder todos os dispositivos, você precisa do seu kit e |
|---|---|---|
| **Um servidor y3p** | Um convite do dono dele, ou o [seu próprio servidor](../server.md) (em inglês) | Um código de dispositivo do dono dele |
| **Armazenamento compatível com S3** | Um bucket e uma chave que só tenha acesso a este bucket | Endereço, região, bucket, pasta e uma chave |
| **Google Drive** | Uma conta Google | A mesma conta |
| **OneDrive** | Uma conta Microsoft | A mesma conta |

Para o S3, anote essas configurações agora e guarde-as longe dos seus dispositivos.

Quem administra o lugar não consegue ler seu cofre. Mas pode ver quando e de onde você sincroniza, quantos dispositivos tem e o tamanho dos arquivos.

**Com o app web,** veja primeiro [o que é diferente lá](./web.md#sync): o S3 precisa de uma regra CORS, e fazer login no Google ou na Microsoft pode falhar no iPhone. Um y3p compilado por você mesmo só oferece Google Drive e OneDrive se você usar seus próprios IDs de cliente.

## Conecte seu primeiro dispositivo {#first-device}

1. Abra **Configurações → Sincronização** e clique em **Configurar sincronização**.
2. Escolha o lugar, clique em **Continuar** e preencha o que ele pedir.
3. Clique em **Conectar**. Se o Chrome perguntar se o y3p pode acessar o endereço, permita. Para Google Drive ou OneDrive, o botão é **Conectar o Google Drive** ou **Conectar o OneDrive**: faça login e deixe o y3p usar os próprios arquivos dele lá.
4. Espere aparecer **Conectado**. Só então o cofre foi enviado e lido de volta pelo y3p.

Cada cofre é sincronizado separadamente.

## Adicione outro dispositivo {#another-device}

**No primeiro dispositivo**

1. Clique em **Adicionar outro dispositivo**, ou, mais tarde, em **Configurações → Sincronização → Adicionar um dispositivo**.
2. Envie o **Código de pareamento** para você mesmo ou salve-o como arquivo.
3. Deixe a **senha de pareamento** na tela. **Nunca a envie**, nem para você mesmo.

**No novo dispositivo**

1. Clique em **Entrar em um cofre sincronizado** na primeira página ou em **Configurações → Gerenciar cofres**.
2. Escolha **Com outro dispositivo**. Informe o código e a senha de pareamento e clique em **Continuar**.
3. Confira o endereço ou a conta que o y3p mostra: só continue se você os conhecer. Digite a senha mestra do cofre e clique em **Entrar**.

**Um código de um servidor y3p** funciona uma vez, por 10 minutos. **Um código para o S3 não expira sozinho**, e contém a chave do seu armazenamento: exclua a mensagem ou o arquivo quando terminar. **Um código para o Google Drive ou o OneDrive** não contém login: o novo dispositivo faz login na mesma conta.

## Confira se funciona {#check}

O y3p sincroniza enquanto o cofre está desbloqueado e o y3p está visível, não em uma guia em segundo plano. Espere até que a linha abaixo do nome do cofre comece com **Sincronizado**. Se essa linha for um botão, clique nele: o y3p precisa de você.

**Configurações → Sincronização** diz quando o cofre foi sincronizado pela última vez e, se não estiver funcionando agora, por quê. Até funcionar de novo, suas alterações ficam neste dispositivo.

**Depois que você muda a senha mestra ou o kit,** seus outros dispositivos pedem a nova senha ou o novo kit. Até que você os digite lá, a senha ou o kit antigos ainda abrem o cofre naquele dispositivo.

**Se dois dispositivos tiverem o mesmo nome,** renomeie um em **Configurações → Sincronização**. Isso também acontece depois que você copia um computador ou o perfil do navegador dele. Se você não copiou nada nem adicionou nenhum dispositivo, outra pessoa pode ter seu cofre: [remova esse dispositivo](#remove-a-device).

**Apareceu uma nova senha, um novo kit ou um novo dispositivo que não veio de você?** Outra pessoa pode estar com um dos seus dispositivos. [Remova cada um](#remove-a-device) que você não conhece ou não tem mais, defina outra senha mestra imediatamente e leia [o que mais fazer](./backup.md#someone-may-have-it).

## Não restou nenhum dispositivo? {#no-device-left}

Você precisa do **kit de recuperação mais recente** do cofre. Um kit normal basta para abri-lo. **Um kit estrito precisa também da senha mestra atual**, mas um kit estrito mais antigo também funciona. A senha sem um kit não basta.

1. Tenha em mãos o que a [tabela acima](#where) diz para o seu armazenamento. Para um servidor y3p, peça ao dono dele o [código de dispositivo](../server.md#commands) (em inglês) quando estiver no passo 3: ele funciona uma vez, por 10 minutos.
2. [Instale o y3p](./start.md) em um novo dispositivo. Na primeira página, clique em **Entrar em um cofre sincronizado**.
3. Escolha **Com o kit de recuperação** e clique em **Continuar**. Escolha onde o cofre está, preencha o que o y3p pedir ou faça login e clique em **Continuar** novamente.
4. Digite o **Código do kit** e clique em **Entrar**. Com um kit estrito, o y3p pede então a senha mestra também.
5. Se você esqueceu a senha mestra, bloqueie o cofre e clique em **Usar o código do kit de recuperação** na tela de bloqueio. Com um kit normal, o y3p pede depois uma nova senha.
6. [Remova o dispositivo perdido](#remove-a-device).

Você também pode [restaurar um backup](./backup.md#restore), com o kit da época dele.

## Remova um dispositivo perdido ou roubado {#remove-a-device}

::: warning Removê-lo não exclui o que ele tem
Quem o tiver pode tentar adivinhar sua senha mestra sem limite. Mude suas senhas importantes nos respectivos sites e configure de novo os códigos de dois fatores lá.
:::

1. Em outro dispositivo, abra **Configurações → Sincronização → Dispositivos**. Clique em **Remover** ao lado do perdido.
2. Escolha **Foi perdido ou roubado** e clique em **Remover**.
3. Encerre o acesso dele ao seu armazenamento, como abaixo. Até lá, ele ainda pode alterar ou excluir os arquivos lá, e quem abrir o cofre nele pode ler o que for novo.
4. Se alguém pode saber sua senha mestra, ou se o cofre estava aberto no dispositivo, [copie tudo para um novo cofre](./backup.md#someone-may-have-it).

| Lugar | O que fazer |
|---|---|
| **Um servidor y3p** | Nada mais: o acesso dele terminou. Se um ladrão removeu seus dispositivos primeiro, o dono pode [encerrar todo o acesso](../server.md#commands) (em inglês). Depois [conecte cada um dos seus dispositivos novamente](../server.md#connect-a-device-again) (em inglês), com seu kit. |
| **Armazenamento compatível com S3** | Crie uma nova chave lá e [informe-a ao y3p](#another-storage-or-a-new-key). Exclua a chave antiga imediatamente. |
| **Google Drive, OneDrive** | Desconecte o dispositivo na sua conta do [Google](https://myaccount.google.com/device-activity) ou da [Microsoft](https://account.microsoft.com/devices) e mude a senha lá. Ou [mova o cofre](#another-storage-or-a-new-key) para um servidor y3p ou S3. |

## Google Drive e OneDrive {#google-drive-and-onedrive}

O y3p cria a pasta **y3p** no Google Drive ou **Apps/y3p** no OneDrive. Ele não consegue ver seus outros arquivos. Não renomeie nem mova a pasta, nem o que está nela.

**Se o y3p pedir para você fazer login novamente,** clique em **Fazer login**. Isso pode acontecer depois que você saiu da conta neste navegador. No app web, espere isso cerca de uma vez por hora.

**Se a pasta estiver na lixeira de lá,** o y3p diz **O cofre não está mais lá**. Seus itens ainda estão neste dispositivo. Exporte um backup, restaure a pasta e clique em **Tentar novamente**.

**Depois de uma nova senha mestra,** o Google e a Microsoft podem guardar versões anteriores dos arquivos por um tempo. Elas abrem com a senha antiga. Se alguém souber essa senha e conseguir entrar naquela conta, mude também suas senhas importantes nos respectivos sites.

## Outro armazenamento ou uma nova chave {#another-storage-or-a-new-key}

Em um dispositivo, abra **Configurações → Sincronização → Mover ou mudar o acesso** e escolha:

- **Outro armazenamento ou servidor:** o y3p lê o lugar antigo mais uma vez e move tudo. No S3, escolha uma pasta sem arquivos deste cofre. Se o lugar antigo sumiu de vez, [pare de sincronizar](#stop) aqui e configure a sincronização no novo.
- **Outra chave para o mesmo armazenamento** (S3): crie primeiro a nova chave. Exclua a antiga quando todos os seus dispositivos tiverem a nova, ou imediatamente se outra pessoa puder tê-la.
- **O mesmo servidor tem outro endereço:** faça isso em cada dispositivo.

Depois de mover o cofre ou trocar a chave, atualize também seus outros dispositivos:

1. No primeiro dispositivo, escolha **Dar um código de atualização a outro dispositivo** em **Mover ou mudar o acesso**. Um servidor y3p precisa de um código para cada dispositivo.
2. No outro dispositivo, escolha **Tenho um código de atualização** no mesmo lugar. Leia a senha do código na tela do primeiro dispositivo e **nunca a envie**.
3. Para o S3, exclua a mensagem com o código: ele contém a chave do seu armazenamento.

Até que um dispositivo acompanhe a mudança, o que você salvar nele fica lá e vai junto depois. Se um foi roubado antes de mudar, [remova-o](#remove-a-device) e encerre também o acesso dele ao lugar antigo. Quando todos os dispositivos tiverem mudado, o y3p oferece **Excluir os arquivos antigos**.

## Parar de sincronizar {#stop}

Abra **Configurações → Sincronização → Parar de sincronizar**. Cada dispositivo mantém o cofre que tem.

- **Só neste dispositivo:** seus outros dispositivos continuam.
- **Em todos os dispositivos** (servidor y3p): ninguém entra mais, mas os arquivos criptografados ficam lá.
- **Em todos os dispositivos, e excluir os arquivos:** exporte um backup primeiro. Com S3, Google Drive ou OneDrive, primeiro pare de sincronizar nos seus outros dispositivos, senão eles podem enviar o cofre de novo. No Google Drive e no OneDrive, os arquivos vão para a lixeira.

Se nenhum dispositivo usar mais Google Drive ou OneDrive, retire o que você permitiu no [Google](https://myaccount.google.com/connections) ou na [Microsoft](https://account.live.com/consent/Manage). Faça isso por último: isso encerra a sincronização em todos os seus dispositivos.
