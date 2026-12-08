# Weft: guía de usuario

Esta guía describe lo que hace hoy la versión `0.0.0` y cómo hacerlo. Si algo
no aparece aquí, todavía no existe: la aplicación no simula funciones que no
tiene.

## Instalar

```sh
cargo build --release
sudo install -Dm755 target/release/weft /usr/local/bin/weft
```

O usa el archivo portable de `cargo xtask package`, que trae el binario, esta
guía y el script de integración junto a su checksum `sha256`.

Requisitos: Rust estable para compilar; en Linux, X11 o Wayland y un driver
Vulkan/GL si quieres la ventana GPU. El TUI y el block shell no necesitan GPU.

## Arrancar

| Comando | Qué abre |
| --- | --- |
| `weft` | La ventana GPU si hay pantalla; si no, el TUI; si la entrada estándar no es un terminal, el block shell |
| `weft tui` | El TUI de pantalla completa, siempre |
| `weft gpu` | La ventana GPU, siempre (`--fps` publica la tasa en el título) |
| `weft shell` | El block shell sin pseudo-terminal |
| `weft run 'cargo test'` | Un comando y su bloque, sin abrir nada |

Los dos front-ends comparten estado: pestañas, paneles, paleta, selección y
portapapeles. La ventana GPU añade la barra de título y el arrastre de la
ventana; todo lo demás responde igual.

## Integración con el shell

Los bloques no se adivinan: los anuncia tu shell con el mismo protocolo
semántico que usan iTerm2 y VS Code (OSC 133 + OSC 7). Sin esos marcadores,
Weft lo dice en vez de inventar un límite de prompt.

```sh
# bash (~/.bashrc), zsh (~/.zshrc) o fish (~/.config/fish/config.fish)
eval "$(weft integration bash)"
eval "$(weft integration zsh)"
weft integration fish | source
```

## Bloques

Cada prompt, el comando y su salida forman un bloque con código de salida,
directorio, duración y salida capturada. La barra de estado muestra el estado
del bloque actual y el código del último; `Ctrl-Shift-L` limpia la pantalla y
`Reset terminal` de la paleta descarta el estado del emulador cuando un
programa deja la pantalla a medias.

La barra lateral de sesiones (`Toggle sessions`, `Ctrl-Shift-S`) lista los
comandos ejecutados en orden y estrecha los paneles; las flechas mueven la
selección y Enter inserta el comando en el editor sin ejecutarlo.

`Pin / unpin tab` en la paleta fija o desfija la pestaña activa. Las fijadas
aparecen al principio con un indicador, conservan el foco al moverse y recuperan su
fijación al reiniciar. Se pueden cerrar explícitamente desde la paleta.

`Rename tab` abre el nombre editable. Enter guarda y Esc cancela. Un nombre
vacío recupera el título automático del shell. El nombre elegido se conserva
al reiniciar y tiene prioridad sobre los cambios de título del shell.
`Move tab left` y `Move tab right` reordenan dentro del grupo fijado o sin fijar.

`Save workspace` guarda la distribución actual con un nombre. `Open workspace`
ofrece los espacios guardados y abre sus pestañas junto a las actuales.
Recupera sus títulos, fijación y divisiones. Al restaurar se abren shells nuevos.

En la ventana GPU, la barra superior ofrece nueva pestaña, división, historial,
apariencia y asistente. Haz clic en una pestaña para enfocarla. `Ctrl` con `+`
o `-` ajusta el zoom y `Ctrl-0` recupera el tamaño configurado.
`Ctrl-,` abre apariencia: flechas arriba/abajo seleccionan el campo y
izquierda/derecha cambian el valor. Enter guarda, Esc cancela la vista previa.
Los controles también responden al ratón. El tamaño de fuente configurado
se guarda en `[terminal] font_size` y admite de 8 a 48 píxeles lógicos.

## Editor de entrada

- `Enter` ejecuta; con `editor.multiline` activo, un renglón sin cerrar abre
  uno nuevo y `Alt-Enter` o `Ctrl-J` ejecuta igualmente.
- `Ctrl-Z` deshace, `Alt-Z` rehace.
- El IME compone sobre un preedit flotante junto al cursor.
- `Tab` completa: builtins, historial, ejecutables del `PATH` y rutas.
- Los builtins de Weft (`cd`, `exit`, `help`, `history`, `quit`) se ejecutan
  dentro del shell y no envían nada al PTY; el resto de líneas pertenecen al
  shell, que es quien interpreta su sintaxis.
- Las claves del prompt las recibe el proceso hijo: si un programa interactivo
  está leyendo la entrada, el editor no la intercepta. Es comportamiento
  deliberado, no un fallo.

## Ventanas, paneles y pestañas

`F1` abre la paleta de comandos; las flechas mueven la selección y `Enter`,
`Tab` o clic la aplican. La paleta crea, cierra y cambia pestañas, divide el
panel enfocado, recorre los paneles, ajusta el reparto (`Grow pane`, `Shrink
pane`), cambia el tema, hace zoom, abre sesiones, workflows y el asistente, y
sale.

| Atajo | Acción |
| --- | --- |
| `Ctrl-Shift-T` | Nueva pestaña |
| `Ctrl-Shift-X` | Cerrar pestaña |
| `Ctrl-Shift-D` | Dividir hacia abajo |
| `Ctrl-Shift-E` | Dividir a la derecha |
| `Ctrl-Shift-N` | Siguiente panel |
| `Ctrl-Shift-W` | Cerrar panel |
| `Ctrl-Shift-R` | Cambiar de tema |
| `Ctrl-Shift-L` | Limpiar la pantalla |
| `Ctrl-Shift-Z` | Zoom del panel |
| `Ctrl-Shift-S` | Barra lateral de sesiones |
| `Ctrl-Shift-A` (o `F2`) | Asistente |
| `Ctrl-Shift-C` / `Ctrl-Shift-V` | Copiar / pegar |
| `Ctrl-Shift-Q` | Salir |

Los splits se anidan donde está el foco, así que filas y columnas se combinan
en la misma pestaña. Un split que dejaría un panel con menos de 3 filas o 20
columnas se rechaza. Al cerrar un panel, su hermano ocupa el hueco.

## Scrollback

El panel sigue la salida en vivo hasta que se sube por el historial. Mientras
la vista está en el historial, la barra de estado lo dice (`history N/M`), el
cursor de texto no se dibuja sobre líneas viejas y la salida nueva no mueve la
vista de lo que se está leyendo.

| Atajo | Acción |
| --- | --- |
| `Shift-PageUp` | Subir una pantalla |
| `Shift-PageDown` | Bajar una pantalla |
| Rueda del ratón | Subir o bajar (en la ventana GPU) |
| `End` | Volver a la salida en vivo |

`PageUp` y `PageDown` sin `Shift` pertenecen al shell, para que un programa
interactivo los reciba. La pantalla alterna (editores, paginadores) no tiene
historial: ahí las teclas de scroll siguen siendo del programa.

## Buscar en la pantalla

`Ctrl-Shift-F` (o la entrada *Find in scrollback* de la paleta con `F1`) abre
una búsqueda modal sobre el panel enfocado. Mientras está abierta, todo lo que
se escribe es la aguja de búsqueda: nada llega al shell, así que una frase con
espacios o con un `-` delante no se ejecuta por accidente. Cada coincidencia se
marca con el color de texto del tema sobre el fondo, para que se vea incluso en
la salida donde el programa ya usaba color.

| Tecla | Acción |
| --- | --- |
| `Ctrl-Shift-F` | Abrir la búsqueda |
| Texto | Buscar por el historial y la pantalla |
| `Enter` o `Down` | Siguiente coincidencia |
| `Up` | Coincidencia anterior |
| `Backspace` | Borrar un carácter de la aguja |
| `Esc` o `Ctrl-C` | Cerrar la búsqueda |
| `Ctrl-F` | Abrir la búsqueda (solo en la ventana GPU) |

La búsqueda solo recorre lo que el panel guarda: si la pantalla no ha subido
todavía por el historial, la barra de estado avisa de que no hay nada que
buscar. En la ventana GPU, `Ctrl-F` sin `Shift` sigue siendo la tecla del shell
(`forward-char` en readline) salvo que la búsqueda ya esté abierta.

## Asistente

Configura `[agent]` y exporta la clave en `OPENAI_API_KEY` (o `WEFT_API_KEY`)
antes de abrir Weft. Las claves no van nunca en el TOML ni en los logs. Sin
proveedor configurado, el terminal funciona igual y el panel lo indica.

El asistente propone comandos; ejecutar exige una acción explícita (`y` o el
botón). `Esc` durante una propuesta la descarta; durante una respuesta cancela
la petición. `Ctrl-R` reintenta el último turno sin volver a escribir el
prompt.

## Workflows

```toml
[[workflows]]
name = "deploy"
description = "Sube la rama actual"
command = "git push origin {{branch}}"
```

`Workflows` en la paleta los ofrece con su formulario: Tab recorre los
parámetros, Enter expande el comando en el editor (no lo ejecuta) y un valor
que falta se muestra dentro del formulario.

## Configuración

El archivo vive en la ruta de datos del sistema: `$WEFT_DATA_DIR/config.toml`
si defines esa variable, si no `$XDG_CONFIG_HOME/weft` o
`~/.config/weft/config.toml` en Unix y `%APPDATA%\weft` en Windows. Un
archivo ausente equivale a los valores por defecto; una clave desconocida o un
valor fuera de rango se rechaza diciendo qué campo falló.

```toml
[terminal]
shell = "/bin/zsh"   # por defecto, $SHELL
scrollback = 10000
theme = "weft-dark"

[editor]
multiline = true
history_limit = 5000

[store]
history_limit = 20000  # comandos guardados para historial y completado
session_limit = 2000   # sesiones ejecutadas que lista la barra lateral

[agent]
provider = "openai"    # openai, anthropic, ollama, openrouter, groq, custom
model = "gpt-4o-mini"
base_url = "https://api.openai.com"
ca_file = "/etc/ssl/local.pem"  # opcional: raíces extra para HTTPS
auto_approve = false

[[workflows]]
name = "deploy"
description = "Sube la rama actual"
command = "git push origin {{branch}}"
```

Los temas propios se declaran con `[[themes]]` en el mismo archivo; los
colores vacíos heredan el tema oscuro y un color inválido se reporta con su
campo.

## Datos locales

Todo se guarda en `weft.redb`, junto al archivo de configuración
(`$WEFT_DATA_DIR` manda también aquí). La base guarda historial, sesiones,
bloques y workflows con transacciones ACID, y respeta los límites `[store]`:
al pasar el límite se descartan las entradas más antiguas.

- Los ficheros `history` y `sessions` de versiones anteriores se importan
  una sola vez, se dejan intactos y no se vuelven a leer.
- Un archivo escrito por una versión más nueva de Weft se rechaza con un
  mensaje claro en vez de convertirse en algo ilegible.
- Si un cierre abrupto deja la base ilegible, Weft aparta el archivo y su
  diario como `*.broken-<ms>` y empieza una base limpia. El historial de
  comandos reaparece en la siguiente ejecución, porque el shell también lo
  tiene.
- Al salir del block shell se guarda el directorio en `last-dir`, y la
  interfaz abre en él si todavía existe.

Comandos que leen la base sin abrir la interfaz:

```sh
weft history            # comandos guardados
weft sessions           # sesiones ejecutadas
weft search 'cargo'     # barrido por prefijo sobre historial y sesiones
weft export             # el log como Markdown
```

## Problemas conocidos

- La ventana GPU no distingue `Ctrl-Z` de `Ctrl-Shift-Z`; el undo/redo solo
  funciona en el editor del block shell.
- Windows funciona hoy con el block shell y ConPTY; el TUI de pantalla
  completa usa el mismo motor y está en el CI de Windows, pero no es el modo
  por defecto allá todavía.
- Una base solo puede abrirla un proceso a la vez: si el TUI está abierto y
  lanzas `weft search` en otro panel, el segundo avisa de que está ocupada.

## Licencia

MIT. Weft no está afiliado a Warp y no contiene código, textos, iconos ni
temas de Warp.
