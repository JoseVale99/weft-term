# Plan — Web oficial de Weft

> Landing page estática, minimalista y con estética de terminal, desplegada en Cloudflare Pages.
> Referencia de arquitectura: `midudev/midulive` (web estática, i18n ES/EN, descargas desde GitHub Releases).

---

## 1. Decisiones tomadas

| Decisión | Elección | Notas |
|---|---|---|
| Framework | **Astro 5** (output 100% estático) | Ver §2 |
| Estilos | **Tailwind CSS 4** | Tokens de color como CSS variables configurables |
| Diseño | **Minimalista, inspirado en terminal** | Ver §4 |
| Colores | **Tema "Carbon" de la app** (`ui/iced/support/themes.json`) | Configurables, ver §5 |
| Idiomas | ES (default) + EN (`/en/`) | Como midulive |
| Descargas | Directas a GitHub Releases con detección de OS | Sin backend |
| Ubicación | Carpeta `web/` dentro de este repo (monorepo) | Igual que midulive |
| Hosting | **Cloudflare Pages** (deploy automático desde GitHub) | Dominio: pendiente (candidato: `weft.dev` o `weft-term.pages.dev` por ahora) |

## 2. ¿Por qué Astro y no otra cosa?

| Opción | Veredicto |
|---|---|
| **Astro 5** ✅ | Genera HTML estático con **cero JS por defecto** (el mismo resultado que la web de midulive, que es HTML/CSS/JS puro) pero con componentes reutilizables, i18n integrado, colecciones y build moderno. Ideal para una landing. |
| HTML/CSS/JS puro (como midulive) | Válido, pero sin componentes ni i18n estructurado; más difícil de mantener al crecer. Astro produce lo mismo en el output. |
| Vue / Angular | ❌ Overkill: SPAs con runtime JS pesado para una página que es 95% contenido estático. Si algún día hace falta una isla interactiva, Astro permite añadir Vue/React solo en esa isla. |
| Next.js / Nuxt | ❌ Pensados para apps con servidor; no aportan nada aquí y complican el deploy estático. |

**Conclusión:** Astro + Tailwind. Output estático en `dist/`, perfecto para Cloudflare Pages.

## 3. Estructura del proyecto

```
web/
├── PLAN.md                  ← este archivo
├── package.json
├── astro.config.mjs         ← output estático, i18n ES/EN, sitemap
├── package-lock.json        ← instalación reproducible con npm ci
├── public/
│   ├── _headers             ← reglas de caché para Cloudflare (como midulive)
│   ├── favicon.svg          ← logo >_ de Weft
│   ├── fonts/               ← woff2 locales con sus licencias
│   └── robots.txt
├── src/assets/screenshots/  ← capturas reales de Weft para <Image />
├── src/data/release.json    ← versión y archivos verificados (§6.1)
├── src/
│   ├── config/site.ts       ← idiomas, enlaces, navegación y secciones
│   ├── styles/theme.css     ← ⭐ ÚNICA fuente de verdad de los colores (CSS vars)
│   ├── i18n/
│   │   ├── es.json
│   │   └── en.json
│   ├── components/
│   │   ├── Icon.astro
│   │   ├── Nav.astro
│   │   ├── Hero.astro
│   │   ├── TerminalDemo.astro   ← terminal animada (typing effect, JS vanilla)
│   │   ├── Features.astro
│   │   ├── FeatureCard.astro
│   │   ├── Screenshots.astro
│   │   ├── NativeEdge.astro     ← sección "Sin Electron. Puro Rust."
│   │   ├── Download.astro       ← detección de OS → asset del release
│   │   ├── Faq.astro
│   │   └── Footer.astro
│   ├── layouts/Landing.astro ← composición compartida por idioma
│   ├── layouts/Base.astro   ← <head>, SEO, OG tags, fuentes
│   └── pages/
│       ├── 404.astro        ← enlaces a ambos idiomas
│       ├── index.astro      ← ES (default)
│       └── en/index.astro   ← EN
└── dist/                    ← output del build (lo que sube Cloudflare)
```

### 3.1. Reglas de implementación en Astro

- Activar TypeScript estricto. Definir en `src/config/site.ts` los idiomas disponibles, el predeterminado, los enlaces externos y el orden y visibilidad de las secciones. Compartir esa configuración con Astro, el selector y el SEO. Derivar la navegación de las secciones activas para evitar enlaces rotos.
- Mantener las rutas como entradas mínimas a `Landing.astro`. Resolver el idioma y el diccionario al generar el HTML. Usar un helper tipado para enlaces internos y claves de traducción. Evitar textos fijos y condiciones por idioma dispersas en los componentes. Mantener datos de versiones y paquetes en `release.json`.
- Definir una interfaz `Props` por componente que reciba datos. Pasar textos, enlaces e iconos desde la sección que los usa. Usar slots para contenido enriquecido y variantes tipadas para estilos compartidos. Por ejemplo, `FeatureCard` recibe título, descripción e icono y se puede usar fuera de la portada sin importar el diccionario ni conocer la ruta.
- Centralizar colores, tipografías, radios, espaciado y estados de foco en `theme.css`. Usar nombres por función como `surface`, `text` y `accent`. Cambiar la paleta debe actualizar todos los componentes sin editar sus plantillas. Evitar valores hexadecimales locales y clases de Tailwind construidas por concatenación.
- Generar HTML semántico y estático por defecto. Reservar los scripts para interacciones que lo necesiten y limitar cada uno a su instancia. Probar dos instancias en una página para detectar identificadores duplicados o controles que afecten a otra instancia.
- Validar configuración y datos durante el build. Fallar ante traducciones ausentes, identificadores duplicados o un idioma predeterminado fuera de la lista. Ejecutar `astro check` en CI y añadir pruebas de comportamiento para cada interacción.

## 4. Diseño: minimalista con alma de terminal

Principio rector: **la web debe sentirse como la app**. Una terminal elegante, no una plantilla SaaS genérica.

- **Fondo oscuro sólido** (`--color-surface`), mucho espacio en blanco/negro, una sola columna de contenido, ancho máximo ~72rem.
- **Tipografía protagonista:**
  - Mono (**JetBrains Mono**) para el cuerpo, comandos, etiquetas y detalles → refuerza la identidad terminal.
  - Sans geométrica (**Space Grotesk**) solo para titulares grandes.
- **Motivo recurrente:** el prompt `>_` del logo: cursor parpadeante en el hero, prefijos `$` en secciones, bloques de código con chrome de ventana de terminal (barra con ●●●).
- **Terminal animada en el hero:** typing effect en JS vanilla que escribe comandos reales de Weft y muestra su "salida" (command blocks con exit code y duración, como la app). La salida es ilustrativa y nunca ejecuta comandos.
- **Detalles sutiles (nada recargado):**
  - Líneas de 1px en `--color-border`, esquinas apenas redondeadas (4–6px).
  - Un único glow radial tenue detrás del hero en el color acento.
  - Grid de fondo tipo blueprint *muy* tenue (opcional, desactivable).
  - Contenido visible desde el primer render. Reservar el JS para la demo y la sugerencia de sistema.
- **Sin:** glassmorphism pesado, gradientes arcoíris, 3D, partículas, librerías de animación. Minimalista = rápido + atemporal.

### 4.1. Iconos

Usar iconos elegantes, discretos y reconocibles solo cuando ayuden a entender una función o acción. Priorizar la familia SVG de §6.3, con líneas redondeadas, grosor uniforme y color heredado. Centralizar nombres permitidos, tamaños y accesibilidad en `Icon.astro`. Alinear ópticamente los iconos con el texto. Evitar emojis como controles, mezclar estilos y decorar cada título por rutina.

## 5. Colores: configurables y sacados de la app

Los colores vienen del tema por defecto de Weft (**Carbon / weft-dark**, de `ui/iced/support/themes.json`) y viven en **un solo archivo**: `src/styles/theme.css`, como CSS custom properties. Cambiar un valor ahí recolorea toda la web. Tailwind los consume como tokens (`bg-surface`, `text-accent`, …).

```css
/* src/styles/theme.css — única fuente de verdad */
@theme static {
  /* Carbon surfaces */
  --color-surface: #12151a;   /* fondo principal */
  --color-panel:   #191e25;   /* cards, panels, chrome de terminal */

  /* Text */
  --color-text:    #d6d9e0;   /* texto principal */
  --color-muted:   #9ba5b5;   /* texto secundario */
  --color-border:  #2a2f38;   /* bordes 1px */

  /* Accents */
  --color-accent:  #93d9b0;   /* verde menta del logo >_  → CTA, highlights */
  --color-blue:    #82c3f5;   /* acento de la UI de la app → links, focos */
  --color-violet:  #c3a6ec;   /* acentos puntuales (badges, detalles) */
  --color-amber:   #e9ca83;   /* advertencias, métricas */
  --color-red:     #ef8a9c;   /* exit codes != 0 */

  /* Extend with ANSI colors as needed. */
}
```

- **Tailwind 4** — importar `tailwindcss` antes de `@theme static` y conectar `@tailwindcss/vite` en Astro. El verde ANSI se usa para el CTA con texto oscuro. El acento original de Carbon es azul y el borde es propio de la web.
- **Configuración:** para probar otro tema de la app (hay 79 en `themes.json`) solo se sustituyen estas variables; incluso se puede generar `theme.css` desde el JSON con un script si algún día queremos theme-switcher.
- **Modo claro:** no en v1. La app y la marca son dark-first. La estructura de variables lo deja listo.

## 6. Contenido y secciones (una sola página, estilo midulive)

### Criterios de redacción para ambos idiomas

- Escribir con naturalidad y precisión, como quien explica una herramienta que usa a diario. Describir qué puede hacer la persona y elegir verbos concretos para los botones. Evitar frases de relleno, superlativos sin pruebas, fórmulas repetitivas y eslóganes genéricos como «Lleva tu productividad al siguiente nivel».
- No usar guiones largos (—) ni semirrayas (–) en ningún texto publicado, incluidos títulos, descripciones, metadatos y textos alternativos. Preferir puntos, comas o frases más cortas. Conservar la sintaxis exacta de comandos y nombres técnicos.
- Redactar cada versión según el uso natural de su idioma. Leer ambas en voz alta y revisar que las acciones sean claras, incluso fuera de contexto. Usar «Descargar Weft» y «Download Weft», por ejemplo.
- Los nombres internos de las secciones que siguen sirven para organizar el desarrollo. Traducir las etiquetas visibles y mantener una terminología coherente en toda la página.

1. **Nav** — logo `>_ Weft` · links: Features, Screenshots, Download · botón GitHub · toggle ES/EN.
2. **Hero** — `$ weft` como titular + tagline: *"Abre una terminal, edita archivos y revisa tus cambios de Git en la misma ventana."* · terminal animada · CTAs: **Descargar** (acento menta) + **GitHub** · badges: Linux · macOS · Windows · MIT.
3. **Features** — grid 2×3 de cards minimalistas (icono mono + título + 1 línea):
   - Terminal multipanel (splits, tabs)
   - Command Blocks (historial estructurado, exit codes)
   - Workspace (explorador, editor, Git local)
   - AI Assistant (OpenAI-compatible, aprobación de comandos)
   - Customization (79 temas, fuentes, atajos)
   - Nativo (Iced + WGPU, sin WebView)
4. **Screenshots** — las 3 imágenes de `web/src/assets/screenshots/` (§6.3) en una galería de enlaces a tamaño completo, con pies de foto traducidos.
5. **Native Edge** — *"Cómo está hecho Weft"* · explicar Iced y WGPU. Publicar cifras de memoria o rendimiento solo con versión, equipo y prueba reproducible.
6. **Download** — selector manual con sugerencia de sistema y comandos seleccionables según el paquete (§6.1).
7. **FAQ** — 3–4 preguntas (¿gratis? MIT · ¿Windows/macOS? sí · ¿config? `config.toml` · ¿IA? trae tu propia API key).
8. **Footer** — `>_ © Weft · MIT` · links: GitHub, Releases, Docs, User Guide.

### 6.1. Descargas y mantenimiento de versiones

- El CTA del hero lleva a `#download`. Mostrar todos los sistemas sin JS. La detección solo resalta una opción, nunca inicia una descarga ni deduce la arquitectura o la distribución. En móvil o si hay dudas, mostrar el selector completo.
- Para cada versión estable, quien publique la release revisará sus archivos en [GitHub Releases](https://github.com/JoseVale99/weft-term/releases) y actualizará `web/src/data/release.json` en un PR. Guardar etiqueta, sistema, arquitectura, formato y nombre exacto de cada archivo. Generar enlaces, versión visible y comandos desde esos datos en ambos idiomas.
- Construir las URL con `https://github.com/JoseVale99/weft-term/releases/download/<tag>/<archivo>`. Enlazar las notas y `SHA256SUMS` de esa misma etiqueta si existe, junto con instrucciones de verificación. Incluir avisos de firma y requisitos según las notas.
- El README de v0.2.0 enumera RPM, DEB, AppImage, EXE y DMG. El flujo `native-*` de `.github/workflows/release.yml` prepara archivos comprimidos de prueba. Mantenerlos separados. Si falta un paquete, omitir su botón. Sin versión verificada, mostrar solo «Ver versiones en GitHub». El sitio estático no se actualiza al crear una etiqueta.
- Al actualizar capturas, copiar las originales al árbol de la web, comprobar que no contienen secretos ni datos personales y revisar los textos de ambas traducciones. Usar recursos propios o con licencia compatible y conservar los créditos.

### 6.2. Accesibilidad e idiomas

- Objetivo WCAG 2.2 AA. Incluir enlace para saltar al contenido, un H1, foco visible, navegación por teclado y FAQ con `details/summary`. Acompañar los estados de éxito y error con texto.
- Renderizar un ejemplo completo en HTML. Animar una sola vez durante menos de cinco segundos, sin anunciar cada carácter al lector de pantalla. Con `prefers-reduced-motion: reduce`, dejar el ejemplo estático y el cursor fijo.
- Compartir plantilla e identificadores de sección. El selector ES/EN enlaza directamente a la otra ruta sin redirección automática. Traducir también metadatos, textos alternativos, controles y mensajes de descarga.

### 6.3. Recursos visuales disponibles

Rutas relativas a `web/`. Importar los PNG de `src/assets/screenshots/` con Astro. Usar la captura de terminal como imagen principal y alternativa estática a la animación. Evitar otro marco de ventana sobre las capturas.

| Archivo | Texto alternativo ES | Alt text EN |
|---|---|---|
| `terminal.png` (1080 × 710) | Fastfetch muestra Fedora y la paleta de colores en Weft. | Fastfetch displays Fedora and the color palette in Weft. |
| `project.png` (1080 × 710) | Árbol de archivos de Orbit y dos pruebas de Python superadas en Weft. | Orbit project tree and two passing Python tests in Weft. |
| `weft-appearance.png` (1440 × 900) | Ajustes de tipografía y cursor con vista previa de la terminal. | Font and cursor settings with a terminal preview. |

Las dos primeras son capturas directas de Weft en Linux con un proyecto de demostración. La tercera procede de `docs/screenshots/`. La interfaz de las capturas está en español.

- **Marca** — `public/weft.png` (512 × 512) procede de `ui/iced/icons-app/icon.png`. Usar `/favicon.svg` como variante vectorial para pestañas.
- **Redes** — `public/og.png` (1200 × 630) sirve para ambos idiomas. Usar su URL absoluta en Open Graph y Twitter Card.
- **Iconos** — `public/icons/*.svg` (24 × 24). En orden de las seis tarjetas usar `columns-2`, `rows-2`, `folder-open`, `bot`, `palette` y `square-terminal`. Para acciones y detalles están `download`, `clipboard`, `check`, `git-branch` y `keyboard`.
- Insertar los SVG en línea para heredar `currentColor`, o aplicar una máscara CSS con `/icons/<nombre>.svg`. Ocultar los decorativos con `aria-hidden="true"` y dar nombre accesible a cada botón. Conservar `public/icons/LICENSE` para los diez iconos adaptados de Lucide desde `ui/iced/icons/`. El de descarga es propio.

## 7. SEO y rendimiento

- Metas + Open Graph + Twitter Card con screenshot como imagen OG.
- Definir `site` con el dominio de producción, `lang`, canonical propio por idioma y alternates recíprocos `es`, `en` y `x-default` hacia la raíz. Referenciar en `robots.txt` el índice real generado por `@astrojs/sitemap`. Excluir previews de la indexación con `X-Robots-Tag: noindex` solo en esos entornos.
- Fuentes woff2 con subset, `@font-face` con `size-adjust` y `preload` (técnica de midulive) para evitar layout shift.
- Imágenes en AVIF/WebP vía `<Image />` de Astro, con dimensiones explícitas y carga diferida fuera de la primera pantalla.
- Objetivo: **Lighthouse 100/100/100/100** y < 50 KB de JS total.

## 8. Deploy en Cloudflare Pages

1. Push de `web/` al repo `JoseVale99/weft-term`.
2. En Cloudflare Pages → *Connect to Git* → seleccionar el repo:
   - **Root directory:** `web`
   - **Build command:** `npm run build`
   - **Output directory:** `dist`
3. `public/_headers` con caché inmutable para assets fingerprinted (patrón midulive):
   ```
   /_astro/*
     Cache-Control: public, max-age=31536000, immutable
   ```
   Revalidar HTML y fuentes sin hash. Comprobar las cabeceras en el despliegue.
4. Dominio: fase posterior — `weft-term.pages.dev` al inicio; candidatos `weft.dev` / `weftterm.dev`.

## 9. CI de GitHub: que `web/` no dispare el CI de Rust

- **Rust** — conservar `workflow_call` y los disparadores de `ci.yml`. Revisar primero los checks obligatorios de la rama. Si los hay, detectar dentro del workflow los cambios exclusivos de `web/**` y omitir solo los trabajos costosos. Mantener un resultado obligatorio que falle si falla la detección o cualquier prueba requerida. Los cambios mixtos y las llamadas de release ejecutan la suite completa. Si no hay checks obligatorios afectados, basta con `paths-ignore` en push y PR.
- **Web** — fijar la misma versión de Node en desarrollo, CI y Pages. Antes del scaffold confirmar compatibilidad de Astro, Tailwind y Vite. En `.github/workflows/web.yml` ejecutar desde `web/` los comandos `npm ci`, `npm run check` (Astro y paridad de claves ES/EN), `npm test` y `npm run build`. Probar generación de enlaces con versión válida, paquete ausente y catálogo vacío. Verificar rutas y anclas del HTML generado. Incluir cambios del propio workflow en el filtro y aplicar la misma regla sobre checks obligatorios.
- **Pages** — configurar producción en `main`, previews para PR y rutas observadas `web/**`. Mantener todos los insumos dentro de esa carpeta. Ignorar `node_modules/`, `.astro/` y `dist/` en Git.

## 10. Fases de ejecución

| Fase | Entregable | Criterio de salida |
|---|---|---|
| **1. Scaffold** | Astro + Tailwind + `theme.css` con tokens Carbon + layout compartido + fuentes + configuración ES/EN | `npm run dev` muestra página en blanco con tipografía y colores de la app |
| **2. Hero** | Nav + hero + terminal animada con typing effect | Cursor parpadeante, comandos se escriben solos, responsive |
| **3. Contenido** | Features, Screenshots, Native Edge, Download (detección OS), FAQ, Footer | Página completa en ES y EN, Lighthouse ≥ 95 |
| **4. i18n + SEO** | `/en/`, metas/OG, sitemap, `_headers`, imágenes optimizadas | Ambos idiomas OK, OG preview correcto |
| **5. Deploy** | Conexión a Cloudflare Pages + preview en `weft-term.pages.dev` | Deploy al cambiar `web/` en `main` y validación de §12 |
| **6. (Después)** | Dominio propio, theme-switcher opcional, blog/changelog si hace falta | — |

## 11. Lo que NO se hace en v1 (YAGNI)

- Sin modo claro, sin blog, sin docs en la web (los docs viven en el repo), sin analytics de pago, sin backend, sin framework JS de componentes.

## 12. Lista de comprobación antes de publicar

- [ ] Probar `/`, `/en/` y una URL inexistente (HTTP 404) en la preview. Revisar teclado, zoom al 200 %, móvil desde 320 px, escritorio, JS desactivado y movimiento reducido.
- [ ] Comprobar que cada enlace de descarga corresponde al archivo de la etiqueta indicada y que los comandos usan el mismo nombre. Revisar enlaces a la guía, licencia y repositorio.
- [ ] Ejecutar Lighthouse móvil en ambas rutas sobre el build de producción. Exigir ≥95 por categoría y menos de 50 KB de JS transferido por página. El 100 es aspiracional.
- [ ] Tras desplegar, validar canonical, alternates, imagen social, sitemap, caché e indexación en producción. Repetir al cambiar de dominio y redirigir el anterior conservando las rutas.
- [ ] Si se rompe la navegación o una descarga, restaurar el último despliegue válido de Pages y corregir el cambio en Git antes de volver a publicar.
- [ ] Revisar a mano la naturalidad de ES y EN. Comprobar automáticamente que las traducciones y los metadatos publicados no contienen guiones largos ni semirrayas.
- [ ] Probar un cambio temporal de acento, idioma predeterminado y visibilidad de una sección. Verificar que se actualizan estilos, rutas, navegación y metadatos sin modificar componentes.
- [ ] Revisar iconos, contraste, foco y alineación en móvil y escritorio. Probar el aislamiento de los controles en componentes repetidos.
