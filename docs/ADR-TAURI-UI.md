# Interfaz Tauri, Svelte y Tailwind

## Decisión del usuario

El usuario aclaró que quiere una interfaz web con Tailwind CSS y Rust como
base de la aplicación, tomando la arquitectura de limusic como referencia.
Se adopta Tauri para el escritorio y Svelte con TypeScript y Tailwind para
la interfaz. La regla anterior de interfaz íntegra en Rust queda sustituida
por esta decisión. El diseño y los recursos gráficos de Weft son propios.

## Responsabilidades

Rust conserva el control de PTY/ConPTY, parser VT, grid, scrollback, bloques,
procesos, sesiones, configuración, base redb, transporte y métricas de IA.
Svelte presenta pestañas, espacios, ajustes, temas, bloques y conversaciones.
Tailwind define los estilos y los tokens visuales compartidos.
Tauri integra ventanas y comunicación tipada con Rust mediante comandos y
canales. El WebView del sistema ejecuta la interfaz. Node sirve para compilar
los assets durante desarrollo y empaquetado.

## Migración y aceptación

1. Preparar el frontend Svelte/TypeScript/Tailwind y su build reproducible.
2. Crear un host Tauri y probar una única sesión real desde abrir hasta cerrar,
   incluyendo resize, input, salida incremental y cancelación.
3. Diseñar un protocolo acotado de cambios del grid, cursor, estilos y bloques.
   Rust conserva la interpretación VT. Agrupar salida y aplicar backpressure
   para que una salida masiva mantenga responsiva la interfaz.
4. Conectar pestañas, títulos, fijación, espacios y apariencia a las APIs Rust.
5. Conectar agente y consumo. Mantener secretos y red de proveedores en Rust.
6. Certificar selección, IME, Unicode, scrollback y pantalla alternativa con
   el corpus existente y pruebas de integración del nuevo frontend.
7. Medir arranque, memoria total de Rust y WebView, latencia tecla a pintura y
   salida intensa en Fedora, Windows y macOS. Registrar hardware y condiciones
   antes de afirmar mejoras de velocidad.
8. Adaptar CI y paquetes a los assets frontend y requisitos de Tauri.

La ventana GPU y el TUI siguen disponibles durante la migración como puntos
de comparación. La migración del modo por defecto ocurre al pasar la prueba
de sesión real, los recorridos de usuario y las mediciones multiplataforma.

## Referencias

- https://github.com/SimoHypers/limusic
- https://raw.githubusercontent.com/SimoHypers/limusic/master/ui/package.json
- https://v2.tauri.app/concept/architecture/
