# Web de Weft

Landing estática en Astro 5 y Tailwind CSS 4. Requiere Node `22.23.0`, fijado en `.nvmrc`.

```sh
npm ci
npm run dev
npm run check
npm run build
npm test
npm run test:dist
```

## Releases

Los botones se generan desde `src/data/release.json`. Al publicar una versión estable, compara cada `file` y `SHA256SUMS` con los archivos reales de GitHub Releases. No añadas paquetes comprimidos de pruebas `native-*`. Con `tag` vacío y `packages` vacío, la web solo enlaza al catálogo de versiones.

El historial de versiones se genera desde `src/data/releases.json`. Después de publicar y actualizar `release.json`, ejecuta `npm run sync:releases` desde `web/` con GitHub CLI autenticado. Incluye el JSON actualizado en el mismo commit. El comando lee todas las páginas de GitHub Releases y verifica los nombres de los paquetes actuales antes de escribir. El sitio estático solo muestra versiones anteriores a la estable. Los binarios siguen alojados en GitHub.

## Cloudflare Pages

- Root directory: `web`
- Build command: `npm run build`
- Output directory: `dist`
- Producción: `main`
- El proyecto `weft-term` compila desde `web` al actualizar `main`.
- Previews automáticas desactivadas. Solo se despliega `main`.

Pages lee `.nvmrc`. El build añade `X-Robots-Tag: noindex` cuando `CF_PAGES_BRANCH` existe y no es `main`. La cabecera no se incluye en producción.

El dominio inicial está centralizado en `src/config/site.ts` y `public/robots.txt`. Al cambiarlo, actualiza ambos y vuelve a comprobar canonical, alternates, Open Graph y sitemap.

El dominio oficial es `https://www.weft.qd.je`. DigitalPlat gestiona el CNAME de `www` hacia `weft-term.pages.dev.` y la redirección HTTPS del dominio raíz. Mantén desmarcada la opción de incluir `www` en la redirección para evitar un bucle. Conserva la ruta y los parámetros de consulta.
