# Importar y exportar

## Importar desde otra app {#apps}

Abre **Configuración → Importar y exportar → Importar de otra app**.

- **En un teléfono,** pulsa el engranaje arriba y elige **Importar y exportar** en la lista.
- **En una pantalla ancha,** también puedes pulsar **Importar** junto al campo de búsqueda.
- **En la ventana emergente de la extensión,** pulsa primero **Abrir la página completa**.

Ves una lista antes de que se guarde nada. Indica lo que y3p no puede incorporar, como los códigos que cuentan usos (HOTP) y los de Steam. Conserva la otra app para esos.

### Google Authenticator {#google-authenticator}

1. En el teléfono, abre su menú, **Transferir cuentas**, **Exportar cuentas** (en algunas versiones, **Transferir códigos**, **Exportar códigos**). Elige como máximo 3 cuentas cada vez: así los códigos QR son más fáciles de leer.
2. En y3p, elige **Google Authenticator**, después **Encender cámara**, y permite usar la cámara.
3. Sostén el teléfono frente a la cámara, a una distancia de 15 a 25 cm. Si hay varios códigos QR, muéstralos uno tras otro.

**¿Está y3p en el mismo teléfono?** Haz una captura de pantalla de cada código QR, si el teléfono te deja, y pulsa **Abrir o pegar una imagen**. O importa en un equipo y [sincroniza](./sync.md).

### 2FAS {#2fas}

1. En el teléfono, abre **Configuración**, **Respaldo 2FAS** (2FAS Backup) y exporta un archivo, mejor con contraseña. Pásalo al dispositivo con y3p.
2. En y3p, elige **2FAS** y después **Abrir el archivo**. Si tiene contraseña, escríbela y pulsa **Abrir**.

### authenticator.cc {#authenticator-cc}

1. En esa extensión, abre **Preferencias**, **Copia de seguridad** y descarga un archivo. Si pusiste una contraseña ahí, elige el archivo con la contraseña.
2. En y3p, elige **authenticator.cc** y después **Abrir el archivo**.

Una descarga sin contraseña suele ser un archivo de texto, que no puede llevar claves hexadecimales. Si y3p indica que esas entradas quedaron fuera, pon una contraseña en esa extensión y elige el archivo con la contraseña.

### Bitwarden {#bitwarden}

1. En la aplicación web de Bitwarden, abre **Configuración**, **Exportar**. La extensión y la aplicación de escritorio también pueden exportar.
2. Elige el formato **.json (Encrypted)** y el tipo **Protegida con contraseña**, y escribe una contraseña nueva para el archivo.
3. En y3p, elige **Bitwarden** y después **Abrir el archivo**. Escribe la contraseña del archivo y pulsa **Abrir**.

**Cuenta restringida** es el tipo equivocado: solo tu cuenta de Bitwarden puede abrir un archivo así. y3p también lee **.json** y **.csv**, pero no están cifrados: elimínalos pronto. De los dos, **.json** es mejor: el archivo CSV solo tiene inicios de sesión y notas, sin llaves de acceso, contraseñas anteriores ni reglas de los sitios web. y3p no puede abrir **.zip**.

JSON trae las llaves de acceso que usan ES256 en P-256. La primera se queda con su inicio de sesión, aunque no tenga contraseña. Cada llave de acceso adicional se convierte en una entrada aparte. Un código de un solo uso también tiene su propia entrada si hay una contraseña o una llave de acceso. También vienen las notas y, desde JSON, las contraseñas anteriores. Los inicios de sesión archivados están en la lista, sin elegir al principio.

| En Bitwarden | En y3p |
|---|---|
| Sitio web con la regla **Dominio base** | Esta dirección y sus subdominios |
| **Servidor**, **Empieza con** o **Exacta**, o ninguna regla propia | Solo esta dirección. y3p mira el servidor, no la ruta |
| **Expresión regular** o **Nunca** | Queda fuera |

Un sitio web sin regla propia sigue tu ajuste predeterminado de Bitwarden, que no está en el archivo.

**Esto se queda en Bitwarden:** llaves de acceso que y3p no puede leer, campos personalizados, tarjetas, identidades, notas seguras, claves SSH, archivos adjuntos y códigos de Steam. La lista indica cada entrada a la que le falta algo. También dice si había carpetas o colecciones. Tampoco se importan los favoritos ni la petición de la contraseña maestra antes de abrir una entrada.

**¿Una organización comparte inicios de sesión contigo?** No están en la exportación de tu propia caja fuerte. La organización tiene su propia exportación.

### Comprueba tus códigos {#check-your-codes}

1. Revisa la lista y pulsa **Importar**. El botón también dice cuántos códigos son.
2. Pulsa **Exportar una copia de seguridad** y [guarda el archivo cifrado](./backup.md#export). Hasta entonces, los códigos nuevos están solo en este dispositivo.
3. Abre **Códigos** y compara algunos con la otra app. Ambas deben mostrar lo mismo al mismo tiempo.
4. Si no quedó nada fuera, elimina el archivo exportado y todas las imágenes de los códigos QR, también de la papelera y de cualquier nube que los haya copiado. Cualquiera que los tenga puede generar tus códigos.

**Conserva la otra app**, con sus códigos dentro.

::: warning ¿Quedó algo fuera?
Entonces el archivo exportado o una imagen puede ser su única copia. Guárdalo en un lugar seguro y elimínalo solo cuando ya no lo necesites.
:::

## Contraseñas desde un archivo CSV {#csv}

**Un archivo CSV no está cifrado.** Cualquiera que lo tenga puede leer tus contraseñas. No lo guardes en una carpeta sincronizada o compartida.

1. En el otro navegador o app, exporta las contraseñas como CSV. En Chrome, está en `chrome://password-manager/settings`.
2. En y3p, abre [la importación](#apps), elige **Contraseñas (CSV)** y después **Abrir el archivo**.
3. Revisa la lista y pulsa **Importar**. El botón también dice cuántas entradas son.
4. Pulsa **Exportar una copia de seguridad** y [guarda el archivo cifrado](./backup.md#export).
5. Inicia sesión en algunos sitios web con las contraseñas nuevas.
6. Si quedó algo fuera, copia lo que necesites del archivo CSV: puede ser la única copia. Después elimina el archivo, también de la papelera.

y3p lee los archivos de Chrome, Edge, Firefox, Safari, 1Password, LastPass, Bitwarden, Dashlane y Proton Pass. Para otra app, la primera línea debe tener estos nombres de columnas: `password`, y un nombre o un sitio web. Para Bitwarden, es mejor [su archivo JSON](#bitwarden).

| En y3p | Columna en el archivo |
|---|---|
| Contraseña | `password` |
| Nombre | `name` o `title` |
| Sitio web | `url` o `website` |
| Cuenta | `username`, o `email` si está vacío |
| Notas | `note`, `notes` o `extra` |
| Un código, como entrada propia | `otpauth`, `totp` u `otpsecret`, con un enlace de configuración |

**No se importa nada más del archivo**, por ejemplo carpetas o tarjetas de crédito. La lista te avisa de esas columnas. También indica las entradas sin contraseña y los sitios web que y3p no puede incorporar, como los que usan `http`.

## Un archivo de y3p {#json}

El archivo JSON de [**Exportar sin cifrar**](#move-out) puede volver. Abre [la importación](#apps), elige **y3p (JSON)** y después **Abrir el archivo**. El archivo no está cifrado: elimínalo cuando ya no lo necesites.

**JSON no conserva los bloqueos adicionales.** Después de importar, [añade el bloqueo adicional](./extra-lock.md) de nuevo a cada entrada que lo necesite. Para conservar los bloqueos, restaura una copia de seguridad cifrada en su lugar.

Las versiones anteriores también vuelven, pero con la fecha de la importación. Lo que estaba en la papelera aparece en la lista y no está seleccionado al principio.

El archivo no tiene kit ni dispositivos. Para recuperar una bóveda completa, [restaura una copia de seguridad cifrada](./backup.md#restore).

## Un solo código QR {#qr-code}

- **En un sitio web, con la extensión:** abre ahí la ventana emergente y pulsa **Buscar un código QR en esta página**.
- **En papel o en otra pantalla:** en **Códigos**, pulsa el botón con el signo más, **Añadir un código**, después **Leer un código QR** y **Usar la cámara**. Desde la ventana emergente, esto abre la página completa.
- **En el teléfono que tienes en la mano:** haz una captura de pantalla. Pulsa **Añadir un código**, **Leer un código QR** y **Abrir una imagen**.

Después pulsa **Guardar**. Elimina la captura de pantalla cuando el código funcione.

## Mudarse a otra app {#move-out}

::: warning Estos archivos no están cifrados
Cualquiera que consiga uno puede leerlo. No lo guardes en una carpeta sincronizada o compartida. Ninguno es una copia de seguridad: solo [una cifrada](./backup.md#export) recupera una bóveda con su kit y sus dispositivos.
:::

| Opción | Contiene | Le falta |
|---|---|---|
| **Todo, como JSON** | Contraseñas, llaves de acceso, códigos, códigos de recuperación, tokens, notas, versiones anteriores y la papelera | El kit, los dispositivos y los bloqueos adicionales |
| **Solo las contraseñas, como CSV** | Contraseñas con nombres, cuentas, sitios web y notas | Llaves de acceso, códigos, códigos de recuperación, tokens, versiones anteriores y la papelera |
| **Solo los códigos, como enlaces de configuración** | Un enlace `otpauth://` para cada código, con su nombre y cuenta | Todo lo demás, también notas y sitios web |

1. Abre **Configuración → Importar y exportar → Exportar sin cifrar**.
2. Elige una de las tres opciones, escribe tu contraseña maestra y pulsa **Continuar**.
3. Lee lo que tendrá el archivo y pulsa **Guardar sin cifrar**.
4. Abre el archivo en la otra app. En cuanto esté todo ahí, elimina el archivo, también de la papelera.

**El archivo CSV** sirve para la mayoría de los gestores de contraseñas y navegadores, como Bitwarden, 1Password, Chrome y Firefox. Si la otra app pregunta de dónde es el archivo, elige Chrome. Una entrada con varios sitios web se convierte en una entrada para cada uno.

**Los enlaces de configuración** son texto que muchas apps de autenticación pueden leer. **El archivo JSON** puede [volver a y3p](#json), y su [formato](../../../../spec/export.md) (en inglés) está documentado para otros programas.
