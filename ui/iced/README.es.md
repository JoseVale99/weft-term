# Weft nativo 0.2.8

Aplicación en Rust, Iced y WGPU con el motor de terminal de Weft.
Es el único escritorio de esta rama. Se puede ejecutar junto a la versión 0.1.5
con un perfil independiente. La importación opcional lee una copia de la base
de datos de la versión anterior.

## Novedades de esta versión

La versión 0.2.8 corrige el error de acceso al abrir PowerShell 7 instalado desde Microsoft Store en Windows y mantiene PowerShell con tu perfil por defecto, así que `ls`, los colores y el prompt personalizado funcionan como en tu terminal habitual. Si no hay PowerShell disponible, usa `cmd.exe`.

## Funciones del escritorio

- Restauración de hasta 64 pestañas. Solo se inician los procesos de las pestañas que visitas.
- Explorador con editor, borradores y confirmación antes de descartar cambios.
- Menús de Git y Node.js, estado del repositorio y enlaces web en la terminal.
- Vista previa del prompt, perfiles de color, preferencias de ventana y atajos traducidos.
- Asistente con controles de herramientas, filtros de consumo y presupuesto mensual.

Hay paquetes RPM, DEB y AppImage para Linux, un instalador para Windows y
discos DMG para Mac con Intel y Apple silicon.
El archivo `SHA256SUMS` permite comprobar las descargas.

## Ejecución

Desde la raíz del repositorio se puede compilar y abrir con estos comandos.

```sh
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
./ui/iced/target/release/weft-iced
```

En sesiones X11 se requiere la biblioteca de teclado XKB para X11
(`libxkbcommon-x11-0` en Debian y Ubuntu, `libxkbcommon-x11` en Fedora).

En el paquete portátil para Linux, ejecutar `./weft-iced` desde el directorio
extraído. Conserva el lanzador y el binario juntos. WGPU elige el adaptador por defecto.
Puedes indicar una preferencia con `WGPU_POWER_PREF=low ./weft-iced` o
`WGPU_POWER_PREF=high ./weft-iced`. Si aparece un error de superficie gráfica,
vuelve a probar sin forzar la selección de GPU.
La selección real depende de los controladores disponibles.
En equipos con OpenGL compatible se puede probar `./weft-iced --opengl`.
Para deshacer el cambio, abrir de nuevo sin esa opción. La prueba en Fedora
con tres paneles, Artisan y Vite dio 52,1 MiB de PSS para Weft con OpenGL
y 86,9 MiB con la preferencia de bajo consumo sin forzar OpenGL. El total
de cada árbol de procesos fue de 906,5 y 930,2 MiB respectivamente.
Son mediciones de una carga concreta, sin contar la memoria dedicada de GPU.

Arranca con una terminal. Usa `--three` para la distribución de tres
paneles de las pruebas o `--single` para iniciar con una terminal aunque
esté activada la restauración. La opción `--capture` guarda el contenido visible de la
ventana tras cuatro segundos en `weft-preview.ppm` sin sobrescribirlo.
Usarla solo en sesiones sin datos privados.

| Acción | Control |
| --- | --- |
| Cambiar el foco o ajustar paneles | Clic en el panel o arrastrar el separador |
| Dividir a la derecha o abajo | Ctrl Mayús → o Ctrl Mayús ↓ |
| Nueva pestaña o pestaña siguiente | Ctrl Mayús T o Ctrl Tab |
| Mostrar u ocultar sesiones | Ctrl Alt Mayús L |
| Buscar en las terminales | Ctrl Mayús F |
| Guardar el espacio activo | Ctrl Alt Mayús S |
| Abrir la distribución guardada | Menú de tres puntos |
| Consultar el historial | Rueda del ratón |
| Copiar la selección o la vista | Ctrl Mayús C |
| Pegar | Ctrl Mayús V |
| Cerrar el panel y su proceso sin confirmación | Ctrl Alt Mayús W o × |
| Renombrar una pestaña | Doble clic, clic derecho o Ctrl Alt Mayús R |
| Cerrar la pestaña completa | Ctrl Mayús W, clic central o × |
| Reabrir una pestaña | Ctrl Alt Mayús T |
| Mostrar el explorador | Ctrl Alt Mayús E |
| Guardar el archivo | Ctrl S |
| Abrir ajustes | Ctrl , |
| Abrir el asistente | Ctrl Mayús A |
| Ocultar el panel derecho | Esc |

Sin preferencias previas, Weft abre una ventana de 1440 × 900 con pestañas
horizontales, barra lateral contraída y texto de 15 px. Para ver las sesiones,
pulsa el botón de la barra lateral. Al activar las pestañas verticales en
Apariencia, la lista de sesiones se expande automáticamente.

Las preferencias iniciales proceden de `WEFT_CONFIG` o de `config.toml` en
el directorio de datos de Weft. Ajustes permite guardar tema, tipografía,
tamaño, cursor, densidad y opacidad. La versión nativa guarda sus preferencias
y una distribución en `iced/settings.json` e `iced/workspace.json` dentro de
`WEFT_DATA_DIR` o del directorio de datos habitual de Weft. Al restaurar,
se añaden pestañas con procesos nuevos, directorios, divisiones y foco.
En Ajustes → Apariencia → Paneles puedes activar la restauración al iniciar.
Al cerrar la ventana se guarda la última distribución en
`iced/last-session.json`. Los comandos anteriores, el historial y los procesos
no se recuperan. Si Weft no puede guardar la distribución, puedes cancelar
el cierre para corregir el problema o elegir **Salir sin guardar**.

Cerrar la última pestaña deja la ventana abierta. El menú de tres puntos
permite nombrar y mover pestañas, además de guardar varios espacios con
nombre en `iced/spaces`.

Guardar espacio abre un diálogo con el nombre del espacio actual. Solo incluye
sus pestañas, incluso si hay otros proyectos abiertos. Las pestañas nuevas
pertenecen al espacio activo. Buscar en el espacio también usa este grupo.
Al reiniciar se recuperan los grupos, los nombres, las pestañas fijadas y el
panel activo. Cuando falta una carpeta, el panel abre el directorio de inicio
de Weft y muestra un aviso.

Para traer los espacios guardados de Weft 0.1.x, cierra la versión anterior
y elige **⋯ → Administrar espacios → Importar espacios de Weft 0.1.x**.
La importación crea una copia temporal de `weft.redb` y omite los nombres
que ya existen en el perfil nativo. Los espacios importados aparecen en la
barra lateral. Ábrelos desde allí para iniciar los nuevos procesos.
Cada distribución admite hasta 64 pestañas con hasta 32 paneles por pestaña.
Al restaurar se inician solo los procesos de la pestaña activa. Las otras
pestañas conservan sus directorios y divisiones. Sus shells se abren al
seleccionarlas por primera vez y siguen activos al cambiar de pestaña.

Al cerrar la ventana, Weft guarda el tamaño y el estado maximizado en
`iced/window.json`. También guarda la posición cuando el escritorio la
proporciona. En Linux consulta el orden de los botones de la ventana al
iniciar y al recuperar el foco.

En **Ajustes → Apariencia → Personalizar terminal**, guarda los cambios para
aplicarlos a las terminales nuevas. Para actualizar también los paneles
abiertos, elige **Reiniciar terminales…**. El aviso indica cuántos paneles
cambiarán. Confirmar detiene sus procesos y borra el historial visible de
esos paneles. Puedes cancelar para seguir trabajando sin interrumpirlos.

El clic derecho sobre la terminal abre Copiar y Pegar. Si un programa captura
el ratón, mantén Mayús para seleccionar texto o desplazarte por el historial.
La selección conserva las filas visibles mientras llegan datos nuevos.
El aviso inferior muestra el atajo configurado para copiar. Si estás leyendo
el historial, pulsa el contador de líneas para volver a la salida actual.
Pulsa Esc para volver a ver la salida actual.
El cursor deja de parpadear después de seis intervalos sin interacción.

Pulsa la ruta de la cabecera para abrir Archivos. El menú de tres puntos
también ofrece Archivos y Estado de Git.
En un repositorio, la cabecera muestra la rama y si hay cambios locales. Se actualiza al
cambiar de panel o directorio, al volver el prompt integrado, al guardar un
archivo y al recuperar el foco. Los cambios externos pueden tardar hasta la
siguiente interacción en aparecer. Pulsa el estado de Git para consultar
el repositorio y ver hasta 300 entradas.
Panel derecho permite copiar comandos de los bloques del shell y explorar
hasta 500 entradas por directorio. El editor conserva varios borradores en memoria
y archivos de texto UTF-8 de hasta 2 MiB con líneas de hasta 64 KiB. Guardar comprueba si cambió el
contenido en disco y reemplaza el archivo mediante un temporal. Conserva
permisos básicos. Evitar archivos con enlaces físicos o metadatos especiales.
El botón Panel derecho abre Archivos la primera vez. Después recuerda la
última herramienta usada entre Archivos, Bloques y Buscar.
Arrastra el separador para cambiar el ancho del explorador. Volver conserva
los borradores sin guardar y permite abrir otro archivo. El punto junto al
nombre identifica los cambios pendientes. Descartar los elimina.

En el prompt vacío, los botones de la carpeta, rama y versión de Node
permiten buscar y elegir una opción. La rama cambia con `git switch`.
Para Node se necesita NVM en el shell. En Bash y Zsh, `nvm use` afecta
a la sesión seleccionada y conserva el alias predeterminado. Los selectores
dependen de las marcas del prompt y del gestor de versiones instalado.

La búsqueda de archivos recorre hasta 20.000 entradas y presenta hasta
100 resultados. Se inicia al pulsar Intro en el panel de archivos.

## Apariencia

Desde Ajustes o con `./weft-iced --opengl --settings` se abre la página
central de Apariencia. Es posible buscar por nombre o identificador, filtrar
las paletas y previsualizar los cambios antes de guardarlos. El primer arranque
sin preferencias usa Carbon. Los perfiles existentes mantienen su tema.
El idioma se guarda al seleccionarlo. La opacidad se guarda al soltar el
control o tras una pausa al ajustarla con el teclado. Ambas opciones se
guardan por separado, sin confirmar las demás modificaciones de apariencia.

En Importar TOML puedes elegir un archivo con el selector del sistema,
arrastrarlo o pegar el texto. El límite es de 64 KiB. Pulsa Cargar vista
previa y, si quieres conservarla, Guardar cambios. Exportar TOML permite
revisar los ajustes visuales y copiarlos al portapapeles.

En Temas puedes crear una paleta a partir de la activa, ajustar los canales
RGB y copiar o pegar su JSON. Para modificar una paleta personalizada,
elige Editar tema y luego Actualizar tema. Crear copia conserva la original.
Guarda los cambios para conservar la colección en `iced/custom.json`.
La aplicación también lee el formato anterior de una sola paleta.

La opción de idioma actualiza los controles principales de la interfaz.
Algunos mensajes de estado y errores siguen en español.

## Asistente

El asistente ocupa el área central. Intro envía el mensaje y Mayús Intro
añade una línea al borrador. En Ajustes se puede guardar el proveedor de IA y comprobar la conexión.
Guardar actualiza la configuración compartida con el escritorio principal.
La clave del formulario se mantiene en memoria durante la sesión y se asocia
a la URL del servidor. Deja el campo vacío para conservarla al cambiar de
modelo. El botón de eliminación solo quita la clave de sesión. También se
admiten las variables de entorno del proveedor configurado.

Por defecto se envían al proveedor los mensajes de chat. Activar herramientas
inicia otra conversación y permite que el proveedor solicite archivos del
proyecto, estado de Git, comandos recientes y texto de la terminal. Habilitar
esta opción solo con proyectos y proveedores de confianza. Las órdenes
propuestas requieren aprobación y se envían al panel de origen. El historial
local registra uso, estado, latencia y estimación de coste cuando hay tarifa.
En Consumo de IA puedes filtrar por período, modelo y proyecto, y revisar
las últimas 100 solicitudes de la selección. El presupuesto mensual incluye
todas las solicitudes correctas del mes con tarifa conocida, independientemente
de los filtros, dentro de los últimos 5.000 registros. La opción Hoy usa UTC.
El escritorio nativo mantiene su propia base de datos de consumo.

## Diferencias con 0.1.5

El escritorio nativo mantiene su propio perfil de espacios y abre procesos
nuevos al restaurarlos. El editor de paletas, el orden de las pestañas y los
informes de consumo difieren de la versión anterior.

## Comprobaciones

```sh
cd ui/iced
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
python3 measure.py
```

La medición requiere un escritorio Linux y usa un perfil temporal con tres
PTY. Lee la memoria proporcional del proceso nativo en /proc. Cada fase
muestra la mediana de 30 muestras separadas por 200 ms y el tiempo de CPU
en reposo durante ese intervalo. Para medir un proyecto local con dependencias instaladas se puede ejecutar
`python3 measure_project.py /ruta/al/proyecto`. Requiere PHP, npm, Python con
pidfd y espacio para copiar el proyecto. Ejecuta Artisan y el script dev de
npm en una copia temporal sin .env, en puertos de bucle local. Usar solo
proyectos de confianza. La copia conserva enlaces simbólicos. La prueba
comprueba ambos puertos, mide PSS durante diez segundos y cierra los procesos
de prueba. No hace peticiones de negocio ni mide el uso de la GPU.

Para incluir OpenCode en el tercer panel, usa
`python3 measure_project.py /ruta/al/proyecto --opencode`. Requiere el
ejecutable `opencode` en el PATH. La prueba usa un directorio personal
temporal, comprueba que el proceso siga abierto durante el muestreo y
no envía mensajes al modelo. Mide la interfaz en espera.
