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

## Cloudflare Pages

- Root directory: `web`
- Build command: `npm run build`
- Output directory: `dist`
- Producción: `main`
- Rutas observadas: `web/**`
- Previews: activadas para pull requests

Pages lee `.nvmrc`. El build añade `X-Robots-Tag: noindex` cuando `CF_PAGES_BRANCH` existe y no es `main`. La cabecera no se incluye en producción.

El dominio inicial está centralizado en `src/config/site.ts` y `public/robots.txt`. Al cambiarlo, actualiza ambos y vuelve a comprobar canonical, alternates, Open Graph y sitemap.
