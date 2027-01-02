# Primeros pasos

## Elige una app {#choose-an-app}

| App | Para quién es |
|---|---|
| **Extensión de Chrome** | [Chrome 157](../../../../docs/chrome-versions.md "Chrome 150 a 156 también sirve, con menos funciones. Por ejemplo, y3p no puede borrar por sí solo del portapapeles las contraseñas copiadas.") o posterior en un equipo. Puede [rellenar sitios web](./fill.md) e [iniciar sesión con llaves de acceso](./passkeys.md), y es menos probable que Chrome elimine tu bóveda ahí. [Instalarla](#install) |
| **App web** | Una alternativa rápida para todas las plataformas, en el teléfono y en el equipo. En un iPhone o iPad, o en Safari en un Mac, instálala **antes** de crear una bóveda. [Instalar la app web](./web.md#install) |

**¿Firefox en un equipo?** También hay una extensión para él: [y3p en Firefox](./firefox.md) explica en qué punto está y qué cambia.

**¿Ya tienes una bóveda?** Consigue primero la app. Luego, en su primera página, elige:

- **Restaurar una copia de seguridad**, si tienes un archivo de copia de seguridad y su kit. [Cómo restaurarla](./backup.md#restore)
- **Unirse a una bóveda sincronizada**, si la sincronizas. [Con otro dispositivo](./sync.md#another-device), o [sin ninguno](./sync.md#no-device-left)

## Instalarla desde Chrome Web Store {#install}

1. Abre [la página de y3p en Chrome Web Store](https://chromewebstore.google.com/detail/y3p-authenticator-officia/jdinbnhdmjdijmhglhphihcplkpapakl). Mira la dirección: debe empezar por `https://chromewebstore.google.com/` y terminar en `jdinbnhdmjdijmhglhphihcplkpapakl`.
2. Pulsa **Añadir a Chrome** (o **Agregar a Chrome**) y confirma.
3. Pulsa la pieza de rompecabezas de la barra de herramientas y fija y3p.
4. Pulsa el botón de y3p en la barra de herramientas y después **Configurar y3p**. Se abre la primera página.

Chrome actualiza y3p por sí solo.

::: warning No elimines nunca y3p
Si eliminas la extensión de Chrome, se borran tus bóvedas y todo lo demás que y3p tiene en este navegador. [Exporta antes una copia de seguridad](./backup.md#export).
:::

## Cargarla desde una carpeta {#load-it-from-a-folder}

Solo lo necesitas para una versión que no está en la tienda, o para una que has creado tú. En ese caso, actualizas y3p por tu cuenta. Descarga `y3p-extension-<version>.zip` de las [versiones](https://github.com/NamesMT/y3p/releases), o [créala tú](https://github.com/NamesMT/y3p/blob/main/apps/extension/README.md) (en inglés).

1. Descomprime el zip en un lugar donde se vaya a quedar, como `C:\y3p` en Windows. Chrome lee los archivos de ahí cada vez que se inicia.
2. Abre `chrome://extensions` y activa **Modo de desarrollador** (o **Modo Desarrollador**), arriba a la derecha. Déjalo activado: sin él, Chrome desactiva y3p.
3. Pulsa **Cargar extensión sin empaquetar** (en España, **Cargar descomprimida**) y elige la carpeta que contiene `manifest.json`.
4. Comprueba el ID que aparece bajo el nombre “y3p authenticator - oficial”. Debe ser `jdinbnhdmjdijmhglhphihcplkpapakl`. Es el mismo esté donde esté la carpeta, y tus bóvedas están ligadas a él.
5. Pulsa la pieza de rompecabezas de la barra de herramientas y fija y3p.
6. Pulsa el botón de y3p en la barra de herramientas y después **Configurar y3p**. Se abre la primera página.

## Crea tu primera bóveda {#first-run}

A partir de aquí, la extensión y la app web son iguales.

1. Elige un aspecto y pulsa **Crear una bóveda**.
2. Ponles nombre a la bóveda y a este dispositivo.
3. Pulsa **Sugerir 5 palabras al azar**, anota las palabras y escríbelas una vez más. O escribe dos veces una contraseña maestra propia, de al menos 8 caracteres. **Nadie puede restablecerla.**
4. Para mantener separados los códigos y las contraseñas, activa **Configurar después una bóveda aparte para contraseñas**. Esa bóveda necesita otra contraseña, y su propio kit y copia de seguridad.
5. Pulsa **Crear bóveda**.

## Guarda tu kit {#save-your-kit}

Un kit de recuperación es un código en papel. Sin él, una copia de seguridad se abre solo en este dispositivo, incluso si sabes tu contraseña maestra.

1. Elige **Normal** o **Estricto**, y pulsa **Mostrar mi kit**. Un kit normal ayuda si olvidas tu contraseña. Uno estricto necesita siempre también la contraseña. [Compáralos](./backup.md#save-your-kit)
2. Pulsa **Imprimir kit** o anota el código.
3. Pulsa **Ya lo guardé**, escribe el grupo que te pide y3p y pulsa **Confirmar**.

## Desbloquear con biometría/llave de acceso {#passkey}

La app web y la extensión de Chrome también se pueden desbloquear con biometría o una llave de acceso. Con eso te bastan tu huella, tu rostro o un PIN. La llave de acceso puede estar, por ejemplo, en Windows Hello, el Gestor de contraseñas de Google o el Llavero de iCloud, o en una llave de seguridad.

Esta llave de acceso solo abre y3p. Las [llaves de acceso para sitios web](./passkeys.md) son otras: y3p las guarda en la bóveda e inicia sesión en los sitios web con ellas.

1. Abre **Configuración**, luego **Desbloqueo**, y activa **Desbloquear con biometría/llave de acceso**.
2. Escribe tu contraseña maestra y pulsa **Activar**. Tu navegador te preguntará dónde guardar la llave de acceso, y te pedirá tu huella, tu rostro o tu PIN.

- **Quien pueda desbloquear tu dispositivo podrá entonces abrir la bóveda,** también las entradas con el [bloqueo adicional](./extra-lock.md). Déjalo desactivado si otras personas conocen su PIN o el de la llave de acceso, o tienen su huella guardada en él.
- y3p te sigue pidiendo la contraseña maestra de vez en cuando para que no la olvides.
- Vale para una sola bóveda en un solo dispositivo. Una nueva contraseña maestra lo desactiva.
- Si lo desactivas, puede que una llave de acceso llamada “y3p” se quede en tu gestor de contraseñas. Ya no abre nada y puedes eliminarla allí.

Hace falta un navegador y un sistema recientes, y no todos los lugares para llaves de acceso lo permiten. Si el tuyo no puede, y3p te lo dice y puedes elegir otro.

## Añade tu primera entrada {#first-entry}

1. Pulsa el botón con el signo más junto al campo de búsqueda.
2. Escribe un **Nombre** y la **Clave de configuración** que muestra el sitio web.
3. Pulsa **Guardar**.

También puedes [escanear un código QR](./import.md#qr-code) o [traer tus códigos y contraseñas desde otra app](./import.md). Para una contraseña, abre primero **Contraseñas**.

Para copiar una entrada, haz clic en ella en la ventana emergente de la extensión, o tócala en la lista en un teléfono. En una ventana ancha, haz clic en ella y pulsa **Copiar**.

## Guarda los códigos de recuperación de un sitio web {#recovery-codes}

Muchos sitios web te dan códigos para iniciar sesión sin tu segundo paso. Guárdalos en la entrada:

1. Abre la entrada en la página completa y pulsa **Editar** y luego **Añadir códigos de recuperación**.
2. Pega los códigos, uno por línea. Si venían con números o en columnas, pulsa **Quitar números y separar columnas**.
3. Pulsa **Guardar**.

Para verlos y copiarlos, pulsa **Mostrar** debajo de **Códigos de recuperación**. Marca **Usado** junto a cada código que hayas usado.

**Guarda también una copia en otro lugar,** por ejemplo en papel. Si pierdes tu bóveda, los códigos que solo están en ella no te servirán. No son tu [kit de recuperación](./backup.md#save-your-kit), que abre y3p.

## Haz una copia de seguridad {#make-a-backup}

[Exporta una copia de seguridad](./backup.md#export) ahora, antes de depender de y3p. Habrás terminado cuando veas **Copia de seguridad guardada**. Guarda el archivo y el kit en lugares distintos, lejos de este dispositivo.

Después puedes [configurar la sincronización](./sync.md).

## Cambia más ajustes {#advanced}

En **Configuración → Avanzado** está lo que la mayoría nunca necesita cambiar:

- **Espera hasta que funcionen los botones de llaves de acceso:** medio segundo al principio. Evita que un clic destinado al sitio web responda a y3p por accidente. Solo en la extensión.
- **Ocultar las contraseñas mostradas tras:** 30 segundos al principio. También vale para los códigos, tokens y notas que muestres.
- **Recordarme mi contraseña maestra:** cada 7 días al principio. Vale si desbloqueas con biometría/llave de acceso.
- **Quitar lo copiado del portapapeles tras:** en la app web. En la extensión está en **Rellenar**.

## Actualizar la extensión {#update}

::: warning No pulses nunca Quitar
**Quitar** en Chrome elimina tus bóvedas y todo lo demás que y3p tiene en este equipo.
:::

Chrome actualiza por sí solo la extensión de la tienda. Solo si la has cargado desde una carpeta:

1. [Exporta una copia de seguridad](./backup.md#export).
2. Reemplaza los archivos de la carpeta de y3p por los de la nueva [versión](https://github.com/NamesMT/y3p/releases).
3. Abre `chrome://extensions` y pulsa la flecha circular en la tarjeta de y3p.
