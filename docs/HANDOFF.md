# Relevo de Weft

Actualizado el 9 de diciembre de 2026.

Weft usa Tauri, Svelte, TypeScript y Tailwind. Rust controla PTY/ConPTY,
interpretación VT, layouts, bloques y persistencia redb. El motor sigue siendo
independiente de la interfaz. Las reglas de contribución están en
[AGENTS.md](../AGENTS.md).

## Estado del escritorio

- **Fase 1.** Sesiones PTY reales verificadas en Fedora desde el WebView.
- **Fase 2.** Pestañas, arrastre, splits a la derecha o abajo, foco por teclado
  y ratón, separadores ajustables y reapertura de pestañas divididas. Guardar
  un espacio conserva nombres, pines, orden, proporciones, foco y directorios.
  Abrir un espacio crea un grupo de pestañas y conserva las anteriores.
  Se reutiliza el formato del frontend anterior.
- **Fase 3.** Doce temas con paletas ANSI compartidas, tamaño y familia de
  fuente, cursor, densidad y seis atajos editables. Ajustes con vista previa,
  cancelar y guardar. La portabilidad TOML incluye solo la apariencia y los
  atajos. La búsqueda del espacio abarca nombres y rutas de archivos, comandos
  y su salida, con el explorador y la vista previa de archivos de solo lectura.
- **Fase 4.** Completada en la ventana de pruebas con servidor local: el
  asistente Svelte conversa en streaming con el host Tauri, propone órdenes
  con aprobación explícita y envía las aprobadas a la terminal activa.
  Cada solicitud queda en redb con tokens, latencia, estado y coste
  estimado con tarifas fechadas; la vista Consumo de IA agrega por modelo,
  proyecto y período, con presupuesto mensual, retención y borrado.
  Pendiente el recorrido con un proveedor real en Fedora.
- **Fase 5.** Pendientes accesibilidad y rendimiento, comprobación multiplataforma
  en runners reales, paquetes, actualización e instalación.

Criterios y comprobaciones en [DESKTOP-PHASES.md](DESKTOP-PHASES.md).
Arquitectura de escritorio en [ADR-TAURI-UI.md](ADR-TAURI-UI.md).

## Bloques y explorador

Los bloques se nutren de OSC 133/633 y OSC 7 con la integración de
[shell](../shell/). Los scripts para Bash, Zsh y Fish envían el comando
cuando el shell lo facilita. Bash respeta los comandos excluidos del historial.
Los bloques conservan hasta 8 KiB de salida de texto por comando para los
últimos 100 bloques de un panel. Las aplicaciones de pantalla alternativa
siguen usando el canvas del terminal. La búsqueda abarca los bloques de los
paneles abiertos en el espacio actual.

El explorador parte de los directorios de arranque de las sesiones del espacio.
Las pestañas y los splits nuevos heredan la raíz del panel de origen. La
búsqueda recorre nombres y rutas relativas. La vista previa admite texto UTF-8
de hasta 64 KiB, y se omiten enlaces simbólicos y los directorios `.git`,
`node_modules`, `target` y `.venv`.

## Archivos de entrada

- [App.svelte](../ui/src/App.svelte) contiene navegación, pestañas y ajustes.
- [PaneTree.svelte](../ui/src/lib/PaneTree.svelte) renderiza el layout de paneles.
- [Terminal.svelte](../ui/src/lib/Terminal.svelte) conecta canvas, entrada,
  composición y selección con el host.
- [ProjectTools.svelte](../ui/src/lib/ProjectTools.svelte) ofrece exploración,
  búsqueda y acciones de bloques.
- [workspaces.rs](../ui/src-tauri/src/workspaces.rs) captura y restaura layouts
  compartidos y administra el ciclo de vida de los paneles.
- [agent.rs](../ui/src-tauri/src/agent.rs) ejecuta los turnos del asistente con
  streaming, aprobación y registro de consumo.
- [Assistant.svelte](../ui/src/lib/Assistant.svelte) y
  [Usage.svelte](../ui/src/lib/Usage.svelte) muestran la conversación y el
  consumo; [agent.ts](../ui/src/lib/agent.ts) concentra el reducer y la
  agregación probados.
- [project.rs](../ui/src-tauri/src/project.rs) conecta las vistas de archivos y
  bloques con Rust.
- [settings.rs](../ui/src-tauri/src/settings.rs) valida y aplica la apariencia.

## Verificación

```sh
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
cargo fmt --manifest-path ui/src-tauri/Cargo.toml --check
cargo clippy --manifest-path ui/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path ui/src-tauri/Cargo.toml
cargo build --manifest-path ui/src-tauri/Cargo.toml --features custom-protocol
cargo xtask gate
```

Para las pruebas de ventana real en Fedora se utilizó un KWin virtual,
WebKitGTK con render por software y un archivo de configuración y base redb
temporales. En una sesión gráfica normal, desde `ui/` se usa
`npm run desktop -- dev`.

El host Tauri es un workspace Cargo separado. El gate de la raíz cubre el motor
y el frontend anterior. Hay cambios previos del usuario, incluidos los de
README.md. Revisar `git status` antes de editar o preparar un commit.
