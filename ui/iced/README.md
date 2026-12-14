# Weft nativo 0.2.0-alpha.3

Aplicación experimental en Rust, Iced y WGPU con el motor de terminal de Weft.
Es el único escritorio de esta rama. Se puede ejecutar junto a la versión 0.1.5
sin sustituir el paquete instalado ni abrir su base de datos de sesiones.

## Ejecución

Desde la raíz del repositorio se puede compilar y abrir con estos comandos.

```sh
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
WGPU_POWER_PREF=low ./ui/iced/target/release/weft-iced
```

En sesiones X11 se requiere la biblioteca de teclado XKB para X11
(`libxkbcommon-x11-0` en Debian y Ubuntu, `libxkbcommon-x11` en Fedora).

En el paquete portátil para Linux, ejecutar `./weft-iced` desde el directorio
extraído. Conserva el lanzador y el binario juntos. El lanzador solicita
la GPU de bajo consumo cuando está disponible. Para preferir la GPU
de alto rendimiento se puede ejecutar `WGPU_POWER_PREF=high ./weft-iced`.
La selección real depende de los controladores disponibles.
En equipos con OpenGL compatible se puede probar `./weft-iced --opengl`.
Para deshacer el cambio, abrir de nuevo sin esa opción. La prueba en Fedora
con tres paneles, Artisan y Vite dio 52,1 MiB de PSS para Weft con OpenGL
y 86,9 MiB con la preferencia de bajo consumo sin forzar OpenGL. El total
de cada árbol de procesos fue de 906,5 y 930,2 MiB respectivamente.
Son mediciones de una carga concreta, sin contar la memoria dedicada de GPU.

Arranca con tres paneles y el shell del usuario. Usar `--single`
para abrir uno. La opción `--capture` guarda el contenido visible de la
ventana tras cuatro segundos en `weft-preview.ppm` sin sobrescribirlo.
Usarla solo en sesiones sin datos privados.

| Acción | Control |
| --- | --- |
| Cambiar el foco o ajustar paneles | Clic en el panel o arrastrar el separador |
| Dividir a la derecha o abajo | Ctrl Mayús → o Ctrl Mayús ↓ |
| Nueva pestaña o pestaña siguiente | Ctrl Mayús T o Ctrl Tab |
| Mostrar u ocultar sesiones | Ctrl Alt Mayús L |
| Buscar en las terminales | Ctrl Mayús F |
| Guardar la distribución | Ctrl Alt Mayús S |
| Abrir la distribución guardada | Menú de tres puntos |
| Consultar el historial | Rueda del ratón |
| Copiar la selección o la vista | Ctrl Mayús C |
| Pegar | Ctrl Mayús V |
| Cerrar el panel y su proceso sin confirmación | Ctrl Alt Mayús W o × |
| Cerrar la pestaña completa | Ctrl Mayús W |
| Abrir ajustes | Ctrl , |
| Abrir el asistente | Ctrl Mayús A |
| Ocultar el panel derecho | Esc |

Las preferencias iniciales proceden de `WEFT_CONFIG` o de `config.toml` en
el directorio de datos de Weft. Ajustes permite guardar tema, tipografía,
tamaño, cursor, densidad y opacidad. La versión nativa guarda sus preferencias
y una distribución en `iced/settings.json` e `iced/workspace.json` dentro de
`WEFT_DATA_DIR` o del directorio de datos habitual de Weft. Al restaurar,
se añaden pestañas con procesos nuevos, directorios, divisiones y foco.
El historial y los procesos anteriores no se recuperan. El menú de tres puntos
permite nombrar y mover pestañas, además de guardar varios espacios con
nombre en `iced/spaces`. Crear tema permite cambiar el nombre, elegir una muestra de color,
ajustar sus canales RGB y revisar la vista previa. Pulsa Aplicar tema y
luego Guardar cambios. También puedes editar o copiar el JSON. Guarda una paleta personalizada en `iced/custom.json`.
El cursor deja de parpadear después de seis intervalos sin interacción.

Cambios locales consulta Git al abrirse y muestra hasta 300 entradas.
Panel derecho permite copiar comandos de los bloques del shell y explorar
hasta 500 entradas por directorio. El editor admite un borrador en memoria
y archivos de texto UTF-8 de hasta 64 KiB. Guardar comprueba si cambió el
contenido en disco y reemplaza el archivo mediante un temporal. Conserva
permisos básicos. Evitar archivos con enlaces físicos o metadatos especiales.
Ocultar el panel conserva el borrador. Descartar lo elimina.

La búsqueda de archivos recorre hasta 20.000 entradas y presenta hasta
100 resultados. Se inicia al pulsar Intro en el panel de archivos.

## Apariencia

Desde Ajustes o con `./weft-iced --opengl --settings` se abre la página
central de Apariencia. Es posible buscar por nombre o identificador, filtrar
las paletas y previsualizar los cambios antes de guardarlos. El primer arranque
sin preferencias usa Carbon. Los perfiles existentes mantienen su tema.
Esc vuelve a la terminal. Importar TOML lee el portapapeles y Exportar TOML
copia los ajustes visuales compatibles. Las paletas personalizadas se
transfieren por separado mediante JSON en Crear tema. La opción de idioma
actualiza la página de Apariencia. El resto del escritorio sigue en español.

## Asistente

En Ajustes se puede guardar el proveedor de IA y comprobar la conexión.
Guardar actualiza la configuración compartida con el escritorio principal.
La clave del formulario se mantiene en memoria durante la sesión. También
se admiten las variables de entorno del proveedor configurado.

Por defecto se envían al proveedor los mensajes de chat. Activar herramientas
inicia otra conversación y permite que el proveedor solicite archivos del
proyecto, estado de Git, comandos recientes y texto de la terminal. Habilitar
esta opción solo con proyectos y proveedores de confianza. Las órdenes
propuestas requieren aprobación y se envían al panel de origen. El historial
local registra uso, estado, latencia y estimación de coste cuando hay tarifa.
No comparte la base de datos con Tauri.

## Diferencias con 0.1.5

El escritorio nativo mantiene su propio perfil de espacios y abre procesos
nuevos al restaurarlos. El editor de paletas, el orden de las pestañas y los
informes de consumo difieren de la versión anterior. Los binarios de Windows
y macOS Intel son experimentales.

## Comprobaciones

```sh
cd ui/iced
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
WGPU_POWER_PREF=low python3 measure.py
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
