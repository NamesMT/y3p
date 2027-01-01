# Rellenar sitios web

Solo la extensión puede rellenar sitios web. En la app web, copia y pega. Para iniciar sesión sin contraseña, mira [Llaves de acceso para sitios web](./passkeys.md).

## Permite un sitio web {#allow}

Cada entrada tiene sus propios sitios web, y ahí la rellena y3p. En cualquier otro, [pregunta primero](#new-website). Hay dos formas más de añadir uno:

- **En la entrada:** escribe la dirección en **Sitio web** y guarda. En **Coincidencia**, elige **Y subdominios** si también vale para direcciones como `login.example.com`.
- **En la ventana emergente:** copia un código mientras estás en el sitio web. Si y3p pregunta si puede rellenar ahí, mira la dirección y pulsa **Permitir**.

## Rellena un inicio de sesión {#fill}

| Con | Haz esto |
|---|---|
| **La ventana emergente** | Pulsa **Rellenar en** con el nombre del sitio web. |
| **El icono de y3p** | Haz clic en un campo de contraseña o de código, pulsa el icono que aparece al lado y elige una entrada en la ventana emergente. |
| **El teclado** | Pulsa <kbd>Alt</kbd>+<kbd>Mayús</kbd>+<kbd>F</kbd>. Si encaja exactamente una entrada y no tiene el [bloqueo adicional](./extra-lock.md), se rellena enseguida. Si no, se abre la ventana emergente: escribe para buscar, elige con las flechas y pulsa Intro. |
| **El botón derecho del ratón** | Haz clic en el campo y elige **Rellenar con y3p**. Se abre la ventana emergente: haz clic en una entrada. |

y3p nunca envía un formulario: pulsa tú el botón del sitio web.

**Para el botón derecho del ratón**, activa primero **Configuración → Rellenar → Rellenar desde el menú del clic derecho**.

**En Windows**, Alt+Mayús también puede cambiar el idioma del teclado. Elige otras teclas en `chrome://extensions/shortcuts`. En Firefox, mira [aquí](./firefox.md#differences).

### El botón de acceso rápido {#quick-button}

**Mostrar botón de acceso rápido en los campos** está activado desde el principio. Primero abre y3p en la página desde la barra de herramientas o pulsa <kbd>Alt</kbd>+<kbd>Mayús</kbd>+<kbd>F</kbd>. El atajo también puede rellenar enseguida una entrada que encaje. Para generar una contraseña sin rellenar nada, abre y3p desde la barra de herramientas.

Con el [acceso permanente a sitios web](./passkeys.md#before), el botón aparece automáticamente. Puedes cambiar cada opción por separado durante la configuración o en **Configuración → Rellenar**.

El icono aparece en la página principal, junto al campo de contraseña o de código en el que hiciste clic. Pulsa Escape para ocultarlo. Elige la cuenta en la ventana emergente de y3p, aunque solo encaje una. Si encaja una sola entrada, el atajo de teclado de arriba puede rellenarla en un paso.

Para crear una contraseña, pulsa el icono junto a un campo de contraseña y luego **Generar una contraseña → Usar esta contraseña**. Mira el sitio web, escribe el nombre de tu cuenta y pulsa **Guardar**. Esto crea una entrada en la bóveda elegida. No cambia tu cuenta en el sitio web. Si el campo es para una contraseña nueva, copia la contraseña generada y pégala en el formulario.

### En un sitio web nuevo {#new-website}

Abriste la ventana emergente con el botón de acceso rápido, el teclado o el botón derecho y eliges una entrada que todavía no es para este sitio web. Entonces y3p la copia y pregunta:

- **Permitir y rellenar** añade el sitio web a la entrada. Intro, o un segundo clic en la entrada, hace lo mismo.
- **Rellenar una vez** no lo añade. <kbd>Ctrl</kbd>+clic en la entrada, o <kbd>Ctrl</kbd>+<kbd>Intro</kbd>, lo hace enseguida.

**Si la entrada ya es de otro sitio web, fíjate bien en la dirección:** este puede ser falso. En ese caso, y3p solo rellena con uno de estos dos botones.

## Guarda los datos de acceso {#save}

Escribe tu cuenta y tu contraseña en el sitio web. Antes de enviarlas, abre y3p desde la barra de herramientas y pulsa **Guardar los datos de acceso de esta página**. Revisa el formulario y pulsa **Guardar**.

**Para que y3p pregunte solo,** activa el [acceso permanente a sitios web](./passkeys.md#before) y **Ofrecer guardar los datos de acceso**, durante la configuración o en **Configuración → Rellenar**. Después de iniciar sesión, registrarte o cambiar una contraseña, una pequeña barra en la página pregunta si quieres guardar los datos. Pulsa **Guardar** y se abrirá y3p. Actualiza una entrada que ya tengas o elige **Guardar como nueva**.

- **Mientras y3p está bloqueado,** también pregunta, porque entonces no puede saber si los datos ya están guardados. Desbloquéalo para guardarlos.
- Con **Ahora no**, y3p no vuelve a preguntar en ese sitio web hasta que cierres el navegador.
- Si no respondes en 5 minutos o se bloquea una bóveda, y3p olvida los datos.
- y3p no pregunta en ventanas privadas ni por un cuadro de inicio de sesión que pertenece a otro sitio web.

**¿También pregunta el navegador?** Desactiva el guardado en la configuración de su propio gestor de contraseñas.

## ¿Por qué no se rellenó? {#why-not}

- **La dirección no es uno de los sitios web de la entrada.** Compáralas letra por letra. Si no conoces la dirección, puede ser un sitio web falso: no lo permitas.
- **La página no tiene https.** y3p no rellena ahí, porque otros en la red podrían leerlo.
- **El recuadro de inicio de sesión pertenece a otro sitio web.** Algunas páginas muestran uno dentro de sí mismas. y3p no lo rellena.
- **y3p no encontró nada que rellenar.** Deja fuera los campos de los que no está seguro. En ese caso, copia y pega.
- **Es una página del propio Chrome.** Las extensiones no pueden rellenar ahí.
- **Encajan varias entradas, la bóveda está bloqueada o la entrada tiene el bloqueo adicional.** Entonces las teclas abren la ventana emergente, donde desbloqueas y eliges.

Copiar funciona siempre, también en un sitio web falso. **Mira la dirección antes de pegar.**
