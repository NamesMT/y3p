# Preencher sites

Só a extensão consegue preencher sites. No app web, você precisa copiar. Para entrar sem senha, veja [Chaves de acesso para sites](./passkeys.md).

## Permita um site {#allow}

Cada item tem os próprios sites, e é neles que o y3p preenche. Em qualquer outro, [ele pergunta antes](#new-website). Há mais duas formas de adicionar um:

- **No item:** digite o endereço em **Site** e salve. Em **Correspondência**, escolha **E subdomínios** se ele também valer para endereços como `login.example.com`.
- **No pop-up:** copie um código enquanto estiver no site. Se o y3p perguntar se pode preencher ali, confira o endereço e clique em **Permitir**.

## Preencha um login {#fill}

| Com | Faça isto |
|---|---|
| **O pop-up** | Clique no botão **Preencher em**, que mostra o nome do site. |
| **O ícone do y3p** | Clique em um campo de senha ou de código, depois no ícone ao lado, e escolha um item no pop-up. |
| **O teclado** | Pressione <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. Isso preenche na hora se exatamente um item servir e ele não tiver o [bloqueio extra](./extra-lock.md). Caso contrário, o pop-up é aberto: digite para pesquisar, escolha com as setas e pressione Enter. |
| **O botão direito do mouse** | Clique no campo e escolha **Preencher com o y3p**. O pop-up é aberto: clique em um item. |

O y3p nunca envia um formulário: clique você mesmo no botão do site.

**Para o botão direito do mouse**, ative primeiro **Configurações → Preenchimento → Preencher pelo menu do botão direito**.

**No Windows**, Alt+Shift também pode mudar o idioma do teclado. Escolha outras teclas em `chrome://extensions/shortcuts`. No Firefox, veja [aqui](./firefox.md#differences).

### O botão de acesso rápido {#quick-button}

**Mostrar botão de acesso rápido nos campos** já vem ativado. Primeiro, abra o y3p na página pela barra de ferramentas ou pressione <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. O atalho também pode preencher na hora um item que sirva. Para gerar uma senha sem preencher nada, abra o y3p pela barra de ferramentas.

Com o [acesso permanente aos sites](./passkeys.md#before), o botão aparece automaticamente. Você pode mudar cada opção separadamente durante a configuração ou em **Configurações → Preenchimento**.

O ícone aparece na página principal, ao lado do campo de senha ou de código em que você clicou. Pressione Esc para ocultá-lo. Escolha a conta no pop-up do y3p, mesmo que só uma sirva. Se só um item servir, o atalho de teclado acima pode preenchê-lo em uma etapa.

Para criar uma senha, clique no ícone ao lado de um campo de senha e depois em **Gerar uma senha → Usar esta senha**. Confira o site, digite o nome da sua conta e clique em **Salvar**. Isso cria um item no cofre escolhido. Sua conta no site não muda. Se o campo for para uma senha nova, copie a senha gerada e cole-a no formulário.

### Em um site novo {#new-website}

Você abriu o pop-up com o botão de acesso rápido, o teclado ou o botão direito e escolhe um item que ainda não é deste site. O y3p então o copia e pergunta:

- **Permitir e preencher** adiciona o site ao item. Enter, ou um segundo clique no item, faz o mesmo.
- **Preencher uma vez** não adiciona. <kbd>Ctrl</kbd>+clique no item, ou <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, faz isso na hora.

**Se o item já é de outro site, olhe bem o endereço:** este pode ser falso. Nesse caso, o y3p só preenche com um destes dois botões.

## Salve um login {#save}

Digite sua conta e sua senha no site. Antes de enviá-las, abra o y3p pela barra de ferramentas e clique em **Salvar o login desta página**. Confira o formulário e clique em **Salvar**.

**Para o y3p perguntar sozinho,** ative o [acesso permanente aos sites](./passkeys.md#before) e **Oferecer para salvar logins**, durante a configuração ou em **Configurações → Preenchimento**. Depois que você entra, se cadastra ou muda uma senha, uma pequena barra na página pergunta se deve salvar o login. Clique em **Salvar**, e o y3p abre. Atualize um item que você já tem ou escolha **Salvar como novo**.

- **Enquanto o y3p está bloqueado,** ele também pergunta, porque não tem como saber se o login já está salvo. Desbloqueie-o para salvar.
- Com **Agora não**, o y3p não pergunta mais nesse site até você fechar o navegador.
- Se você não responder em 5 minutos, ou se um cofre for bloqueado, o y3p esquece o login.
- O y3p não pergunta em janelas privadas nem para uma caixa de login que pertence a outro site.

**O navegador também pergunta?** Desative o salvamento nas configurações do gerenciador de senhas dele.

## Por que não preencheu? {#why-not}

- **O endereço não é um dos sites do item.** Compare letra por letra. Se você não conhecer o endereço, pode ser um site falso: não o permita.
- **A página não tem https.** O y3p não preenche ali, porque outras pessoas na rede poderiam ler os dados.
- **A caixa de login pertence a outro site.** Algumas páginas exibem uma dentro delas. O y3p não a preenche.
- **O y3p não encontrou nada para preencher.** Ele deixa de fora campos sobre os quais não tem certeza. Nesse caso, copie.
- **É uma página do próprio Chrome.** Extensões não podem preencher lá.
- **Vários itens servem, o cofre está bloqueado ou o item tem o bloqueio extra.** Então as teclas abrem o pop-up, onde você desbloqueia e escolhe.

Copiar sempre funciona, inclusive em um site falso. **Confira o endereço antes de colar.**
