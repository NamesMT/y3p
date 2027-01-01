# O bloqueio extra

Ele é para os itens que mais importam, como os do seu banco e do seu e-mail. O y3p criptografa mais uma vez os segredos deles: senha, chave de acesso, chave de configuração, token, códigos de recuperação e notas. Depois, ele pergunta toda vez antes de usá-los, mesmo com o cofre aberto. Assim, quem encontrar seu cofre aberto não consegue lê-los.

Nenhum item tem o bloqueio até você adicioná-lo.

## Adicione a um item {#add}

1. Abra o item na página completa e clique em **Adicionar bloqueio extra** abaixo dele. No pop-up da extensão, clique em **Abrir a página completa** primeiro.
2. Leia o que o bloqueio faz e o que ele não desfaz, e clique em **Continuar**.
3. Digite sua senha mestra e clique em **Adicionar bloqueio extra**. Um kit normal também serve, assim como [biometria/chave de acesso](./start.md#passkey), se você tiver ativado.

Depois disso:

- **[Exporte um novo backup](./backup.md#export)** e deixe seus outros dispositivos [sincronizarem](./sync.md). Os arquivos mais antigos continuam com os segredos sem este bloqueio.
- **Outra pessoa já teve seu cofre aberto?** Então mude também a senha no site e configure os códigos de novo por lá.
- **Se o y3p não conseguiu bloquear uma cópia anterior neste dispositivo,** ele avisa. Ele oferece excluí-la, a não ser que o cofre ainda abra com a senha ou o kit antigos.
- **A conta tem uma senha e uma chave de acesso?** Um único bloqueio protege ambas se estiverem no mesmo item. Em itens separados, bloqueie cada um. O y3p oferece [bloquear ambos](./passkeys.md#extra-lock) quando a conta e o site coincidem. Confira cada item mesmo que não tenha havido sugestão.
- **Se aparecer “Uma parte deste item não está bloqueada”,** outro dispositivo salvou o item antes de saber do bloqueio. Clique em **Bloquear também esta parte**.

Para tirar o bloqueio, clique em **Remover bloqueio extra** no mesmo lugar. O y3p também pergunta nesse caso. As versões anteriores dos segredos continuam bloqueadas.

## Quando o y3p pergunta {#when}

Toda vez que você mostra, copia, preenche ou altera um segredo do item, também para cada código e cada vez que você entra com a [chave de acesso](./passkeys.md) dele. Sua senha mestra, um kit normal ou biometria/chave de acesso o abre. Um kit estrito não basta.

- **O y3p não guarda sua resposta.** Só enquanto você edita o item ou olha as versões anteriores dele uma resposta basta, até você fechar.
- **Antes de preencher,** o y3p diz o nome do item e o site. Continue só se os dois estiverem certos. O atalho nunca preenche um item desses na hora: ele abre o pop-up, onde você clica no item.
- **Para muitos itens de uma vez,** como em uma exportação sem criptografia, o y3p pergunta uma vez só. Esse arquivo tem os segredos sem nenhum bloqueio.
- **Ele não pergunta** quando você altera o nome ou a conta, ou exclui o item. Mas pergunta quando você adiciona um site.

## O que continua legível {#readable}

Enquanto o cofre está aberto: o nome, a conta, o ícone e os sites, quando um token expira e quando cada segredo foi alterado. De uma chave de acesso, também o site, a conta e quando foi criada. Dos códigos de recuperação, quantos foram usados. Você precisa deles para encontrar o item, e o y3p, para preenchê-lo. Por isso, não coloque nada secreto no nome nem na conta.

## Do que ele não protege {#limits}

- **Arquivos antigos.** Backups e exportações anteriores, versões antigas no seu armazenamento e dispositivos que ainda não sincronizaram continuam com os segredos sem este bloqueio.
- **O que alguém já viu antes.**
- **Uma senha mestra fácil.** Quem estiver com seu cofre aberto pode tentar adivinhá-la sem limite. O bloqueio é só tão forte quanto [essa senha](../security.md#master-password).
- **Uma senha antiga ou um kit normal em outras mãos.** Com um arquivo do cofre daquela época, também abre estes itens, até os que vierem depois. Só [um novo cofre](./backup.md#someone-may-have-it) ajuda.
- **Alguém que possa usar sua biometria ou sua chave de acesso.** Em muitos computadores, o PIN do dispositivo basta.
- **Alterações.** Quem entrar no seu cofre aberto não consegue ler estes segredos, mas pode substituí-los ou excluí-los. Também poderia alterar o nome ou os sites. Por isso, olhe com atenção o que o y3p pergunta.
- **Malware.** Ele pode ler o que você digita, e os segredos quando você abre o item.
- **Um item que volta.** Se um dispositivo bloqueia um item e outro o exclui de vez, um terceiro que não sabia de nenhuma das duas coisas pode trazê-lo de volta sem o bloqueio.

Se você perder a senha mestra e o kit, ninguém consegue abrir estes itens também.
