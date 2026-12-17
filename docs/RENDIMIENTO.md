# Memoria y renderizado de la terminal

## Historial

La prueba siguiente genera tres paneles de 160 × 40, cada uno con 10.000
filas de historial de 21 caracteres. Informa de los bytes de celdas almacenadas
y verifica la profundidad de los tres historiales.

```sh
cargo test -p weft-term --test engine three_full_histories -- --ignored --nocapture
```

Con la misma carga en Linux, las celdas pasaron de 115.200.000 a 15.120.000
bytes. El pico RSS del ejecutable de prueba, medido por separado de Cargo con
`getrusage(RUSAGE_CHILDREN)`, pasó de 117.616 a 19.456 KiB. La diferencia
depende del ancho de las filas y del contenido. Una línea llena no ofrece
relleno para ahorrar. Se conservan los espacios con atributos y los tramos
con salto automático. El lector que necesita una fila completa usa
`view_cell` o añade celdas por defecto hasta el ancho de la pantalla.

## Escritorio nativo

La [guía del escritorio](../ui/iced/README.es.md) describe las mediciones
del proceso de Weft y de los procesos iniciados en las terminales. Para
repetirlas en Linux consulta [measure.py](../ui/iced/measure.py) y
[measure_project.py](../ui/iced/measure_project.py).

## Linux con Wayland

Desde esta revisión, Weft intenta usar OpenGL en Wayland si el usuario no
definió `WGPU_BACKEND`. Ante un error de creación del contexto gráfico
vuelve a arrancar una vez con la selección habitual de WGPU. En X11 conserva
la selección habitual. Para comparar en el mismo equipo se puede ejecutar
`WGPU_BACKEND=vulkan weft-iced`. Las aplicaciones de las PTY no heredan
la selección automática.

### Medición local en Fedora

Medianas de memoria proporcional (PSS) en MiB del proceso de Weft, con tres
paneles en Wayland. Comparación consecutiva con el ejecutable instalado,
sin cambiar el historial ni la resolución de la ventana.

| Escenario | 0.2.0 instalada | Rama optimizada |
| --- | ---: | ---: |
| Tres PTY en reposo | 100,1 | 51,6 |
| Tras escribir 20 000 líneas por PTY | 122,5 | 73,6 |
| Laravel, Vite y shell | 101,4 | 53,5 |
| Árbol completo con Laravel, Vite y shell | 959,0 | 908,2 |

Los productores tardaron 0,31 s en ambas corridas. El proceso de Weft usó
0,18 y 0,19 segundos de CPU durante la escritura, respectivamente. El tiempo
incluye la espera de los productores y el intervalo de muestreo de 100 ms.
No mide la latencia hasta la presentación del último fotograma.

Con OpenCode en el tercer panel, la rama optimizada midió 61,5 MiB para
Weft y 2160,4 MiB para todo el árbol. El uso de procesos externos varía
con el proyecto. La memoria del grupo que muestra el monitor del sistema
puede usar otra contabilidad.

Para repetir la medición desde la raíz del repositorio en Linux:

```sh
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
python3 ui/iced/measure.py /usr/bin/weft-iced
python3 ui/iced/measure.py
python3 ui/iced/measure_project.py /ruta/al/proyecto /usr/bin/weft-iced
python3 ui/iced/measure_project.py /ruta/al/proyecto
python3 ui/iced/measure_project.py /ruta/al/proyecto --opencode
```

El proyecto de confianza debe tener instaladas sus dependencias de PHP y
Node. El ensayo ejecuta los comandos del proyecto en una copia temporal.

## Latencia de entrada con tres paneles en Fedora

La rama `codex/input-latency`, basada en el merge 51f58ed de 0.2.1,
envía texto sin modificadores directamente a la cola de la PTY cuando
la terminal activa no necesita actualizar selección, prompt ni historial.
La salida del programa provoca el redibujado. Si una tecla necesita una
acción de interfaz, las siguientes teclas del mismo lote pasan por la misma
cola de mensajes para conservar el orden. Se mantuvo la sincronización gráfica.

Se comparó el binario local de release con Warp stable 2026.12.09.08.19
en dos pantallas virtuales KWin con Xwayland. Cada aplicación tuvo una
ventana de 1440 × 900, tres paneles con zsh y un proceso Python en modo
raw por panel. La disposición de los paneles y las fuentes fueron las propias
de cada aplicación. Tras una ronda de calentamiento se alternó el orden
durante 120 rondas cada 10 segundos. En cada ronda, cada sonda escribió
2000 líneas. Después de esperar 550 ms desde la última ráfaga se enfocó
cada panel y se midió desde la inyección de una tecla con XTest hasta el
cambio de color de un píxel de la pantalla virtual, consultado cada 1 ms.
Las seis sondas recibieron todas las entradas.

| Medida en 20 minutos | Weft optimizado | Warp |
| --- | ---: | ---: |
| Mediana de 360 respuestas | 6,32 ms | 9,23 ms |
| Percentil 95 por rango más próximo | 12,44 ms | 19,37 ms |
| Máximo | 26,89 ms | 28,69 ms |
| Mediana de 120 muestras de PSS | 147,30 MiB | 552,14 MiB |
| CPU acumulada | 5,07 s | 27,82 s |
| CPU media de un núcleo | 0,42 % | 2,32 % |

Se contabilizó Weft frente al proceso de Warp y sus dos auxiliares warp.
Se excluyeron shells, sondas, compositor y procesos externos. La medición
no incluye teclado físico ni monitor y no representa escritura durante
una ráfaga, edición con IME o una prueba nativa de Wayland, Windows o macOS.
En otra ejecución con el mismo protocolo, Weft 0.2.1 registró 15,99 ms
de mediana, 26,12 ms de p95, 146,97 MiB y 5,36 s de CPU acumulada.
La variación de PSS entre ambas corridas fue de 0,33 MiB.

Para comprobar el orden se enviaron 50 repeticiones de letras intercaladas
con flecha izquierda, Ctrl+C y retroceso por panel con 2 ms de retardo.
Cada sonda recibió los 800 bytes esperados, tanto en la prueba independiente
como al terminar la carga prolongada.
