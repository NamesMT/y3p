# y3p en Firefox

La extensión también funciona en Firefox 153 o posterior, en un equipo. Esta página solo explica lo que cambia ahí: para lo demás, sigue con [Primeros pasos](./start.md). En un teléfono, usa la [app web](./web.md).

## Instálala {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info La extensión todavía no está en la tienda de Mozilla
Mientras tanto, usa la [app web](./web.md#install) en Firefox. Más adelante puedes sincronizar tu bóveda con la extensión.
:::

</div>

1. Abre <a :href="$frontmatter.firefoxStore">la página de y3p en addons.mozilla.org</a>. Mira la dirección: debe empezar por `https://addons.mozilla.org/`.
2. Pulsa **Agregar a Firefox** y después **Añadir**.
3. Pulsa la pieza de rompecabezas de la barra de herramientas, luego el engranaje junto a y3p, y elige **Fijar a la barra de herramientas** (o **Anclar a la barra de herramientas**).
4. Pulsa el botón de y3p en la barra de herramientas, después **Configurar y3p**, y [crea tu primera bóveda](./start.md#first-run).

Firefox actualiza y3p por sí solo.

::: warning No elimines nunca y3p
Si eliminas la extensión de Firefox, se borran tus bóvedas y todo lo demás que y3p tiene en este navegador. [Exporta antes una copia de seguridad](./backup.md#export).
:::

## Qué te pregunta Firefox {#permissions}

- **Al instalarla,** Firefox dice que y3p puede introducir datos en el portapapeles, algo que necesita para copiar, y que no requiere recopilación de datos.
- **Al configurar la [sincronización](./sync.md),** Firefox pregunta si y3p puede acceder a la dirección de tu almacenamiento, y si puede recopilar información de autenticación e información de identificación personal. Con Google Drive y OneDrive solo hace la segunda pregunta.
- **Al activar [Funcionar en todos los sitios](./passkeys.md#before),** Firefox pide acceso a todos los sitios web.
- **Al escanear con la cámara,** Firefox pregunta si y3p puede usarla.

Firefox lo llama así siempre que salen datos del navegador, aunque vayan a tu propio servidor. **Nosotros no recibimos nada.** y3p envía tu bóveda cifrada, y solo al almacenamiento que elegiste. Pulsa **Permitir**; si no, y3p no puede sincronizar.

Para retirar un permiso, abre `about:addons`, elige y3p y después **Permisos y datos**. Sin ellos, y3p deja de sincronizar hasta que los concedas de nuevo. Cuando dejas de sincronizar la última bóveda, y3p los devuelve por sí solo.

## Qué cambia respecto a Chrome {#differences}

- **No se desbloquea con biometría ni con una llave de acceso.** Firefox todavía no ofrece eso a las extensiones, así que escribes tu contraseña maestra. La [app web sí puede](./start.md#passkey).
- **Las [llaves de acceso para sitios web](./passkeys.md) requieren más clics.** Sin **Funcionar en todos los sitios**, vuelve a abrir y3p cada vez que se haya cargado la página. Las solicitudes que un sitio web hace mientras se carga necesitan esa opción, y los recuadros de inicio de sesión de otro sitio web dentro de una página no funcionan.
- **Sin ventanas privadas.** y3p no funciona en ellas, ni tampoco si Firefox está configurado para no recordar nunca el historial.
- **Las copias de seguridad van a tus descargas.** Después, elige el archivo otra vez para que y3p pueda comprobarlo. Solo entonces cuenta.
- **Otras teclas para rellenar:** abre `about:addons`, pulsa el engranaje y elige **Administrar atajos de extensiones**.
- **Páginas donde y3p no puede rellenar:** las del propio Firefox y algunas de Mozilla, como addons.mozilla.org. Ahí, copia.
- **Menos protección frente a archivos maliciosos.** Una parte separada de y3p lee las imágenes y los archivos que importas. En Chrome, el navegador la aísla de la red y de tus bóvedas. En Firefox lo hace el propio y3p, y esa protección es más débil. Importa solo archivos en los que confíes.
