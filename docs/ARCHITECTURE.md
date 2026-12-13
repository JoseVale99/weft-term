# Arquitectura

## Crate graph

| Crate | Responsabilidad | No puede depender de |
| --- | --- | --- |
| `weft-term` | PTY, parser VT, grid, scrollback, bloques, sesión | UI, `winit`, `wgpu` |
| `weft-config` | TOML, temas, workflows con parámetros, valores por defecto, validación | UI |
| `weft-store` | Persistencia local en `redb`: historial, sesiones, bloques, workflows y directorio de restauración | UI, `weft-term` |
| `weft-agent` | Conversación, parser JSON, protocolo OpenAI/SSE, compuerta de aprobación | UI, `winit` |
| `weft` | CLI, shell de bloques e integración | — |
| `ui/src-tauri` | Ventana, comandos IPC, sesiones, proyectos y agente | CLI |
| `xtask` | Tareas de build, test y paridad | — |

El test de arquitectura de `xtask` comprueba las dependencias de los
manifiestos del workspace raíz. El escritorio tiene su propio workspace.

## Flujo de una sesión

Svelte llama a `terminal_create` en Tauri. Rust abre una PTY o ConPTY,
interpreta los bytes con `weft-term` y mantiene el grid y el historial.
El frontend envía entrada y tamaño con `terminal_input` y `terminal_resize`.
`terminal_snapshot` espera cambios por revisión y devuelve las celdas y el
cursor para que el WebView los pinte. `terminal_close` cierra la sesión.

En Unix el host abre ambos extremos de la PTY con `O_NOCTTY`. Un lanzador
de escritorio puede iniciar Weft como líder de sesión. Si el host adquiere
la terminal de control, puede recibir `SIGHUP` y cerrarse al iniciar el shell.
Solo el proceso hijo debe adquirir la terminal de control.

El shell de bloques de la CLI se ejecuta de forma independiente. Sus
adaptadores de consola y ejecución viven en `crates/weft/src/platform`.

## Modelo de bloques

`Block` en `crates/weft-term/src/blocks.rs` es la unidad que ve la interfaz.

```
+---------------------------------------------+
| ~/code/weft   git status        0 - 42 ms  |   cabecera
| +-----------------------------------------+ |
| | On branch main                          | |   salida
| +-----------------------------------------+ |
+---------------------------------------------+
```

- `Prompt`: prompt actual, contiene el editor.
- `Running`: salida en curso, con duración en vivo.
- `Done`: cerrado, con exit code y duración; entra en `weft-store`.

Cuando el shell no emite marcas, la sesión entra en modo degradado: agrupa por
prompt heurístico y la interfaz lo indica con un icono y una nota. Las sesiones
remotas por `ssh` y los paneles de `tmux` se muestran como bloque opaco hasta que
el usuario lo cierra.

## Perfiles

El modo de desarrollo usa el identificador con sufijo `.dev` y una base en
el subdirectorio `dev`. La aplicación instalada conserva su identificador y
sus datos. Esto evita que GTK redirija el arranque a otra compilación y
que ambas intenten abrir el mismo archivo redb. Las rutas explícitas
`WEFT_DATA_DIR` y `WEFT_CONFIG` tienen prioridad.

## Editor de entrada

Buffer de grafemas, cursor por índice, undo por transacciones y soporte de IME
desde el primer día. Cada cambio continuo (teclear o borrar) se funde en un solo
paso; un movimiento, un kill, un pegado o un cambio de línea empiezan otro. La
pila vive en memoria y se recorta a 256 pasos. El editor no es un widget de
terminal: es un editor de texto con sintaxis de shell, lo que permite multilínea
real, resaltado y autocompletado sin trucos sobre `readline`.`Tab` completa
primero contra historial, builtins y ejecutables del `PATH`; cuando la palabra
tiene `/`, `.` o `~`, `weft-term::complete` lista el directorio y reemplaza la
palabra entera con la ruta, no solo la cola. `proptest` compara 300 secuencias
de edición contra un modelo de referencia y demuestra que undo/redo vuelve al
estado exacto. Si el buffer crece, se evalúa `ropey` con datos de M3.

## Seguridad del agente

- Las herramientas de lectura usan una lista de rutas permitidas: el directorio
  de trabajo, sus subdirectorios, la configuración de Weft y lo que el usuario
  agregue.
- `proponer_comando` devuelve una propuesta; ejecutarla requiere aprobación
  explícita con vista previa del comando y del directorio.
- Las claves se leen del almacén de credenciales del sistema y nunca se escriben
  en TOML ni en logs.
- El agente recibe solo bloques recientes y la selección, con un presupuesto de
  tokens explícito y recorte determinista.

## Empaquetado y publicación

Tauri compila los assets de Vite y genera los paquetes de Linux, Windows y
macOS. El flujo de release instala el RPM en Fedora y extrae la AppImage
sin FUSE. En cada caso, `scripts/smoke-desktop.sh` comprueba que el frontend
inicia un proceso con entrada y salida conectadas a una PTY. La prueba usa
`setsid` y verifica en los píxeles de la ventana que el WebView pintó el
marcador de color emitido por el shell. Solo los tags
`v*` pueden publicar. Una ejecución manual permite ensayar el empaquetado.

## Calidad

`cargo clippy --all-targets -- -D warnings` bloquea `clippy::all`. `pedantic`
queda como opt-in por crate: en la capa FFI (`sys.rs`) y en el intérprete de
escape produce decenas de avisos de estilo (`must_use_candidate`,
`missing_errors_doc`, conversiones numéricas) que no señalan defectos y con
`-D warnings` convierten el gate en ruido. Se puede reactivar por lint concreto
cuando el código lo justifique.
