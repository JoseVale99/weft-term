# Weft nativo · prototipo 0.2.0

Prueba independiente con Iced, WGPU y el motor local `weft-term`. La aplicación
principal sigue en Tauri. Este binario abre shells reales con el directorio
actual y las preferencias del shell del usuario. No abre la base de datos de
Weft ni importa sus espacios guardados.

Desde la raíz del repositorio:

```sh
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
./ui/iced/target/release/weft-iced
```

El diseño inicial tiene tres paneles. Con `--single` se abre uno. El parámetro
opcional `--capture` guarda una captura de la propia ventana a los cuatro
segundos en `weft-preview.ppm` en el directorio actual sin sobrescribir archivos.
Puede incluir texto del shell. Usarlo solo con una sesión preparada para ello.

| Acción | Control |
| --- | --- |
| Cambiar el foco | Clic en el panel o en la barra lateral |
| Dividir a la derecha o abajo | Ctrl Mayús D o Ctrl Mayús E |
| Redimensionar | Arrastrar el separador |
| Consultar el historial | Rueda del ratón |
| Copiar la vista completa | Ctrl Mayús C |
| Pegar | Ctrl Mayús V |
| Cerrar el panel y su proceso | Ctrl Mayús W o × |
| Cambiar opacidad | Botón de la barra superior |

Cerrar un panel termina su sesión sin confirmación. Para probarlo, evitar
trabajos que deban sobrevivir al cierre. El pegado sin modo entre corchetes
convierte los saltos de línea en espacios.

## Validación

```sh
cd ui/iced
cargo fmt --check
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
python3 measure.py
```

El último comando requiere un escritorio Linux y el binario de producción.
Abre tres PTY temporales e imprime 20.000 líneas por panel. Mide PSS del
proceso gráfico sin shells ni memoria exclusiva de la GPU. El pico es
muestreado. El porcentaje de CPU se calcula sobre un núcleo durante seis
segundos de reposo por fase.

En una ejecución en Fedora se midieron 103,6 MiB al inicio y 126,0 MiB
tras la carga. La CPU en los dos intervalos fue 0,32 % y 2,26 %. Hay que
investigar el segundo valor y repetir con sesiones más largas.

## Alcance

Se conserva el historial de 10.000 filas del motor. Cada PTY tiene lector y
escritor independientes con colas limitadas. Se reutiliza la geometría de los
paneles sin cambios. Se usa una paleta fija basada en Kalamkari Indigo.

Faltan la selección con ratón, los protocolos de ratón de aplicaciones TUI,
atajos avanzados, IME, accesibilidad del texto, ajustes, pestañas, restauración
de espacios, integración de bloques y asistente. Las métricas tipográficas
son fijas y requieren validación con otras fuentes y escalas de pantalla.
La prueba de escritorio se hizo en Fedora. Antes de migrar hay que comprobar
macOS, Windows, la latencia de interacción y las aplicaciones reales.
