# Cómo te protege

Tu dispositivo cifra tus entradas antes de guardarlas o sincronizarlas. y3p nunca nos envía tu bóveda, tu contraseña maestra ni tu kit.

[De qué no protege](./guide/limits.md) · [Informa de un problema de forma privada](../../../SECURITY.md) (en inglés)

## ¿Quién puede ver qué? {#who-can-see-what}

| Alguien tiene | Qué puede hacer |
|---|---|
| **Un archivo de tu almacenamiento** | No puede leer tus entradas ni adivinar tu contraseña: le falta la [clave secreta](#master-password). |
| **Tu dispositivo o una copia de su disco** | No puede leer tus entradas mientras la bóveda está bloqueada. Pero puede intentar adivinar tu contraseña sin límite. |
| **Tu bóveda mientras está abierta** | Puede leerlo y cambiarlo todo. Solo los secretos con [bloqueo adicional](./guide/extra-lock.md) no puede leerlos, pero sí reemplazarlos o eliminarlos. |
| **Un kit normal y una copia de seguridad o un archivo de tu almacenamiento** | Puede leerlo todo, sin tu contraseña. |
| **Un kit estricto y una copia de seguridad o un archivo de tu almacenamiento** | No puede leer tus entradas sin la contraseña que tenía la bóveda cuando se guardó ese archivo. Pero puede intentar adivinarla sin límite. |

**Quien administre tu almacenamiento** también ve tu dirección de internet (IP), cuándo sincronizas, cuántos dispositivos tienes y qué tamaño tienen los archivos. Puede eliminar archivos, retener los nuevos o entregar otros antiguos. y3p te avisa si falta un archivo o si es más antiguo que uno que conocen tus dispositivos. No puede avisarte de uno más nuevo que todavía no conocen. Cada dispositivo tiene la bóveda entera.

La [política de privacidad](./privacy.md) (en inglés) enumera todo lo que se guarda y se envía.

## ¿Quién puede cambiar la app? {#who-can-change-the-app}

- **La extensión desde una carpeta:** quien te dio los archivos y quien pueda cambiarlos en tu equipo.
- **Una extensión de Chrome Web Store:** quien la publica ahí. Chrome comprueba su firma.
- **[La app web](./guide/web.md):** quien controla el servidor que la aloja, cada vez que la app se actualiza. Una copia modificada podría leer tu contraseña. La app no carga scripts de otros sitios.

Puedes [comprobar los archivos de la app web](../../web/README.md#check-a-deployment) (en inglés) con las sumas que se publican en cada despliegue. GitHub las conserva durante 90 días.

## Tu contraseña maestra y la clave secreta {#master-password}

**Argon2id** convierte tu contraseña maestra en una clave. Cada intento necesita 64 MiB de memoria.

Cada bóveda tiene también una **clave secreta** aleatoria, y la contraseña no abre nada sin ella. Está en tus dispositivos, en un kit **estricto** y en los códigos de vinculación, pero nunca en los archivos de tu almacenamiento.

**Una copia del disco de tu dispositivo puede tener tanto la bóveda cifrada como su clave secreta.** Entonces solo tu contraseña maestra la protege, así que elige una larga, como 5 palabras al azar.

Un kit **normal** tiene en su lugar un código aleatorio, que abre la bóveda sin la contraseña. [Guárdalo lejos de tu copia de seguridad](./guide/backup.md#save-your-kit).

## Tus entradas {#entries}

Se cifran con **XChaCha20-Poly1305**, con una clave nueva para cada archivo. Si alguien sin la clave de la bóveda cambia un archivo, y3p lo detecta y lo rechaza.

[El principio de cada archivo](../../../spec/format.md#3-file-layout) (en inglés) no está cifrado. Tiene identificadores aleatorios, cuántas veces ha guardado el dispositivo, si hay un kit normal y aproximadamente cuándo cambiaron por última vez la contraseña o el kit. Los archivos crecen en pasos de 32 KiB, así que su tamaño solo dice de forma aproximada cuánto hay dentro.

## Cuando dos dispositivos no coinciden {#two-devices}

Cada dispositivo escribe solo su propio archivo y lee los de los demás. Si dos dispositivos cambian la misma contraseña, el mismo código, token o nota, y3p conserva ambas versiones y te las muestra. Si cambian el mismo nombre, la misma cuenta o el mismo sitio web, solo queda el cambio más reciente.

Un dispositivo que quitas no puede volver por sí solo, y y3p incorpora lo que guarde después solo si tú lo dices. El dispositivo conserva lo que ya tiene: después de un robo, cambia también tus contraseñas importantes en sus sitios web y vuelve a configurar ahí los códigos de dos factores. [Todos los pasos](./guide/sync.md#remove-a-device).

## Sitios web, códigos QR e importaciones {#websites}

La extensión [rellena](./guide/fill.md) solo cuando lo pides, solo en sitios web que permitiste para esa entrada, para siempre o una vez, y nunca en un recuadro que una página muestra desde otro sitio web.

Inicia sesión con una [llave de acceso](./guide/passkeys.md) solo después de que pulses un botón en y3p, y solo en el sitio original o en [otro sitio](./guide/passkeys.md#related-origins) autorizado expresamente por el primero. Quien dice qué sitio web pregunta es el navegador, no la página. El sitio web recibe una firma, nunca la clave privada.

Los códigos QR y los archivos de otras apps se leen aparte del resto, sin acceso a la red. Esa parte nunca recibe tu contraseña maestra ni una bóveda abierta, y ve tu kit solo si lo escaneas o abres una imagen de él.

## Cómo se comprueba {#checked}

- Miles de pruebas automatizadas, también en navegadores reales.
- Las partes que leen bóvedas, códigos, imágenes y archivos de otras apps se ponen a prueba con datos aleatorios y dañados.
- Muchos dispositivos simulados cambian una bóveda al azar a través de una red defectuosa. Ningún valor guardado puede perderse.
- [Un segundo programa](../../../tools/second-reader/README.md) (en inglés), escrito solo a partir del [formato público](../../../spec/README.md) (en inglés), debe leer y escribir los mismos bytes. Hay [archivos de prueba](../../../vectors/README.md) (en inglés) para el tuyo.
- Modelos de IA de varios proveedores revisan el código por separado.

**Lo que falta:** una auditoría de expertos en seguridad independientes. [Puedes ayudar](https://github.com/NamesMT/y3p/blob/main/CONTRIBUTING.md#try-to-break-it) (en inglés).

El formato es público, así que tus datos no dependen de esta app. Hasta la primera versión publicada todavía puede cambiar. A partir de entonces, todo y3p más nuevo abre las bóvedas anteriores.
