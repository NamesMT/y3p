# Preencher sites

Só a extensão consegue preencher sites. No app web, você precisa copiar.

## Permita um site {#allow}

O y3p só preenche um item nos sites dele. Há duas formas de adicionar um:

- **No item:** digite o endereço em **Site** e salve. Em **Correspondência**, escolha **E subdomínios** se ele também valer para endereços como `login.example.com`.
- **No pop-up:** copie um código enquanto estiver no site. Se o y3p perguntar se pode preencher ali, confira o endereço e clique em **Permitir**.

## Preencha um login {#fill}

| Com | Faça isto |
|---|---|
| **O pop-up** | Clique no botão **Preencher em**, que mostra o nome do site. |
| **O teclado** | Pressione <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>. Isso preenche na hora se exatamente um item servir. Caso contrário, o pop-up é aberto. |
| **O botão direito do mouse** | Clique no campo e escolha **Preencher com o y3p**. O pop-up é aberto, e um clique em um item o preenche. Se o item não for deste site, o y3p pergunta antes. |

O y3p nunca envia um formulário: clique você mesmo no botão do site.

**Para o botão direito do mouse**, ative primeiro **Configurações → Preenchimento → Preencher pelo menu do botão direito**.

**No Windows**, Alt+Shift também pode mudar o idioma do teclado. Escolha outras teclas em `chrome://extensions/shortcuts`.

## Por que não preencheu? {#why-not}

- **O endereço não é um dos sites do item.** Compare letra por letra. Se você não conhecer o endereço, pode ser um site falso: não o permita.
- **A página não tem https.** O y3p não preenche ali, porque outras pessoas na rede poderiam ler os dados.
- **A caixa de login pertence a outro site.** Algumas páginas exibem uma dentro delas. O y3p não a preenche.
- **O y3p não encontrou nada para preencher.** Ele deixa de fora campos sobre os quais não tem certeza. Nesse caso, copie.
- **É uma página do próprio Chrome.** Extensões não podem preencher lá.
- **Vários itens servem ou o cofre está bloqueado.** Então as teclas abrem o pop-up, onde você desbloqueia e escolhe.

Copiar sempre funciona, inclusive em um site falso. **Confira o endereço antes de colar.**
