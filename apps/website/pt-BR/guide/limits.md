# Do que ele não protege

## No seu dispositivo {#on-your-device}

- **Um computador com malware.** Ele pode ler o que você digita, copia e vê, e o cofre enquanto estiver aberto.
- **Alguém no seu computador enquanto um cofre está aberto.** Essa pessoa pode ver tudo, menos os segredos com [bloqueio extra](./extra-lock.md). O y3p pede a senha mestra antes de uma nova senha ou kit, de outro dispositivo e de mudanças na sincronização. Isso barra quem tem pouco tempo, mas não quem lê a chave na memória do navegador. Bloqueie o cofre ou o computador antes de sair.
- **Alguém que pode desbloquear seu dispositivo,** se você [desbloquear com biometria ou uma chave de acesso](./start.md#passkey). Quem souber o PIN ou tiver uma impressão digital ou um rosto salvos nele também pode abrir o cofre.
- **A área de transferência.** Outros programas podem lê-la. O y3p não consegue limpá-la depois que você fecha o Chrome ou a guia do app web da qual copiou. O app web muitas vezes só a limpa quando você volta para a guia dele. O histórico da área de transferência do Windows também pode guardar uma cópia.
- **Um navegador que exclui seu cofre.** Ele pode excluir tudo o que o [app web](./web.md#keep-your-vault) salva. Guarde um [backup e o kit dele](./backup.md) longe deste dispositivo.

## Quando você faz login {#signing-in}

- **Um site falso.** A extensão não preenche ali, a menos que você mesmo permita. Ela não consegue impedir você de copiar uma senha ou código para lá.
- **Um só cofre para as duas coisas.** Se senhas e códigos estão no mesmo cofre, quem o abrir terá os dois. [Dois cofres](./start.md#first-run) com senhas mestras diferentes são mais seguros.

## Se algo for perdido ou roubado {#lost-or-stolen}

- **Uma senha mestra fácil.** Quem tiver seu dispositivo ou uma cópia do disco dele pode tentar adivinhar sem limite. O mesmo vale para quem tiver um kit estrito e, além dele, um backup ou um arquivo do seu armazenamento. Escolha uma [senha longa](../security.md#master-password).
- **Um kit normal e um backup nas mesmas mãos.** Juntos, eles abrem o cofre, sem senha. O mesmo vale para o kit e um arquivo do seu armazenamento. [Guarde os dois em lugares diferentes](./backup.md#save-your-kit).
- **Um dispositivo roubado que sincroniza.** Ele tem o cofre inteiro, protegido pela sua senha mestra. Quem o abrir também pode alterar ou excluir o que está no seu armazenamento. No Google Drive e no OneDrive, até quem não abrir o cofre pode excluir os arquivos, se o navegador estiver conectado lá. [O que fazer depois de um roubo](./sync.md#remove-a-device).
- **Cópias que alguém já tem.** Uma nova senha mestra, um novo kit ou remover um dispositivo não as altera. A senha ou o kit antigos ainda as abrem. [O que fazer então](./backup.md#someone-may-have-it).
- **Perder tudo.** Ninguém pode redefinir sua senha mestra. Se todos os seus dispositivos sumirem, você precisa do seu kit e de um [backup](./backup.md#restore) ou dos seus [arquivos sincronizados](./sync.md#no-device-left). Um kit estrito precisa também da senha.
