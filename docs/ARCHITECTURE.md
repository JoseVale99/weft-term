# Arquitectura

## Crate graph

| Crate | Responsabilidad | No puede depender de |
| --- | --- | --- |
| `weft-term` | PTY, parser VT, grid, scrollback, bloques, sesión | UI, `winit`, `wgpu` |
| `weft-config` | TOML, temas, workflows con parámetros, valores por defecto, validación | UI |
| `weft-store` | Persistencia local en `redb`: historial, sesiones, bloques, workflows y directorio de restauración | UI, `weft-term` |
| `weft-agent` | Conversación, parser JSON, protocolo OpenAI/SSE, compuerta de aprobación | UI, `winit` |
| `weft` | Ventana, render, layout, entrada, composición | — |
| `xtask` | Tareas de build, test y paridad | — |

Un test de arquitectura lee `cargo metadata` y falla si aparece una dependencia
prohibida. Se activa en M4 y corre en CI.

## Flujo de una sesión

```
tecla
  |
  v
editor de entrada (weft)
  |
  v
session.write(comando + "\n")  --->  PTY master
                                        |
shell del usuario  <--------------------+
  |
  |  OSC 133;A ... salida ... OSC 133;D;<code>   (bytes)
  v
hilo lector: read() -> Parser (weft-term) -> eventos
                                   |
                       +-----------+-----------+
                       v                       v
 Parser propio -> Term Blocks
                     (grid)              (modelo)
                       |                       |
                       +----------+------------+
                                  v
                     canal acotado, coalescing por frame
                                  v
                 hilo UI: daño -> layout (taffy) -> wgpu/glyphon
```

Decisiones:

1. El comando lo conoce el editor y se guarda con `Blocks::set_command`. El PTY
   confirma cuándo empieza la salida, pero no se usa para reconstruir el texto
   del comando.
2. El PTY es la única fuente de salida. Grid y bloques consumen el mismo flujo,
   de modo que copiar un bloque copia exactamente lo que se mostró.
3. La lectura del PTY nunca bloquea el hilo UI. Un canal acotado y el
   procesamiento en lote absorben ráfagas sin frenar al shell.
4. Un hilo lector por sesión. `read()` bloqueante es más simple y predecible que
   E/S asíncrona por descriptor, y el coste es un hilo por terminal.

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

## Front-ends

El motor no sabe cómo se dibuja. Hoy existen dos front-ends en el crate `weft`:

- **ANSI (implementado, Unix).** Terminal crudo, render por frame y barra de
  estado. Reserva una fila para la barra, por lo que el PTY recibe `filas - 1`.
- **GPU (`weft gpu`, por defecto si hay display).** Ventana `winit` (0.30),
 superficie `wgpu` (30) y glifos con `glyphon` (0.12). Comparte con el TUI el
 motor (`Terminal`, `Session`, decoder de teclas) y todo el estado interactivo
 (`app::App`: pestañas, paneles, árbol de splits, paleta, foco y avisos), y solo
 sustituye el dibujo y la traducción de eventos. El grid se colapsa en tramos
 de celdas con el mismo estilo (`cell_runs_at`, función pura con tests): cada
 tramo pinta un quad de fondo, subrayado o tachado con un pipeline de quads
 propio, y un área de texto con su color y sus atributos (negrita, cursiva,
 atenuado, invertido). Los 256 colores indexados y el invertido se resuelven
 contra la paleta del tema; el ancho de celda se mide conformando glifos
 monoespaciados, no con constantes. El cursor es un bloque translúcido encima
 del texto. La franja de pestañas (una fila) y la paleta F1 se dibujan con los
 mismos tramos; los separadores de split, con quads de un píxel. El ratón
 selecciona celdas (invertidas al pintar) y Ctrl+Shift+C/V copian y pegan,
 envolviendo el pegado en `CSI 200~ ... 201~` cuando el programa activó el modo
 2004. Sin display o sin adaptador, el binario cae al TUI. La superficie se
 crea sobre `Arc<Window>` (`SurfaceTarget<'static>`), por lo que no hay cirugía
 de lifetimes ni `unsafe`.
Ambos consumen `Grid` y `Blocks` y nada más. La diferencia está únicamente en
el dibujo.

## Render

Orden por frame:

1. Fondo del tema y separadores de bloque.
2. Glifos mediante `glyphon`, con atlas por tamaño y estilo; solo celdas con daño.
3. Cursor y selección como geometría, no como texto.
4. Interfaz: cabeceras, paleta y panel del agente por el mismo pipeline.

Presupuesto del front-end GPU: menos de 8 ms en el hilo UI para 200x60 celdas
con 10 000 líneas de scrollback a 60 fps. Se mide con `criterion` en modo
headless y con un contador de frames en la aplicación.

## Plataforma

`crates/weft/src/platform/` contiene un módulo por sistema con la misma interfaz:

```rust
pub trait Platform {
    fn clipboard(&self) -> &dyn Clipboard;
    fn credentials(&self) -> &dyn Credentials;
    fn modifier(&self) -> Modifier;       // Ctrl, Cmd
    fn paths(&self) -> &Paths;
    fn ime(&self) -> &dyn Ime;
}
```

Reglas:

- Ningún `cfg(target_os)` fuera de `platform/` y de sus equivalentes en
  `weft-store` y `weft-agent`.
- Los atajos se declaran por acción, no por combinación de teclas: la capa de
  plataforma traduce `Accion::NuevaPestana` al atajo que corresponda.
- Las rutas de configuración y datos salen de `directories`, nunca de rutas
  literales.
- El PTY es `portable-pty` en las tres plataformas; en Windows usa ConPTY y no
  hay rutas alternativas mantenidas por nosotros.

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

## Empaquetado y release

`cargo xtask package` produce los artefactos del host actual en `dist/`: el
archivo portable `tar.gz` (binario, licencia, guía de usuario e integración del
shell) más el instalador que las herramientas nativas permitan. En Linux es un
`deb` con `dpkg-deb` y, si está `appimagetool`, un AppImage; en macOS un `dmg`
con el binario universal `lipo`; en Windows un `msi` con WiX. Un artefacto que
falta por falta de herramienta se avisa y se omite, y `--strict` lo convierte en
error para el CI. Todos los artefactos entran en `SHA256SUMS`; con
`WEFT_SIGNING_KEY` y `minisign` se firman. El flujo de `.github/workflows/`
`release.yml` construye los tres hosts en cada tag `v*` y comprueba que el tag
coincida con la versión del manifiesto.

La auditoría de licencias y procedencia vive en `deny.toml` y la ejecuta
`cargo xtask deny` dentro del gate cuando `cargo-deny` esta instalado (el CI lo
instala).

## Estado implementado

- `weft-store` guarda historial, sesiones, bloques y workflows en un único
  `weft.redb` con transacciones ACID: cada escritura es corta y atómica, asi
  que un proceso matado pierde como mucho la entrada en curso. El esquema lleva
  versión en la tabla `meta`; una migración por versión crea lo que falta y un
  archivo escrito por una versión más nueva se rechaza en lugar de degradarse.
  Los ficheros de historial y sesiones de instalaciones anteriores se importan
  una sola vez dentro de una transacción y se dejan intactos. Los límites de
  retención (`[store] history_limit` y `session_limit`) se aplican al escribir y
  al abrir. Si un `SIGKILL` deja la base ilegible, el archivo y su diario se
  apartan con el sufijo `.broken-<ms>` y se empieza una base limpia; el test
  mata el binario repetidamente en momentos distintos del arranque. Al cerrar
  el block shell se guarda el directorio en `last-dir` y la siguiente apertura
  empieza ahí.
- `weft-agent` implementa conversación acotada, parser JSON estricto, petición
  OpenAI con streaming y lectura SSE, compuerta de aprobación, herramientas con
  sandbox de rutas y un ciclo acotado que devuelve los resultados al modelo. Su
  transporte HTTP vive en `weft`: TCP plano y, para `https://`, TLS con
  `rustls` usando las raíces webpki o el PEM indicado en `[agent] ca_file`
  (para servidores con raíz propia). Un test e2e comprueba el intercambio TLS
  contra `openssl s_server` con certificado autofirmado.
- `weft workflow` lista y ejecuta comandos guardados con `{{parámetro}}`.
- El editor de la entrada soporta undo/redo (`Ctrl-Z`, `Alt-Z`), IME con
  preedit flotante, completado de historial, builtins, ejecutables y rutas, y
  los casos de edición están cubiertos con `proptest` (300 casos).
- El front-end Unix tiene temas propios (`weft-dark`, `weft-light`), paleta de
  comandos en F1, pestañas y un árbol binario de splits. Cada panel tiene su
  propio PTY y su propio `Terminal`; el enfocado recibe la entrada y muestra el
  cursor. Un split anida donde está el foco, así que filas y columnas se
  combinan en la misma pestaña. La paleta crea, cambia y cierra pestañas y
  paneles, alterna el tema, recorre los paneles y ajusta el reparto con Grow
  pane y Shrink pane. Cada split guarda un porcentaje (50/50 inicial, entre 10 y
  90). Cerrar un panel promueve a su hermano. Un split se rechaza si deja un
  panel con menos de 3 filas o 20 columnas.
- En Windows el front-end completo funciona sobre ConPTY (FFI propia a
  `kernel32` sin dependencias externas): modo raw y VT por consola, sesión
  spawn/read/write/resize/kill en `weft-term::conpty` y el mismo TUI de Unix.
  El test de ConPTY corre en el CI de Windows; en Unix el código es inerte.
- El zoom de panel (paleta, `Ctrl-Shift-Z`) da al panel enfocado toda la
  pestaña sin tocar el árbol de splits: al deshacerlo, los paneles recuperan su
  reparto. La paleta enumera el atajo de cada accion. `crates/xtask/src/
  architecture.rs` verifica las reglas de dependencia entre crates.
- El indice de busqueda (`weft_term::search`) tokeniza bloques y comandos en
  palabras minusculas y las guarda en un mapa ordenado: una consulta hace un
  barrido por prefijo y, con varias palabras, cruza las listas. La prueba de
  p95 con 100 000 bloques acota el presupuesto en 500 ms: el limite existe
  para atrapar regresiones algoritmicas (un reescaneo completo iria a
  segundos), no para calificar el hardware, porque los runners de CI compilan
  en debug y los lentos rondan los 150 ms. `weft search` consulta historial y
  sesiones y `weft export` vuelca el log como Markdown.
- Los workflows se eligen desde la paleta (`Workflows`): las flechas mueven la
  seleccion, Tab recorre los parametros y Enter expande el comando en el PTY,
  mostrando el error de validacion dentro del formulario.
- La barra lateral de sesiones (`Toggle sessions` en la paleta) lista el
  historial persistido y estrecha el área de los PTY, que se redimensionan al
  abrirla y cerrarla; las flechas mueven la selección y Enter inserta el
  comando sin ejecutarlo. Los temas propios se declaran como `[[themes]]` en
  TOML; los colores vacíos heredan el tema oscuro y los inválidos producen un
  error legible. La ventana GPU recarga el tema cuando cambia el archivo.
- La ventana GPU esta implementada (`weft gpu` y modo por defecto con display).
  El render es por daño: el grid se convierte en runs con estilo y cada run se
  busca en una cache de shaping por (texto, negrita, cursiva), asi que solo se
  re-shapea lo que cambio; los runs en blanco no se dibujan. `weft gpu --fps`
  muestra la tasa medida en el titulo y `cargo run --release --bin weft-budget`
  mide en headless el parseo y el recorrido del grid 200x60 con scrollback lleno.
- `crates/xtask` implementa `cargo xtask gate` (fmt, clippy `-D warnings`,
  tests y paridad), `cargo xtask parity` y `cargo xtask record`. El corpus PTY
  grabado vive en `crates/weft-term/tests/corpus`; `parity` lo reproduce
  headless y compara grid, cursor, titulo, bracketed paste y bloques.

## Calidad

`cargo clippy --all-targets -- -D warnings` bloquea `clippy::all`. `pedantic`
queda como opt-in por crate: en la capa FFI (`sys.rs`) y en el intérprete de
escape produce decenas de avisos de estilo (`must_use_candidate`,
`missing_errors_doc`, conversiones numéricas) que no señalan defectos y con
`-D warnings` convierten el gate en ruido. Se puede reactivar por lint concreto
cuando el código lo justifique.
