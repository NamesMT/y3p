# De qué no protege

## En tu dispositivo {#on-your-device}

- **Un equipo con malware.** Puede leer lo que escribes, copias y ves, y también la bóveda mientras está abierta.
- **Alguien en tu equipo mientras una bóveda está abierta.** Puede verlo todo, salvo los secretos con [bloqueo adicional](./extra-lock.md). y3p pide la contraseña maestra antes de una nueva contraseña o kit, de otro dispositivo y de cambios en la sincronización. Eso frena a quien tiene poco tiempo, pero no a quien lea la clave de la memoria del navegador. Bloquea la bóveda o el equipo antes de irte.
- **Alguien que pueda desbloquear tu dispositivo,** si [desbloqueas con biometría o una llave de acceso](./start.md#passkey). Quien conozca su PIN o tenga una huella o un rostro guardados en él también puede abrir la bóveda.
- **El portapapeles.** Otros programas pueden leerlo. y3p no puede vaciarlo después de que cierres Chrome o la pestaña de la app web desde la que copiaste. La app web a menudo lo vacía solo cuando vuelves a su pestaña. El historial del portapapeles de Windows también puede guardar una copia.
- **Un navegador que elimina tu bóveda.** Puede eliminar todo lo que guarda la [app web](./web.md#keep-your-vault). Guarda una [copia de seguridad y su kit](./backup.md) lejos de este dispositivo.

## Cuando inicias sesión {#signing-in}

- **Un sitio web falso.** La extensión no rellena ahí a menos que lo permitas tú. No puede impedir que copies una contraseña o un código en él.
- **Un y3p falso.** Un sitio web puede dibujar un recuadro que se parezca a y3p. y3p nunca pide tu contraseña maestra dentro de una página web, solo en su propia ventana, ventana emergente y página completa.
- **Llaves de acceso que se pueden copiar.** Una [llave de acceso en tu bóveda](./passkeys.md) está en todos los dispositivos que la sincronizan y en tus copias de seguridad. Quien abra la bóveda puede iniciar sesión con ella. Algunos bancos rechazan esas llaves de acceso. Una en una llave de seguridad no se puede copiar.
- **Sitios web que notan y3p.** Las llaves de acceso dicen que son de y3p, y un sitio web donde y3p está activo puede notarlo. Al pedir una llave de acceso, también puede averiguar si es posible que tengas una para él aquí.
- **Una sola bóveda para ambas cosas.** Si las contraseñas y los códigos están en la misma bóveda, quien la abra tiene las dos cosas. Eso también pasa con las llaves de acceso, que a menudo no necesitan código. [Dos bóvedas](./start.md#first-run) con contraseñas maestras distintas son más seguras.

## Si algo se pierde o lo roban {#lost-or-stolen}

- **Una contraseña maestra fácil.** Quien tenga tu dispositivo o una copia de su disco puede probar contraseñas sin límite. También quien tenga un kit estricto y una copia de seguridad o un archivo de tu almacenamiento. Elige una [larga](../security.md#master-password).
- **Un kit normal y una copia de seguridad en las mismas manos.** Juntos abren la bóveda, sin contraseña. Lo mismo hacen el kit y un archivo de tu almacenamiento. [Guárdalos en lugares distintos](./backup.md#save-your-kit).
- **Un dispositivo robado que se sincroniza.** Tiene la bóveda entera, protegida por tu contraseña maestra. Quien la abra también puede cambiar o eliminar lo que hay en tu almacenamiento. En Google Drive y OneDrive, puede eliminar los archivos sin abrirla, si el navegador tiene la sesión iniciada ahí. [Qué hacer tras un robo](./sync.md#remove-a-device).
- **Copias que alguien ya tiene.** Una nueva contraseña maestra, un kit nuevo o quitar un dispositivo no las cambia. La contraseña o el kit anterior todavía las abre. [Qué hacer entonces](./backup.md#someone-may-have-it).
- **Perderlo todo.** Nadie puede restablecer tu contraseña maestra. Si no te queda ningún dispositivo, necesitas tu kit y una [copia de seguridad](./backup.md#restore) o tus [archivos sincronizados](./sync.md#no-device-left). Un kit estricto también necesita la contraseña.
