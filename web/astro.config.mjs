import { appendFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';
import tailwindcss from '@tailwindcss/vite';
import { defaultLocale, localePath, locales, site } from './src/config/site.ts';

export default defineConfig({
  site: site.url,
  output: 'static',
  trailingSlash: 'always',
  i18n: {
    defaultLocale,
    locales: [...locales],
    routing: { prefixDefaultLocale: false },
  },
  integrations: [
    sitemap({ filter: (page) => locales.some(locale => new URL(page).pathname === localePath(locale)) }),
    {
      name: 'weft-pages-preview-headers',
      hooks: {
        'astro:build:done': async ({ dir }) => {
          const branch = process.env.CF_PAGES_BRANCH;
          if (branch && branch !== 'main') {
            await appendFile(
              fileURLToPath(new URL('_headers', dir)),
              '\n/*\n  X-Robots-Tag: noindex\n',
            );
          }
        },
      },
    },
  ],
  vite: {
    plugins: [tailwindcss()],
  },
});
