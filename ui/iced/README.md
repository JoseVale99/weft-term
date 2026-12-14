# Weft nativo 0.2.0-alpha.1

Aplicación experimental en Rust, Iced y WGPU con el motor de terminal de Weft.
Se ejecuta en paralelo al escritorio Tauri. No sustituye el paquete instalado
ni abre la base de datos de sesiones de Tauri.

## Ejecución

Desde la raíz del repositorio se puede compilar y abrir con estos comandos.

```sh
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
./ui/iced/target/release/weft-iced
```

En el paquete portátil para Linux, ejecutar `./weft-iced` desde el directorio
extraído. Arranca con tres paneles y el shell del usuario. Usar `--single`
para abrir uno. La opción `--capture` guarda el contenido visible de la
ventana tras cuatro segundos en `weft-preview.ppm` sin sobrescribirlo.
Usarla solo en sesiones sin datos privados.

| Acción | Control |
| --- | --- |
| Cambiar el foco o ajustar paneles | Clic en el panel o arrastrar el separador |
| Dividir a la derecha o abajo | Ctrl Mayús D o Ctrl Mayús E |
| Nueva pestaña o pestaña siguiente | Ctrl Mayús T o Ctrl Tab |
| Mostrar u ocultar sesiones | Ctrl Mayús B |
| Buscar en las terminales | Ctrl Mayús F |
| Guardar la distribución | Ctrl Mayús S |
| Abrir la distribución guardada | Menú de tres puntos |
| Consultar el historial | Rueda del ratón |
| Copiar la selección o la vista | Ctrl Mayús C |
| Pegar | Ctrl Mayús V |
| Cerrar el panel y su proceso sin confirmación | Ctrl Mayús W o × |
| Abrir el asistente | Ctrl Mayús A |
| Ocultar el panel derecho | Esc |

Las preferencias iniciales proceden de `WEFT_CONFIG` o de `config.toml` en
el directorio de datos de Weft. Ajustes permite guardar tema, tipografía,
tamaño, cursor, densidad y opacidad. La versión nativa guarda sus preferencias
y una distribución en `iced/settings.json` e `iced/workspace.json` dentro de
`WEFT_DATA_DIR` o del directorio de datos habitual de Weft. Al restaurar,
se añaden pestañas con procesos nuevos, directorios, divisiones y foco.
El historial y los procesos anteriores no se recuperan.

Cambios locales consulta Git al abrirse y muestra hasta 300 entradas.
Panel derecho permite copiar comandos de los bloques del shell y explorar
hasta 500 entradas por directorio. El editor admite un borrador en memoria
y archivos de texto UTF-8 de hasta 64 KiB. Guardar comprueba si cambió el
contenido en disco y reemplaza el archivo mediante un temporal. Conserva
permisos básicos. Evitar archivos con enlaces físicos o metadatos especiales.
Ocultar el panel conserva el borrador. Descartar lo elimina.

El asistente admite conversación con proveedores compatibles con OpenAI
configurados en `agent`, con modelo definido. El envío transmite la conversación
al proveedor elegido. Se puede usar `WEFT_API_KEY` con HTTPS u
`OPENAI_API_KEY` para la API de OpenAI. No ejecuta herramientas. El contador
muestra los tokens informados durante la sesión. Faltan el historial de costes
y el flujo de aprobación de herramientas del escritorio principal.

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
en reposo durante ese intervalo. Una ejecución local en Wayland dio estos
resultados.

| Fase | PSS mediana | CPU en reposo |
| --- | ---: | ---: |
| Tres paneles al inicio | 120,0 MiB | 2,43 % |
| Tras 20.000 líneas por panel | 142,2 MiB | 0,65 % |

La medición excluye los procesos hijos y no cuantifica la memoria de vídeo
dedicada. Es una carga sintética y no establece un máximo para proyectos
reales. La captura de ejemplo usa salida simulada. Falta validar otros
sistemas operativos y comparar ambas interfaces con el mismo proyecto real.
