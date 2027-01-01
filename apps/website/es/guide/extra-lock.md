# El bloqueo adicional

Es para las entradas que más te importan, como las de tu banco y tu correo. y3p cifra una vez más sus secretos: contraseña, llave de acceso, clave de configuración, token, códigos de recuperación y notas. Después pregunta cada vez antes de usarlos, aunque la bóveda esté abierta. Así, quien encuentre tu bóveda abierta no puede leerlos.

Ninguna entrada lo tiene hasta que tú lo añades.

## Añadirlo a una entrada {#add}

1. Abre la entrada en la página completa y pulsa **Añadir bloqueo adicional** debajo de ella. En la ventana emergente de la extensión, pulsa primero **Abrir la página completa**.
2. Lee qué hace el bloqueo y qué no puede deshacer, y pulsa **Continuar**.
3. Escribe tu contraseña maestra y pulsa **Añadir bloqueo adicional**. También sirve un kit normal, o [biometría/llave de acceso](./start.md#passkey) si la has activado.

Después:

- **[Exporta una nueva copia de seguridad](./backup.md#export)** y deja que tus otros dispositivos [se sincronicen](./sync.md). Los archivos anteriores siguen teniendo los secretos sin este bloqueo.
- **¿Alguien más tuvo antes tu bóveda abierta?** Entonces cambia también la contraseña en el sitio web y configura allí los códigos de nuevo.
- **Si y3p no pudo bloquear una copia anterior en este dispositivo,** te lo dice. Te ofrece eliminarla, salvo que la bóveda todavía se abra con la contraseña o el kit antiguos.
- **¿La cuenta tiene una contraseña y una llave de acceso?** Un solo bloqueo protege ambas si comparten una entrada. Si son entradas separadas, bloquea cada una. y3p ofrece [bloquear ambas](./passkeys.md#extra-lock) cuando la cuenta y el sitio web coinciden. Revisa cada entrada aunque no haya habido ninguna sugerencia.
- **Si ves “Una parte de esta entrada no está bloqueada”,** otro dispositivo guardó la entrada antes de saber del bloqueo. Pulsa **Bloquear también esta parte**.

Para terminarlo, pulsa **Quitar bloqueo adicional** en el mismo lugar. y3p también pregunta para eso. Las versiones anteriores de los secretos siguen bloqueadas.

## Cuándo pregunta y3p {#when}

Cada vez que muestras, copias, rellenas o cambias un secreto de la entrada, también para cada código y cada vez que inicias sesión con su [llave de acceso](./passkeys.md). Lo abre tu contraseña maestra, un kit normal o biometría/llave de acceso. Un kit estricto no basta.

- **y3p no recuerda tu respuesta.** Solo mientras editas la entrada o miras sus versiones anteriores basta con una respuesta, hasta que las cierras.
- **Antes de rellenar,** y3p nombra la entrada y el sitio web. Sigue solo si ambos son correctos. El atajo nunca rellena enseguida una entrada así: abre la ventana emergente, donde haces clic en la entrada.
- **Para muchas entradas a la vez,** como en una exportación sin cifrar, y3p pregunta una sola vez. Ese archivo tiene los secretos sin ningún bloqueo.
- **No pregunta** cuando cambias el nombre o la cuenta, o eliminas la entrada. Sí pregunta cuando añades un sitio web.

## Qué sigue siendo legible {#readable}

Mientras la bóveda está abierta: el nombre, la cuenta, el icono y los sitios web, cuándo caduca un token y cuándo se cambió cada secreto. De una llave de acceso, también el sitio web, la cuenta y cuándo se creó. De los códigos de recuperación, cuántos se han usado. Tú los necesitas para encontrar la entrada, y y3p para rellenarla. Así que no pongas nada secreto en el nombre ni en la cuenta.

## De qué no protege {#limits}

- **Los archivos antiguos.** Las copias de seguridad y exportaciones anteriores, las versiones antiguas en tu almacenamiento y los dispositivos que aún no se han sincronizado siguen teniendo los secretos sin este bloqueo.
- **Lo que alguien ya vio antes.**
- **Una contraseña maestra fácil.** Quien tenga tu bóveda abierta puede probar contraseñas sin límite. El bloqueo es solo tan fuerte como [esta contraseña](../security.md#master-password).
- **Una contraseña antigua o un kit normal en otras manos.** Con un archivo de la bóveda de esa época, también abre estas entradas, incluso las posteriores. Solo ayuda [una nueva bóveda](./backup.md#someone-may-have-it).
- **Alguien que pueda usar tu biometría o tu llave de acceso.** En muchos equipos basta con el PIN del dispositivo.
- **Los cambios.** Quien entre en tu bóveda abierta no puede leer estos secretos, pero sí reemplazarlos o eliminarlos. También podría cambiar el nombre o los sitios web. Así que mira bien lo que pregunta y3p.
- **El malware.** Puede leer lo que escribes, y los secretos cuando abres la entrada.
- **Una entrada que vuelve.** Si un dispositivo bloquea una entrada y otro la elimina para siempre, un tercero que no sabía ninguna de las dos cosas puede traerla de vuelta sin el bloqueo.

Si pierdes tanto tu contraseña maestra como tu kit, nadie puede abrir tampoco estas entradas.
