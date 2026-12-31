# Kit e backup

**Você precisa dos dois.** O arquivo de backup contém seus itens, e só o kit de recuperação o abre em outro dispositivo. A senha mestra sozinha não abre. Guarde os dois em lugares diferentes, e nenhum deles só neste dispositivo.

**Perdeu seu dispositivo?** [Restaure um backup](#restore). **Esqueceu sua senha?** [Veja o que ainda ajuda](#forgot-password).

## Salve seu kit {#save-your-kit}

Você escolhe um kit ao criar um cofre. Se você pulou essa etapa, clique em **Salvar um kit de recuperação** em **Configurações → Backup e recuperação**. Cada cofre precisa do próprio kit e backup.

| Kit | O que abre um backup |
|---|---|
| **Normal** | Só o kit. Ajuda se você esquecer sua senha mestra, mas qualquer pessoa com o kit e o arquivo pode abri-lo. |
| **Estrito** | O kit e a senha mestra da época do backup. Se você esquecer essa senha, o kit não pode ajudar. |

1. Escolha um e clique em **Mostrar meu kit**. O y3p o mostra só desta vez.
2. Clique em **Imprimir kit** ou anote o código. Escaneie-o só com o y3p: alguns outros apps enviam o que leem para um mecanismo de busca.
3. Clique em **Já salvei**, digite o grupo que o y3p pedir e clique em **Confirmar**.

## Exporte um backup {#export}

1. Em **Configurações → Backup e recuperação**, clique em **Exportar um backup** ou **Exportar um novo backup**.
2. Clique em **Exportar backup criptografado** e salve o arquivo. Mantenha o nome que o y3p sugere, que é novo a cada vez.
3. O y3p lê o arquivo de volta para verificá-lo. O Chrome pode avisar que “este site pode conferir as edições que você faz”: é o y3p, então permita. Se aparecer **Escolher um arquivo** em vez disso, escolha o backup que você acabou de baixar.
4. Espere aparecer **Backup salvo**. Só então ele vale. Clique em **Concluído** e copie o arquivo para um pen drive ou outro computador.

::: warning Nunca salve por cima de um backup antigo
O Chrome esvazia o arquivo antigo primeiro. Se algo der errado nesse momento, por exemplo se o cofre for bloqueado, você fica sem o backup antigo e sem o novo.
:::

Exporte backups mesmo se você sincronizar: o que você exclui vai para todos os dispositivos, e um armazenamento pode perder arquivos.

## Restaure um backup {#restore}

Você precisa do arquivo de backup e do kit da época do backup. O nome que o y3p deu ao arquivo termina com o nome curto desse kit e `.y3p`. **Teste isso uma vez antes de precisar**, em outro perfil do navegador.

1. [Obtenha o y3p](./start.md#choose-an-app) no novo dispositivo. Na primeira página dele, clique em **Restaurar um backup** e depois em **Escolher um arquivo**.
2. Digite o **Código do kit** e clique em **Abrir backup**, ou clique em **Escanear o kit**. Para um kit estrito, o y3p pede então a senha mestra da época do backup.
3. Dê um nome ao dispositivo. Com um kit normal, escolha também uma nova senha mestra.
4. Clique em **Restaurar este cofre** e confira se está tudo lá.

Se o y3p já tiver um cofre nesse dispositivo, **Restaurar um backup** fica em **Configurações → Backup e recuperação**.

**Sem arquivo de backup?** Se você sincronizava, o kit mais recente também pode [abrir o cofre no seu armazenamento](./sync.md#no-device-left).

## Esqueceu sua senha mestra? {#forgot-password}

Ninguém pode redefini-la para você. Isto ainda pode ajudar:

- **O cofre ainda está aberto em um dos seus dispositivos:** clique em **Mudar senha** lá, em **Configurações → Backup e recuperação**. Quando ele pedir a senha antiga, clique em **Copiar tudo para um novo cofre**.
- **O cofre está bloqueado e você tem o kit mais recente dele, que é um kit normal:** clique em **Usar o código do kit de recuperação** na tela de bloqueio.
- **Você tem um backup e o kit normal dele:** [restaure-o](#restore) em outro dispositivo ou em outro perfil do navegador. Onde o cofre ainda está, o y3p pede a senha dele primeiro.

Um kit estrito não ajuda sem a senha.

## Substitua um kit ou uma senha {#replace}

Em **Configurações → Backup e recuperação**, clique em **Criar um novo kit** ou **Mudar senha**. Depois [exporte um novo backup](#export), porque os mais antigos não mudam:

- **Um kit normal** abre só os backups da época dele. Guarde-o enquanto guardar esses backups.
- **Um kit estrito**, antigo ou novo, abre qualquer backup do cofre dele, mas só com a senha mestra da época daquele backup.

**Se você saiu antes de confirmar um novo kit,** crie outro agora, com **Salvar um kit de recuperação**. Até lá, o kit antigo ainda abre o cofre neste dispositivo, mas um kit normal antigo não abre nenhum backup que você exportar agora.

## Alguém pode ter seu kit ou sua senha {#someone-may-have-it}

**Trocar o kit ou a senha não basta.** Quem tiver uma cópia antiga do cofre ainda pode abri-la. E todo kit estrito de um cofre o abre para sempre, junto com a senha mestra. Só um novo cofre impede o acesso dessas pessoas, mas não às cópias que elas já têm:

1. Em **Configurações → Backup e recuperação**, clique em **Criar um novo kit** ou **Mudar senha**. Escolha **Alguém pode ter o kit** ou **Alguém pode saber a senha** e clique em **Continuar**.
2. Clique em **Copiar tudo para um novo cofre**. O novo precisa de outra senha mestra. O cofre antigo continua como estava.
3. Salve o kit do novo cofre e exporte o backup dele.
4. O y3p então mostra **O que falta fazer**: a sincronização do novo cofre, seus outros dispositivos e uma lista das senhas, chaves de acesso e códigos para mudar nos sites. Mude primeiro os importantes. Para cada chave de acesso de site, cadastre uma nova e remova a chave de acesso antiga no site. Depois marque-a como concluída no y3p. Para os códigos de dois fatores, configure-os de novo lá: as chaves de configuração antigas ainda geram os mesmos códigos. Um item é marcado quando você salva a nova senha ou o novo código dele neste dispositivo, ou você mesmo pode marcá-lo.

Você não precisa fazer tudo de uma vez: um aviso acima dos seus itens leva de volta à página. No final, ela oferece parar de sincronizar o cofre antigo, excluir os arquivos dele do armazenamento e removê-lo deste dispositivo.

Se um dispositivo foi roubado, [remova-o também da sincronização](./sync.md#remove-a-device).
