# y3p no Firefox

A extensão também funciona no Firefox 153 ou mais recente, no computador. Esta página traz só o que muda nele: para o resto, siga os [Primeiros passos](./start.md). No celular, use o [app web](./web.md).

## Instale {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info A extensão ainda não está na loja da Mozilla
Até lá, use o [app web](./web.md#install) no Firefox. Depois, você pode sincronizar seu cofre com a extensão.
:::

</div>

1. Abra <a :href="$frontmatter.firefoxStore">a página do y3p em addons.mozilla.org</a>. Confira o endereço: ele precisa começar com `https://addons.mozilla.org/`.
2. Clique em **Adicionar ao Firefox** e depois em **Adicionar**.
3. Clique na peça de quebra-cabeça na barra de ferramentas, depois na engrenagem ao lado do y3p, e escolha **Fixar na barra de ferramentas**.
4. Clique no botão do y3p na barra de ferramentas, depois em **Configurar o y3p**, e [crie seu primeiro cofre](./start.md#first-run).

O Firefox atualiza o y3p sozinho.

::: warning Nunca remova o y3p
Remover a extensão do Firefox exclui seus cofres e tudo o mais que o y3p tem neste navegador. [Exporte um backup](./backup.md#export) antes.
:::

## O que o Firefox pergunta {#permissions}

- **Ao instalar,** o Firefox diz que o y3p pode inserir dados na área de transferência, o que é necessário para copiar, e que ele não requer coleta de dados.
- **Ao configurar a [sincronização](./sync.md),** o Firefox pergunta se o y3p pode acessar o endereço do seu armazenamento e se pode coletar informações de autenticação e informações de identificação pessoal. Com o Google Drive e o OneDrive, ele faz só a segunda pergunta.
- **Ao ativar [Funcionar em todos os sites](./passkeys.md#before),** o Firefox pede acesso a todos os sites.
- **Ao escanear com a câmera,** o Firefox pergunta se o y3p pode usá-la.

O Firefox usa essas palavras sempre que dados saem do navegador, mesmo que vão para o seu próprio servidor. **Nós não recebemos nada.** O y3p envia seu cofre criptografado, e só para o armazenamento que você escolheu. Clique em **Permitir**; sem isso, o y3p não consegue sincronizar.

Para retirar uma permissão, abra `about:addons`, escolha o y3p e depois **Permissões e dados**. Sem elas, o y3p para de sincronizar até você permitir de novo. Quando você para de sincronizar o último cofre, o y3p devolve as permissões sozinho.

## O que muda em relação ao Chrome {#differences}

- **Sem desbloqueio com biometria ou chave de acesso.** O Firefox ainda não oferece isso às extensões, então você digita sua senha mestra. O [app web consegue](./start.md#passkey).
- **As [chaves de acesso para sites](./passkeys.md) exigem mais cliques.** Sem **Funcionar em todos os sites**, abra o y3p de novo toda vez que a página carregar. Os pedidos que um site faz enquanto carrega exigem essa opção, e caixas de login de outro site dentro de uma página não funcionam.
- **Sem janelas privativas.** O y3p não funciona nelas, nem se o Firefox estiver configurado para nunca memorizar o histórico.
- **Os backups vão para seus downloads.** Depois, escolha o arquivo novamente para o y3p poder verificá-lo. Só então ele conta.
- **Outras teclas para preencher:** abra `about:addons`, clique na engrenagem e escolha **Gerenciar atalhos de extensões**.
- **Páginas em que o y3p não consegue preencher:** as do próprio Firefox e algumas da Mozilla, como addons.mozilla.org. Nelas, copie.
- **Menos proteção contra arquivos maliciosos.** Uma parte separada do y3p lê as imagens e os arquivos que você importa. No Chrome, o navegador isola essa parte da rede e dos seus cofres. No Firefox, o próprio y3p faz isso, e essa proteção é mais fraca. Importe só arquivos em que você confia.
