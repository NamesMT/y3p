# Kit y copia de seguridad

**Necesitas las dos cosas.** El archivo de copia de seguridad contiene tus entradas, y solo el kit de recuperación lo abre en otro dispositivo. La contraseña maestra sola no lo abre. Guárdalos por separado, y ninguno de los dos solo en este dispositivo.

**¿Perdiste tu dispositivo?** [Restaura una copia de seguridad](#restore). **¿Perdiste tu contraseña?** [Mira qué puede ayudar todavía](#forgot-password).

## Guarda tu kit {#save-your-kit}

Eliges un kit cuando creas una bóveda. Si te lo saltaste, pulsa **Guardar un kit de recuperación** en **Configuración → Copia de seguridad y recuperación**. Cada bóveda necesita su propio kit y copia de seguridad.

| Kit | Qué abre una copia de seguridad |
|---|---|
| **Normal** | El kit solo. Ayuda si olvidas tu contraseña maestra, pero cualquiera que tenga el kit y el archivo puede abrirlo. |
| **Estricto** | El kit y la contraseña maestra que tenía la bóveda al exportar la copia de seguridad. Si olvidas esa contraseña, el kit no puede ayudar. |

1. Elige uno y pulsa **Mostrar mi kit**. y3p lo muestra solo esta vez.
2. Pulsa **Imprimir kit** o anota el código. Escanéalo solo con y3p: algunas otras apps envían lo que leen a un buscador.
3. Pulsa **Ya lo guardé**, escribe el grupo que te pide y3p y pulsa **Confirmar**.

## Exporta una copia de seguridad {#export}

1. En **Configuración → Copia de seguridad y recuperación**, pulsa **Exportar una copia de seguridad** o **Exportar una nueva copia de seguridad**.
2. Pulsa **Exportar copia de seguridad cifrada** y guarda el archivo. Deja el nombre que sugiere y3p, que es distinto cada vez.
3. y3p vuelve a leer el archivo para comprobarlo. Puede que Chrome avise de que “este sitio puede ver los cambios que hagas”: es y3p, así que permítelo. Si en su lugar ves **Elegir un archivo**, elige la copia de seguridad que acabas de descargar.
4. Espera a que aparezca **Copia de seguridad guardada**. Solo entonces cuenta. Pulsa **Listo** y copia el archivo a una memoria USB o a otro equipo.

::: warning No guardes nunca encima de una copia de seguridad anterior
Chrome vacía primero el archivo anterior. Si algo sale mal en ese momento, por ejemplo si la bóveda se bloquea, te quedas sin la copia anterior y sin la nueva.
:::

Exporta copias de seguridad incluso si sincronizas: lo que eliminas va a todos los dispositivos, y un almacenamiento puede perder archivos.

## Restaura una copia de seguridad {#restore}

Necesitas el archivo de copia de seguridad y el kit que tenía la bóveda cuando lo exportaste. El nombre que y3p dio al archivo termina con el nombre corto de ese kit y `.y3p`. **Pruébalo una vez antes de necesitarlo**, en otro perfil del navegador.

1. [Consigue y3p](./start.md#choose-an-app) en el nuevo dispositivo. En su primera página, pulsa **Restaurar una copia de seguridad** y después **Elegir un archivo**.
2. Escribe el **Código del kit** y pulsa **Abrir copia de seguridad**, o pulsa **Escanear el kit**. Con un kit estricto, y3p te pide después la contraseña maestra que tenía la bóveda al exportar la copia.
3. Ponle un nombre al dispositivo. Con un kit normal, elige también una nueva contraseña maestra.
4. Pulsa **Restaurar esta bóveda** y mira si está todo.

Si y3p ya tiene una bóveda en ese dispositivo, **Restaurar una copia de seguridad** está en **Configuración → Copia de seguridad y recuperación**.

**¿Sin archivo de copia de seguridad?** Si sincronizabas, el kit más reciente también puede [abrir la bóveda en tu almacenamiento](./sync.md#no-device-left).

## ¿Olvidaste tu contraseña maestra? {#forgot-password}

Nadie puede restablecerla por ti. Estas opciones pueden ayudar todavía:

- **La bóveda sigue abierta en uno de tus dispositivos:** pulsa ahí **Cambiar contraseña**, en **Configuración → Copia de seguridad y recuperación**. Cuando pida la anterior, pulsa **Copiar todo a una nueva bóveda**.
- **La bóveda está bloqueada y tienes su kit más reciente, que es un kit normal:** pulsa **Usar el código del kit de recuperación** en la pantalla de bloqueo.
- **Tienes una copia de seguridad y su kit normal:** [restáurala](#restore) en otro dispositivo o en otro perfil del navegador. Donde todavía esté la bóveda, y3p pide primero su contraseña.

Un kit estricto no ayuda sin la contraseña.

## Reemplaza un kit o una contraseña {#replace}

En **Configuración → Copia de seguridad y recuperación**, pulsa **Crear un kit nuevo** o **Cambiar contraseña**. Después [exporta una nueva copia de seguridad](#export), porque las anteriores no cambian:

- **Un kit normal** abre solo las copias de seguridad que exportaste mientras era el kit de la bóveda. Consérvalo mientras conserves esas copias.
- **Un kit estricto**, antiguo o nuevo, abre todas las copias de seguridad de su bóveda, pero solo con la contraseña maestra que tenía la bóveda al exportar esa copia.

**Si saliste antes de confirmar un kit nuevo,** crea otro ahora con **Guardar un kit de recuperación**. Hasta entonces, el kit anterior sigue abriendo la bóveda en este dispositivo, pero un kit normal anterior no abre ninguna copia de seguridad que exportes ahora.

## Puede que alguien tenga tu kit o tu contraseña {#someone-may-have-it}

**No basta con cambiarlos.** Quien tenga una copia antigua de la bóveda todavía puede abrirla. Y todo kit estricto de una bóveda la abre para siempre, junto con la contraseña maestra. Solo una nueva bóveda deja fuera a esa persona, aunque no de las copias que ya tenga:

1. En **Configuración → Copia de seguridad y recuperación**, pulsa **Crear un kit nuevo** o **Cambiar contraseña**. Elige **Puede que alguien lo tenga** o **Puede que alguien la sepa**, y pulsa **Continuar**.
2. Pulsa **Copiar todo a una nueva bóveda**. La nueva necesita otra contraseña maestra. La bóveda anterior queda como estaba.
3. Guarda el kit de la nueva bóveda y exporta su copia de seguridad.
4. y3p te muestra entonces **Lo que queda por hacer**: la sincronización para la nueva bóveda, tus otros dispositivos y una lista de las contraseñas, llaves de acceso y códigos que tienes que cambiar en los sitios web. Cambia primero los importantes. Para cada llave de acceso de sitio web, registra una de reemplazo y elimina la llave de acceso anterior en el sitio web. Después márcala como hecha en y3p. Para los códigos de dos factores, vuelve a configurarlos ahí: las claves de configuración anteriores siguen generando los mismos códigos. Una entrada se marca cuando guardas su nueva contraseña o código en este dispositivo, o cuando la marcas tú.

No tienes que hacerlo todo de una vez: un aviso encima de tus entradas te lleva de vuelta a la página. Al final, ofrece dejar de sincronizar la bóveda antigua, eliminar sus archivos del almacenamiento y quitarla de este dispositivo.

Si te robaron un dispositivo, también [quítalo de la sincronización](./sync.md#remove-a-device).
