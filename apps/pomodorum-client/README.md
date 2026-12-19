# Pomodorum Client (Tauri v2 + React + TypeScript + Tailwind CSS v4)

Cliente multiplataforma de **Pomodorum** (Desktop + Móvil).

## Desarrollo Frontend (Vista previa en navegador)

```bash
npm install
npm run dev
```

En navegador sin runtime Tauri, la UI utiliza `BrowserPreviewBridge` (`src/lib/previewBridge.ts`) para previsualizar el flujo visual. Dentro de Tauri v2, toda la lógica y persistencia corren en Rust (`src-tauri`).

## Desarrollo Nativo con Tauri v2 (Linux)

Antes de ejecutar `npm run tauri dev` en Debian/Ubuntu, asegúrate de tener instaladas las librerías de desarrollo de WebKit2GTK y `pkg-config`:

```bash
sudo apt update
sudo apt install -y pkg-config libwebkit2gtk-4.1-dev libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libasound2-dev
```

Luego:

```bash
npm run tauri dev
```
