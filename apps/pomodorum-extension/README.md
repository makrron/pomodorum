# Pomodorum Focus Shield — Extensión WebExtension (MV3)

Extensión complementaria para **Chrome, Brave, Edge y Firefox** que aplica el bloqueo web de Pomodorum **sin permisos de administrador/root** y sin verse afectada por *DNS-over-HTTPS (DoH)* o HTTP/3 (QUIC).

## Capacidades

- **Reglas granulares por ruta:** permite bloquear `youtube.com/shorts` o `instagram.com/reels` sin bloquear todo el dominio.
- **Listas blancas (`!` o `allow:`):** p. ej. bloquear `reddit.com` pero permitir `!reddit.com/r/rust`.
- **Pantalla de bloqueo limpia:** muestra el tiempo restante y la intención de tu sesión mientras el bloqueador esté activo.
- **Progreso y sincronización en vivo:** el popup muestra tus sesiones del día, reglas activas, estado de sincronización (Al día / pendientes / E2EE) y botón para sincronizar al instante.
- **Bloqueo en 1 clic:** botón en el popup para añadir el sitio o ruta actual directamente a tus reglas de Pomodorum.

## Instalación en modo desarrollador

1. Abre **Pomodorum Desktop → Ajustes → Bloqueador web y apps** y copia el código `pomodorum-ext://127.0.0.1:...`.
2. **Chrome / Brave / Edge:**
   - Ve a `chrome://extensions` (o `brave://extensions` / `edge://extensions`).
   - Activa el **Modo de desarrollador**.
   - Pulsa **Cargar descomprimida** y selecciona la carpeta `apps/pomodorum-extension/`.
3. **Firefox (109+):**
   - Ve a `about:debugging#/runtime/this-firefox`.
   - Pulsa **Cargar complemento temporal...** y selecciona `apps/pomodorum-extension/manifest.json`.
4. Abre el icono de **Pomodorum Focus Shield** en la barra del navegador, pega el código `pomodorum-ext://...` y pulsa **Unir**.

## Instalación permanente en LibreWolf / Firefox

Los complementos cargados desde `about:debugging` se eliminan al cerrar el navegador. Para mantenerlo instalado entre reinicios:

1. Descarga `pomodorum-extension-vX.Y.Z-signed.xpi` desde las Releases oficiales (si la firma AMO está habilitada en CI) e instálalo desde `about:addons` → *Instalar complemento desde archivo...*.
2. Si necesitas firmarlo manualmente en local (*unlisted* en AMO):
   - Genera tus credenciales API (`JWT issuer` y `JWT secret`) en `https://addons.mozilla.org/developers/addon/api/key/`.
   - Añade `AMO_JWT_ISSUER` y `AMO_JWT_SECRET` a tu entorno (o al `.env` local ignorado por Git) y firma el paquete con `web-ext sign --channel=unlisted`.
3. Como alternativa local sin firma en LibreWolf/Firefox Developer Edition, puedes habilitar `xpinstall.signatures.required = false` en `about:config` e instalar directamente `pomodorum-extension-vX.Y.Z.xpi`.
