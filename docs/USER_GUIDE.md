# Weft: guía de usuario

## Instalar y arrancar

Descarga el paquete de [GitHub Releases](https://github.com/JoseVale99/weft-term/releases).
En Fedora, instala el RPM con `sudo dnf install ./Weft-*.rpm` y abre Weft
desde el menú o con `weft-iced`. Para la AppImage, dale permiso de
ejecución con `chmod +x`. Si falla el montaje FUSE, añade
`--appimage-extract-and-run` al ejecutarla.

La CLI se instala por separado con `cargo install --path crates/weft`.
`weft` y `weft shell` abren el shell de bloques. Para ejecutar una sola orden
usa `weft run 'cargo test'`.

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

Abre los bloques con `Ctrl-Alt-Shift-B` y las sesiones con
`Ctrl-Alt-Shift-L`. La integración del shell delimita comandos y resultados.

## Editor del shell de bloques de la CLI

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

## Escritorio y atajos

Abre Ajustes con `Ctrl-,`. En macOS usa Cmd en lugar de Ctrl.

| Atajo inicial | Acción |
| --- | --- |
| Ctrl-Shift-T / Ctrl-Shift-W | Crear o cerrar pestaña |
| Ctrl-Shift-→ / Ctrl-Shift-↓ | Dividir a la derecha o abajo |
| Ctrl-Shift-← | Enfocar el panel siguiente |
| Ctrl-Alt-Shift-W | Cerrar el panel |
| Ctrl-Alt-Shift-S | Guardar espacio |
| Ctrl-Shift-F | Buscar en el espacio |
| Ctrl-Shift-C / Ctrl-Shift-V | Copiar o pegar |
| Shift-PageUp / Shift-PageDown | Recorrer el historial |
| End | Volver a la salida en vivo |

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

Usa `weft workflow list` y `weft workflow run deploy branch=main` desde la CLI.

## Configuración

El escritorio lee `WEFT_CONFIG` si está definido. Por defecto abre
`config.toml` junto a la base de datos. En Fedora la carpeta es
`$XDG_DATA_HOME/weft` o `~/.local/share/weft`. En Windows es
`%LOCALAPPDATA%\Weft`. Desarrollo usa el subdirectorio `dev`.
`WEFT_DATA_DIR` permite indicar la carpeta exacta en ambos perfiles.

```toml
[terminal]
shell = "/bin/zsh"   # por defecto, $SHELL; en Windows, PowerShell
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

## Si no aparece la ventana

Cierra las versiones de desarrollo anteriores que sigan abiertas. El escritorio
instalado y el desarrollo ahora usan perfiles separados. Si defines
`WEFT_DATA_DIR`, evita compartirlo entre dos procesos en ejecución.

## Licencia

MIT. Weft no está afiliado a Warp y no contiene código, textos, iconos ni
temas de Warp.
