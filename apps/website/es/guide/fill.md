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
| **El teclado** | Pulsa <kbd>Alt</kbd>+<kbd>Mayús</kbd>+<kbd>F</kbd>. Si encaja exactamente una entrada y no tiene el [bloqueo adicional](./extra-lock.md), se rellena enseguida. Si no, se abre la ventana emergente: escribe para buscar, elige con las flechas y pulsa Intro. |
| **El botón derecho del ratón** | Haz clic en el campo y elige **Rellenar con y3p**. Se abre la ventana emergente: haz clic en una entrada. |

y3p nunca envía un formulario: pulsa tú el botón del sitio web.

**Para el botón derecho del ratón**, activa primero **Configuración → Rellenar → Rellenar desde el menú del clic derecho**.

**En Windows**, Alt+Mayús también puede cambiar el idioma del teclado. Elige otras teclas en `chrome://extensions/shortcuts`. En Firefox, mira [aquí](./firefox.md#differences).

### En un sitio web nuevo {#new-website}

Abriste la ventana emergente con el teclado o el botón derecho y eliges una entrada que todavía no es para este sitio web. Entonces y3p la copia y pregunta:

- **Permitir y rellenar** añade el sitio web a la entrada. Intro, o un segundo clic en la entrada, hace lo mismo.
- **Rellenar una vez** no lo añade. <kbd>Ctrl</kbd>+clic en la entrada, o <kbd>Ctrl</kbd>+<kbd>Intro</kbd>, lo hace enseguida.

**Si la entrada ya es de otro sitio web, fíjate bien en la dirección:** este puede ser falso. En ese caso, y3p solo rellena con uno de estos dos botones.

## ¿Por qué no se rellenó? {#why-not}

- **La dirección no es uno de los sitios web de la entrada.** Compáralas letra por letra. Si no conoces la dirección, puede ser un sitio web falso: no lo permitas.
- **La página no tiene https.** y3p no rellena ahí, porque otros en la red podrían leerlo.
- **El recuadro de inicio de sesión pertenece a otro sitio web.** Algunas páginas muestran uno dentro de sí mismas. y3p no lo rellena.
- **y3p no encontró nada que rellenar.** Deja fuera los campos de los que no está seguro. En ese caso, copia y pega.
- **Es una página del propio Chrome.** Las extensiones no pueden rellenar ahí.
- **Encajan varias entradas, la bóveda está bloqueada o la entrada tiene el bloqueo adicional.** Entonces las teclas abren la ventana emergente, donde desbloqueas y eliges.

Copiar funciona siempre, también en un sitio web falso. **Mira la dirección antes de pegar.**
