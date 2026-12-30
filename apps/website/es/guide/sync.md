# Sincronización

Tus dispositivos comparten una bóveda a través de un lugar que tú eliges. Cada uno tiene la bóveda entera.

**¿Perdiste un dispositivo?** [Quítalo](#remove-a-device). **¿No te queda ningún dispositivo?** [Recupera tu bóveda](#no-device-left).

::: warning La sincronización no es una copia de seguridad
Lo que eliminas va a todas partes, y un almacenamiento puede perder archivos. Guarda también un [kit de recuperación y un archivo de copia de seguridad](./backup.md).
:::

## Elige dónde sincronizar {#where}

| Lugar | Qué necesitas | Si pierdes todos los dispositivos, necesitas tu kit y |
|---|---|---|
| **Un servidor de y3p** | Una invitación de su dueño o [tu propio servidor](../server.md) (en inglés) | Un código de dispositivo de su dueño |
| **Almacenamiento compatible con S3** | Un bucket y una clave que solo pueda acceder a este bucket | Su dirección, región, bucket y carpeta, y una clave |
| **Google Drive** | Una cuenta de Google | La misma cuenta |
| **OneDrive** | Una cuenta de Microsoft | La misma cuenta |

Para S3, anota ahora estos ajustes y guárdalos lejos de tus dispositivos.

Quien administre el lugar no puede leer tu bóveda. Sí puede ver cuándo y desde dónde sincronizas, cuántos dispositivos tienes y qué tamaño tienen los archivos.

**Con la app web,** mira primero [qué es diferente ahí](./web.md#sync): S3 necesita una regla CORS, e iniciar sesión en Google o Microsoft puede fallar en un iPhone. Una y3p que hayas compilado tú ofrece Google Drive y OneDrive solo con IDs de cliente propios.

## Conecta tu primer dispositivo {#first-device}

1. Abre **Configuración → Sincronización** y pulsa **Configurar la sincronización**.
2. Elige el lugar, pulsa **Continuar** y rellena lo que te pide.
3. Pulsa **Conectar**. Si Chrome pregunta si y3p puede acceder a la dirección, permítelo. Para Google Drive u OneDrive, el botón es **Conectar Google Drive** o **Conectar OneDrive**: inicia sesión y deja que y3p use ahí sus propios archivos.
4. Espera a que aparezca **Conectada**. Solo entonces y3p ha subido la bóveda y la ha vuelto a leer.

Cada bóveda se sincroniza por separado.

## Añade otro dispositivo {#another-device}

**En el primer dispositivo**

1. Pulsa **Añadir otro dispositivo**, o más adelante **Configuración → Sincronización → Añadir un dispositivo**.
2. Envíate el **Código de vinculación** a ti mismo o guárdalo como archivo.
3. Deja la **contraseña de vinculación** en la pantalla. **No la envíes nunca**, ni siquiera a ti mismo.

**En el nuevo dispositivo**

1. Pulsa **Unirse a una bóveda sincronizada** en la primera página o en **Configuración → Gestionar bóvedas**.
2. Elige **Con otro dispositivo**. Introduce el código y la contraseña de vinculación, y pulsa **Continuar**.
3. Comprueba la dirección o cuenta que muestra y3p: sigue solo si la conoces. Escribe la contraseña maestra de la bóveda y pulsa **Unirse**.

**Un código de un servidor de y3p** funciona una sola vez, durante 10 minutos. **Un código para S3 no caduca por sí solo**, y contiene la clave de tu almacenamiento: elimina el mensaje o el archivo cuando termines. **Un código para Google Drive u OneDrive** no incluye el acceso a la cuenta: en el nuevo dispositivo hay que iniciar sesión en la misma cuenta.

## Comprueba que funciona {#check}

y3p sincroniza mientras la bóveda está desbloqueada y y3p está visible, no en una pestaña en segundo plano. Espera hasta que la línea bajo el nombre de la bóveda empiece por **Sincronizada**. Si esa línea es un botón, púlsalo: y3p te necesita.

**Configuración → Sincronización** dice cuándo se sincronizó la bóveda por última vez y, si ahora no funciona, por qué. Hasta que vuelva a funcionar, tus cambios se quedan en este dispositivo.

**Después de una contraseña maestra o un kit nuevo,** tus otros dispositivos piden la contraseña o el kit nuevos. Hasta que los escribas ahí, los anteriores siguen abriendo la bóveda en ese dispositivo.

**Si dos dispositivos tienen el mismo nombre,** cambia el nombre de uno en **Configuración → Sincronización**. Esto también ocurre después de copiar un equipo o su perfil del navegador. Si no copiaste nada ni añadiste ningún dispositivo, puede que otra persona tenga tu bóveda: [quita ese dispositivo](#remove-a-device).

**¿Hay una contraseña, un kit o un dispositivo nuevo y no fuiste tú?** Puede que otra persona tenga uno de tus dispositivos. [Quita cada uno](#remove-a-device) que no conozcas o ya no tengas, pon enseguida otra contraseña maestra y lee [qué más hacer](./backup.md#someone-may-have-it).

## ¿No te queda ningún dispositivo? {#no-device-left}

Necesitas el **kit de recuperación más reciente** de la bóveda. Un kit normal la abre solo. **Un kit estricto también necesita la contraseña maestra actual**, pero un kit estricto anterior también sirve. La contraseña sin un kit no basta.

1. Ten listo lo que dice la [tabla de arriba](#where) para tu almacenamiento. Para un servidor de y3p, pide a su dueño el [código de dispositivo](../server.md#commands) (en inglés) cuando estés en el paso 3: funciona una sola vez, durante 10 minutos.
2. [Instala y3p](./start.md) en un nuevo dispositivo. En la primera página, pulsa **Unirse a una bóveda sincronizada**.
3. Elige **Con el kit de recuperación** y pulsa **Continuar**. Elige dónde está la bóveda, rellena lo que pide y3p o inicia sesión, y pulsa **Continuar** otra vez.
4. Escribe el **Código del kit** y pulsa **Unirse**. Con un kit estricto, y3p te pide después también la contraseña maestra.
5. Si olvidaste la contraseña maestra, bloquea la bóveda y pulsa **Usar el código del kit de recuperación** en la pantalla de bloqueo. Con un kit normal, y3p pide después una contraseña nueva.
6. [Quita el dispositivo perdido](#remove-a-device).

También puedes [restaurar una copia de seguridad](./backup.md#restore), con el kit que tenía la bóveda cuando la exportaste.

## Quita un dispositivo perdido o robado {#remove-a-device}

::: warning Quitarlo no elimina lo que tiene
Quien lo tenga puede intentar adivinar tu contraseña maestra sin límite. Cambia tus contraseñas importantes en sus sitios web y vuelve a configurar ahí los códigos de dos factores.
:::

1. En otro dispositivo, abre **Configuración → Sincronización → Dispositivos**. Pulsa **Quitar** junto al perdido.
2. Elige **Se perdió o lo robaron** y pulsa **Quitar**.
3. Termina su acceso a tu almacenamiento, como se indica abajo. Hasta entonces, puede seguir cambiando o eliminando los archivos de ahí, y quien abra la bóveda en él puede leer lo nuevo.
4. Si es posible que alguien sepa tu contraseña maestra, o la bóveda estaba abierta en el dispositivo, [copia todo a una nueva bóveda](./backup.md#someone-may-have-it).

| Lugar | Qué hacer |
|---|---|
| **Un servidor de y3p** | Nada más: su acceso ha terminado. Si un ladrón quitó primero tus dispositivos, el dueño puede [terminar todo acceso](../server.md#commands) (en inglés). Después [vuelve a conectar cada uno de tus dispositivos](../server.md#connect-a-device-again) (en inglés), con tu kit. |
| **Almacenamiento compatible con S3** | Crea ahí una clave nueva y [dásela a y3p](#another-storage-or-a-new-key). Elimina enseguida la clave anterior. |
| **Google Drive, OneDrive** | Cierra la sesión del dispositivo en tu cuenta de [Google](https://myaccount.google.com/device-activity) o de [Microsoft](https://account.microsoft.com/devices) y cambia ahí la contraseña. O [mueve la bóveda](#another-storage-or-a-new-key) a un servidor de y3p o a S3. |

## Google Drive y OneDrive {#google-drive-and-onedrive}

y3p crea la carpeta **y3p** en Google Drive, o **Apps/y3p** en OneDrive (donde **Apps** puede llamarse **Aplicaciones**). No puede ver tus otros archivos. No renombres ni muevas la carpeta, ni lo que contiene.

**Si y3p te pide que vuelvas a iniciar sesión,** pulsa **Iniciar sesión**. Puede pasar si cerraste ahí la sesión en este navegador. En la app web, cuenta con esto aproximadamente una vez por hora.

**Si la carpeta está en la papelera de ese servicio,** y3p dice **La bóveda ya no está ahí**. Tus entradas siguen en este dispositivo. Exporta una copia de seguridad, restaura la carpeta y pulsa **Reintentar**.

**Después de una nueva contraseña maestra,** Google y Microsoft pueden conservar un tiempo versiones anteriores de los archivos. Esas se abren con la contraseña anterior. Si alguien la sabe y puede entrar en esa cuenta, cambia también tus contraseñas importantes en sus sitios web.

## Otro almacenamiento o una clave nueva {#another-storage-or-a-new-key}

En un dispositivo, abre **Configuración → Sincronización → Mover o cambiar el acceso** y elige:

- **Otro almacenamiento o servidor:** y3p lee una vez más el lugar anterior y lo mueve todo. En S3, elige una carpeta sin archivos de esta bóveda. Si el lugar anterior ha desaparecido para siempre, [deja de sincronizar](#stop) aquí y configura la sincronización en el nuevo.
- **Otra clave para el mismo almacenamiento** (S3): crea primero la clave nueva. Elimina la anterior cuando todos tus dispositivos tengan la nueva, o enseguida si otra persona puede tenerla.
- **El mismo servidor tiene otra dirección:** haz esto en cada dispositivo.

Después de una mudanza o una clave nueva, actualiza también tus otros dispositivos:

1. En el primer dispositivo, elige **Dar a otro dispositivo un código de actualización** en **Mover o cambiar el acceso**. Un servidor de y3p necesita un código para cada dispositivo.
2. En el otro dispositivo, elige **Tengo un código de actualización** en el mismo sitio. Lee la contraseña del código en la primera pantalla y **no la envíes nunca**.
3. Para S3, elimina el mensaje con el código: contiene la clave de tu almacenamiento.

Hasta que un dispositivo lo haya hecho, lo que guardes en él se queda ahí y se incorpora más tarde. Si te robaron uno antes de que se mudara, [quítalo](#remove-a-device) y termina también su acceso al lugar anterior. Cuando todos los dispositivos se hayan mudado, y3p ofrece **Eliminar los archivos anteriores**.

## Dejar de sincronizar {#stop}

Abre **Configuración → Sincronización → Dejar de sincronizar**. Cada dispositivo conserva la bóveda que tiene.

- **Solo en este dispositivo:** tus otros dispositivos siguen.
- **En todos los dispositivos** (servidor de y3p): ya nadie entra, pero los archivos cifrados se quedan ahí.
- **En todos los dispositivos, y eliminar los archivos:** exporta antes una copia de seguridad. Con S3, Google Drive u OneDrive, deja primero de sincronizar en tus otros dispositivos, o pueden volver a subir la bóveda. En Google Drive y OneDrive, los archivos van a la papelera.

Si ningún dispositivo usa ya Google Drive u OneDrive, retira el permiso que diste, en [Google](https://myaccount.google.com/connections) o en [Microsoft](https://account.live.com/consent/Manage). Hazlo al final: termina la sincronización en todos tus dispositivos.
