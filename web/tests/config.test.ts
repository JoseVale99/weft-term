import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { localeFromPath, localePath, navigation, site, validateSiteConfig, type SiteConfig } from '../src/config/site.ts';
import { getDictionary, validateDictionaries } from '../src/i18n/index.ts';

test('default locale controls both routes without component changes', () => {
  const swapped: SiteConfig = { ...site, defaultLocale: 'en' };
  assert.equal(localePath('es', site), '/');
  assert.equal(localePath('en', site), '/en/');
  assert.equal(localePath('en', swapped), '/');
  assert.equal(localePath('es', swapped), '/es/');
});

test('hidden sections disappear from navigation and duplicate ids fail', () => {
  const hidden: SiteConfig = {
    ...site,
    sections: site.sections.map((section) => section.id === 'features' ? { ...section, visible: false } : section),
  };
  assert.equal(navigation(hidden).some(({ id }) => id === 'features'), false);
  assert.throws(() => validateSiteConfig({ ...site, sections: [...site.sections, site.sections[0]] }), /Duplicate/);
});

test('translation dictionaries have matching keys and no long dashes', () => {
  assert.doesNotThrow(validateDictionaries);
});

test('components use the central palette instead of local hex colors', async () => {
  async function filesIn(directory: string): Promise<string[]> {
    const entries = await readdir(directory, { withFileTypes: true });
    const files = await Promise.all(entries.map((entry) => {
      const path = join(directory, entry.name);
      return entry.isDirectory() ? filesIn(path) : [path];
    }));
    return files.flat();
  }
  const roots = [new URL('../src/components/', import.meta.url), new URL('../src/layouts/', import.meta.url)];
  for (const root of roots) {
    for (const file of await filesIn(fileURLToPath(root))) {
      const source = await readFile(file, 'utf8');
      assert.doesNotMatch(source, /#[0-9a-fA-F]{3,8}\b/, file);
    }
  }
});

test('missing pages follow the language prefix and offer the matching home page', () => {
  for (const path of ['/en/sss', '/en', '/en/a/b']) {
    const locale = localeFromPath(path);
    assert.equal(locale, 'en');
    assert.equal(localePath(locale), '/en/');
    assert.equal(getDictionary(locale).notFound.home, 'Go to the English home page');
  }
  for (const path of ['/english', '/sss', '/foo/en/']) assert.equal(localeFromPath(path), 'es');
});
