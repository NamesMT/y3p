# Chaves de acesso para sites

Com uma chave de acesso, você entra em um site sem senha. A extensão pode criar chaves de acesso, guardá-las no seu cofre e fazer login com elas.

Esta página trata das chaves de acesso para sites. A que [desbloqueia o próprio y3p](./start.md#passkey) é outra: quem a guarda é seu dispositivo ou navegador, não o cofre.

## Antes de começar {#before}

Um site pode pedir uma chave de acesso a qualquer momento. O y3p percebe isso de uma destas duas formas:

| | O que você faz | Onde funciona |
|---|---|---|
| **Um clique** | Abra o y3p na página antes de clicar no botão de chave de acesso do site | Chrome: nesta aba, enquanto você ficar no mesmo site. Firefox: só até a página ser carregada de novo |
| **Automático** | Selecione **Ativar acesso permanente aos sites** durante a configuração ou depois em **Configurações → Preenchimento** | Em todos os sites. Recarregue as páginas que já estão abertas |

O acesso permanente aos sites vem desativado. Quando você ativa, seu navegador pede acesso a todos os sites. O y3p usa esse acesso para pedidos de chaves de acesso, verificações de domínios e avisos sobre suas chaves de acesso. Ele também permite que o [botão de acesso rápido](./fill.md#quick-button) apareça automaticamente, se estiver ativado. [O que ele lê](../privacy.md#websites-screen-and-camera) está na política de privacidade (em inglês).

Se você desativar, o y3p devolve o acesso. Se você [sincroniza](./sync.md) por um servidor ou S3, seu navegador pode então pedir de novo o acesso ao endereço dele. Permita, ou a sincronização fica pausada.

## Crie uma chave de acesso {#create}

1. Faça login no site e procure a seção de chaves de acesso nas configurações da sua conta, muitas vezes em “Segurança”.
2. Nessa página, abra o y3p pela barra de ferramentas e desbloqueie seu cofre. Se o acesso permanente aos sites estiver ativado e o cofre estiver aberto, você pode pular esta etapa.
3. No site, escolha adicionar uma chave de acesso.
4. Uma janela pequena do y3p pergunta **Criar uma chave de acesso?** Confira o site e a conta, escolha um cofre se tiver vários e clique em **Criar chave de acesso**.

A chave de acesso é um item próprio, em **Senhas**. Se você também tem uma senha para essa conta, cada um dos dois itens mostra o outro em **Mesma conta**.

**Mantenha outra forma de entrar,** pelo menos até ter feito login com a chave de acesso uma vez. E [exporte um novo backup](./backup.md#export): os antigos não têm a chave de acesso.

## Faça login {#sign-in}

1. Sem acesso permanente aos sites, clique primeiro no botão do y3p na barra de ferramentas.
2. Clique no botão de chave de acesso do site.
3. A janela do y3p se abre. Confira o site, escolha a conta se houver várias e clique em **Fazer login**.

- **Seu cofre já está aberto?** Basta clicar em **Fazer login**, mesmo que o site exija a verificação da sua identidade. O y3p informa ao site que sua identidade foi verificada, porque você desbloqueou o cofre. Por isso, enquanto o cofre estiver aberto, qualquer pessoa no seu computador pode fazer login ali. Adicione o [bloqueio extra](#extra-lock) a uma chave de acesso se quiser que o y3p pergunte toda vez.
- **O y3p está bloqueado?** A janela pede que você o desbloqueie, se um dos seus cofres tiver chaves de acesso. Caso contrário, o navegador assume.
- **Quer usar outra chave de acesso,** como uma do seu celular ou de uma chave de segurança? Clique em **Usar navegador ou chave de segurança**.
- **Alguns sites pedem enquanto a página carrega,** para oferecer chaves de acesso no campo de login. Se o y3p estiver desbloqueado e tiver uma, aparece um número no botão dele: abra o y3p e clique em **Fazer login com uma chave de acesso**. Sem acesso permanente aos sites, abra o y3p uma vez nesta página, depois abra de novo e clique em **Recarregar página**. No Firefox, é preciso ativar essa opção.

::: warning O y3p nunca pede sua senha mestra dentro de uma página da web
Ele só pede na própria janela, no próprio pop-up e na própria página completa. Se um site mostrar uma caixa parecida com o y3p, não digite nada nela.
:::

## Com o bloqueio extra {#extra-lock}

Uma chave de acesso também pode ter o [bloqueio extra](./extra-lock.md). O y3p então pergunta toda vez que você faz login com ela. No Chrome, se você configurou [biometria ou uma chave de acesso para desbloquear o y3p](./start.md#passkey), **Fazer login** inicia essa verificação diretamente. Cancele-a para usar sua senha mestra ou um kit de recuperação normal. No Firefox, use um desses dois.

**Confira tanto a senha quanto a chave de acesso.** Se estiverem no mesmo item importado, um único bloqueio protege ambas. Se forem itens separados, bloqueie cada um. O y3p sugere itens correspondentes quando a conta e o site coincidem, mas pode deixar passar um se o login usar outro endereço.

## Nos seus outros dispositivos {#devices}

A [sincronização](./sync.md) leva suas chaves de acesso aos seus outros dispositivos, como tudo no cofre. Você pode fazer login com elas onde a extensão funcionar. O [app web](./web.md) as mostra, mas não consegue entrar em sites com elas. Por isso, ainda não funciona no celular.

## Remova uma chave de acesso {#remove}

**Se for sua única forma de entrar, adicione outra no site primeiro.**

1. Remova a chave de acesso no site, nas configurações da sua conta.
2. Mova o item dela no y3p para a lixeira.

Só a lixeira não basta: o site continua aceitando essa chave de acesso, e alguém com uma cópia antiga do seu cofre poderia usá-la.

## Uma chave de acesso para vários domínios {#related-origins}

Uma empresa pode deixar você usar uma chave de acesso de `example.com` em `https://shop.example.org`. Com o acesso permanente aos sites ativado, o y3p verifica a lista pública em `https://example.com/.well-known/webauthn` antes de oferecer a criação ou o uso dessa chave de acesso. A lista precisa incluir o endereço exato do site que fez o pedido, incluindo qualquer porta especial.

Confira os dois nomes na janela do y3p antes de aprovar. Se não reconhecer qualquer um deles, cancele.

Isso só funciona em uma página HTTPS de nível superior. No Firefox, também é preciso ter as permissões de dados concedidas para a sincronização. Se a verificação falhar ou demorar demais, o navegador assume o pedido.

## Quando um site informa uma mudança {#signals}

Alguns sites avisam o navegador quando deixam de aceitar uma chave de acesso ou mudam o nome de uma conta. Nos navegadores compatíveis com esses avisos, abra o y3p no mesmo site em até 15 minutos e desbloqueie o cofre correspondente. Clique em **Revisar** para ver o item ou em **Fechar** para dispensar o aviso. O aviso sozinho nunca renomeia nem exclui nada.

Confira a conta no site antes de remover uma chave de acesso. Garanta que você tem outra forma de entrar.

## O que não funciona {#limits}

- **Um pedido que começou antes de você abrir o y3p.** Feche a janela de chaves de acesso do navegador, abra o y3p uma vez e clique de novo no botão do site.
- **Outro endereço do mesmo site.** Sem acesso permanente aos sites, ir de `example.com` para `login.example.com` exige outro clique no y3p.
- **Uma caixa de login de outro site dentro de uma página.** Só funciona no Chrome, só com acesso permanente aos sites e só para fazer login.
- **Um segundo gerenciador de senhas.** Só um pode responder em uma página. Se o y3p disser **Outra extensão gerencia as chaves de acesso aqui**, desative as chaves de acesso na outra.
- **Sites que exigem um dispositivo específico.** Alguns bancos e empregadores recusam chaves de acesso que podem ser copiadas, como as do y3p.
- **Apps fora do navegador** e páginas em que extensões não podem funcionar, como a Chrome Web Store.
- **Chaves de acesso de outros lugares.** O y3p pode trazê-las do [Bitwarden](./import.md#bitwarden) e do [próprio arquivo JSON](./import.md#json). Para todas as outras, crie uma nova no site.

Se o y3p não consegue fazer algo, ele deixa o pedido com o navegador. Você pode então usar uma chave de acesso salva nele, no seu celular ou em uma chave de segurança.

## O que um site fica sabendo {#websites-learn}

- **Quando você cria ou usa uma chave de acesso,** o site recebe uma chave pública ou uma assinatura, e o identificador de conta que ele mesmo escolheu. Ele nunca recebe a chave privada. Alguns poucos sites também pedem um segredo gerado a partir da chave de acesso, para criptografar algo.
- **Ele pode saber que você usa o y3p.** Cada chave de acesso diz que foi criada pelo y3p. Um site em que o y3p está ativo pode perceber isso mesmo sem chave de acesso.
