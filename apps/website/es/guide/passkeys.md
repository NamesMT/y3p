# Llaves de acceso para sitios web

Con una llave de acceso inicias sesión en un sitio web sin contraseña. La extensión puede crear llaves de acceso, guardarlas en tu bóveda e iniciar sesión con ellas.

Esta página trata de las llaves de acceso para sitios web. La que [desbloquea el propio y3p](./start.md#passkey) es otra: la guarda tu dispositivo o tu navegador, no la bóveda.

## Antes de empezar {#before}

Un sitio web puede pedir una llave de acceso en cualquier momento. y3p se da cuenta de una de estas dos formas:

| | Qué haces | Dónde funciona |
|---|---|---|
| **Un clic** | Abre y3p en la página antes de pulsar el botón de llave de acceso del sitio web | Chrome: en esta pestaña, mientras sigas en el mismo sitio web. Firefox: solo hasta que la página se vuelva a cargar |
| **Automático** | Selecciona **Activar el acceso permanente a sitios web** durante la configuración o más tarde en **Configuración → Rellenar** | En todos los sitios web. Vuelve a cargar las páginas que ya estaban abiertas |

El acceso permanente a sitios web está desactivado al principio. Cuando lo activas, tu navegador pide acceso a todos los sitios web. y3p usa ese acceso para las solicitudes de llaves de acceso, las comprobaciones de dominios y los avisos sobre tus llaves de acceso. También permite que el [botón de acceso rápido](./fill.md#quick-button) aparezca automáticamente si está activado. [Qué lee](../privacy.md#websites-screen-and-camera) está en la política de privacidad (en inglés).

Si lo desactivas, y3p devuelve el acceso. Si [sincronizas](./sync.md) a través de un servidor o S3, puede que tu navegador vuelva a preguntar por su dirección. Permítela, o la sincronización se detiene.

## Crea una llave de acceso {#create}

1. Inicia sesión en el sitio web y busca la sección de llaves de acceso en la configuración de tu cuenta, a menudo en “Seguridad”.
2. En esa página, abre y3p desde la barra de herramientas y desbloquea tu bóveda. Si el acceso permanente está activado y tu bóveda está abierta, puedes saltarte este paso.
3. En el sitio web, elige añadir una llave de acceso.
4. Una ventana pequeña de y3p pregunta **¿Crear una llave de acceso?** Comprueba el sitio web y la cuenta, elige una bóveda si tienes varias y pulsa **Crear llave de acceso**.

La llave de acceso es una entrada propia, en **Contraseñas**. Si también tienes una contraseña para esa cuenta, cada una de las dos entradas muestra la otra en **Misma cuenta**.

**Conserva otra forma de iniciar sesión,** al menos hasta que hayas entrado una vez con la llave de acceso. Y [exporta una nueva copia de seguridad](./backup.md#export): las anteriores no tienen la llave de acceso.

## Inicia sesión {#sign-in}

1. Sin acceso permanente a sitios web, pulsa primero el botón de y3p en la barra de herramientas.
2. Pulsa el botón de llave de acceso del sitio web.
3. Se abre la ventana de y3p. Mira el sitio web, elige la cuenta si hay varias y pulsa **Iniciar sesión**.

- **¿Tu bóveda ya está abierta?** Basta con pulsar **Iniciar sesión**, aunque el sitio web exija verificar tu identidad. y3p le indica que tu identidad está verificada porque desbloqueaste la bóveda. Por eso, mientras esté abierta, cualquiera que use tu ordenador puede iniciar sesión allí. Añade el [bloqueo adicional](#extra-lock) a una llave de acceso si quieres que y3p pregunte cada vez.
- **¿y3p está bloqueado?** La ventana te pide que lo desbloquees, si alguna de tus bóvedas tiene llaves de acceso. Si no, se encarga el navegador.
- **¿Quieres usar otra llave de acceso,** por ejemplo una de tu teléfono o de una llave de seguridad? Pulsa **Usar el navegador o una llave de seguridad**.
- **Algunos sitios web preguntan mientras se carga la página,** para ofrecer llaves de acceso en el campo de inicio de sesión. Si y3p está desbloqueado y tiene una, aparece un número en su botón: abre y3p y pulsa **Iniciar sesión con una llave de acceso**. Sin acceso permanente a sitios web, abre y3p una vez en esta página, después vuelve a abrirlo y pulsa **Volver a cargar la página**. En Firefox hace falta esa opción.

::: warning y3p nunca pide tu contraseña maestra dentro de una página web
Solo la pide en su propia ventana, en su ventana emergente y en su página completa. Si un sitio web muestra un recuadro que se parece a y3p, no escribas nada en él.
:::

## Con el bloqueo adicional {#extra-lock}

Una llave de acceso también puede tener el [bloqueo adicional](./extra-lock.md). Entonces y3p pregunta cada vez que inicias sesión con ella. En Chrome, si configuraste [biometría o una llave de acceso para desbloquear y3p](./start.md#passkey), **Iniciar sesión** empieza esa comprobación directamente. Cancélala para usar en su lugar tu contraseña maestra o un kit de recuperación normal. En Firefox, usa uno de estos dos.

**Revisa tanto la contraseña como la llave de acceso.** Si comparten una entrada importada, un solo bloqueo protege ambas. Si son entradas separadas, bloquea cada una. y3p sugiere entradas coincidentes cuando la cuenta y el sitio web coinciden, pero puede pasar por alto una si el inicio de sesión usa otra dirección.

## En tus otros dispositivos {#devices}

La [sincronización](./sync.md) lleva tus llaves de acceso a tus otros dispositivos, como todo lo que hay en la bóveda. Puedes iniciar sesión con ellas donde funcione la extensión. La [app web](./web.md) las muestra, pero no puede iniciar sesión con ellas en sitios web, así que en un teléfono todavía no funciona.

## Elimina una llave de acceso {#remove}

**Si es tu única forma de iniciar sesión, añade otra en el sitio web primero.**

1. Elimina la llave de acceso en el sitio web, en la configuración de tu cuenta.
2. Mueve su entrada en y3p a la papelera.

La papelera sola no basta: el sitio web sigue aceptando esa llave de acceso, y alguien con una copia antigua de tu bóveda podría usarla.

## Una llave de acceso para varios dominios {#related-origins}

Una empresa puede permitirte usar una llave de acceso de `example.com` en `https://shop.example.org`. Con el acceso permanente a sitios web activado, y3p comprueba la lista pública en `https://example.com/.well-known/webauthn` antes de ofrecerte crear o usar esa llave de acceso. La lista debe incluir la dirección exacta del sitio que hace la solicitud, incluido cualquier puerto especial.

Comprueba ambos nombres en la ventana de y3p antes de aprobar. Si no reconoces alguno de los dos, cancela.

Esto solo funciona en una página HTTPS de nivel superior. En Firefox también requiere los permisos de datos concedidos para la sincronización. Si la comprobación falla o tarda demasiado, el navegador se encarga de la solicitud.

## Cuando un sitio informa de un cambio {#signals}

Algunos sitios web avisan al navegador cuando dejan de aceptar una llave de acceso o cambian el nombre de una cuenta. En los navegadores compatibles con estos avisos, abre y3p en el mismo sitio antes de que pasen 15 minutos y desbloquea la bóveda correspondiente. Pulsa **Revisar** para ver la entrada o **Cerrar** para descartar el aviso. El aviso por sí solo nunca cambia nombres ni elimina nada.

Revisa la cuenta en el sitio web antes de eliminar una llave de acceso. Asegúrate de tener otra forma de iniciar sesión.

## Qué no funciona {#limits}

- **Una solicitud que empezó antes de que abrieras y3p.** Cierra la ventana de llaves de acceso del navegador, abre y3p una vez y pulsa de nuevo el botón del sitio web.
- **Otra dirección del mismo sitio web.** Sin acceso permanente a sitios web, pasar de `example.com` a `login.example.com` requiere otro clic en y3p.
- **Un recuadro de inicio de sesión de otro sitio web dentro de una página.** Solo funciona en Chrome, solo con acceso permanente a sitios web y solo para iniciar sesión.
- **Un segundo gestor de contraseñas.** En una página solo puede responder uno. Si y3p dice **Otra extensión gestiona las llaves de acceso aquí**, desactívalas en la otra.
- **Sitios web que exigen un dispositivo concreto.** Algunos bancos y empresas rechazan las llaves de acceso que se pueden copiar, como las de y3p.
- **Apps fuera del navegador** y páginas donde no pueden funcionar extensiones, como la Chrome Web Store.
- **Llaves de acceso de otros lugares.** y3p puede traerlas de [Bitwarden](./import.md#bitwarden) y de [su propio archivo JSON](./import.md#json). Para todas las demás, crea una nueva en el sitio web.

Si y3p no puede hacer algo, deja la solicitud al navegador. Entonces puedes usar una llave de acceso guardada ahí, en tu teléfono o en una llave de seguridad.

## Qué averigua un sitio web {#websites-learn}

- **Cuando creas o usas una llave de acceso,** el sitio web recibe una clave pública o una firma, y el identificador de cuenta que él mismo eligió. Nunca recibe la clave privada. Unos pocos sitios web piden también un secreto derivado de la llave de acceso, para cifrar algo.
- **Puede saber que usas y3p.** Cada llave de acceso dice que la creó y3p. Un sitio web donde y3p está activo puede notarlo incluso sin llave de acceso.
