# La app web

[web.y3p.app](https://web.y3p.app) funciona en Chrome 157, Firefox 151, Safari 26 o posterior, también sin conexión. Se puede sincronizar con la [extensión](./start.md#choose-an-app). Solo la extensión puede rellenar sitios web o iniciar sesión en ellos con [llaves de acceso](./passkeys.md), y es menos probable que tu navegador elimine una bóveda ahí. En [¿Quién puede cambiar la app?](../security.md#who-can-change-the-app) se explica qué más es diferente.

## Instala y3p {#install}

::: warning En un iPhone o iPad, o en Safari en un Mac, instálala antes de crear una bóveda
En el navegador, tu bóveda puede eliminarse tras 7 días sin una visita. La app instalada no tiene ese límite, pero empieza vacía.
:::

Abre [web.y3p.app](https://web.y3p.app) y después:

| Dónde | Cómo |
|---|---|
| **iPhone o iPad** | Elige **Compartir → Añadir a pantalla de inicio** |
| **Safari en un Mac** | Elige **Archivo → Añadir al Dock** |
| **Otros navegadores** | Pulsa **Instalar como PWA** en la primera página, o busca “Instalar” o “Añadir a pantalla de inicio” en el menú del navegador |

Ahora abre y3p desde su nuevo icono y [crea tu primera bóveda](./start.md#first-run). Si ya tienes una, [restaura una copia de seguridad](./backup.md#restore) o únete a una bóveda sincronizada, [con otro dispositivo](./sync.md#another-device) o [sin ninguno](./sync.md#no-device-left).

Si tu navegador no puede instalarla, y3p también funciona en una pestaña. Entonces una copia de seguridad importa aún más.

## Conserva tu bóveda {#keep-your-vault}

Tu navegador puede eliminar todo lo que guarda un sitio web, por ejemplo cuando queda poco espacio o cuando borras tus datos de navegación. Tu contraseña maestra sola no puede recuperar una bóveda.

Por eso y3p muestra **Este navegador puede eliminar esta bóveda** hasta que se cumpla una de estas condiciones:

- Guardaste tu kit de recuperación y y3p comprobó tu [copia de seguridad](./backup.md#export). En Firefox y Safari, vuelve a elegir el archivo descargado para que y3p pueda comprobarlo.
- [Sincronizas](./sync.md) y y3p comprobó que tu kit guardado abre la copia sincronizada, u otro dispositivo también tiene la bóveda.

**¿Tu bóveda desapareció?** En la primera página, elige [**Restaurar una copia de seguridad**](./backup.md#restore). Si la sincronizabas, elige **Unirse a una bóveda sincronizada**, [con otro dispositivo](./sync.md#another-device) o [sin ninguno](./sync.md#no-device-left).

## Mientras trabajas {#while-you-work}

- Desbloquea cada pestaña por separado.
- Al recargar una pestaña, se bloquea.
- y3p solo puede vaciar el portapapeles mientras siga abierta la pestaña desde la que copiaste, y a menudo solo cuando vuelves a ella.
- Cuando haya una nueva versión lista, **Actualizar** guarda los formularios abiertos como borradores y bloquea tus bóvedas.

## Sincronización {#sync}

La [sincronización](./sync.md) funciona como en la extensión, con estas diferencias:

- **Un servidor de y3p** permite la app web por defecto. Si cambiaste `--origins`, incluye `https://web.y3p.app`.
- **Google Drive y OneDrive** te piden que vuelvas a iniciar sesión aproximadamente una vez por hora, cada uno en su propia ventana. Hasta que lo hagas, los cambios se quedan en este dispositivo. En un iPhone, iniciar sesión desde la app de la pantalla de inicio puede fallar. Un servidor de y3p o S3 funciona ahí sin esa ventana.
- **Almacenamiento compatible con S3** necesita esta regla CORS en el bucket. Sigues necesitando tu clave.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
