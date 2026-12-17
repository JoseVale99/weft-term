import { defaultLocale, type Locale } from '../config/site.ts';
import en from './en.json' with { type: 'json' };
import es from './es.json' with { type: 'json' };

export type Messages = typeof es;
const dictionaries: Record<Locale, Messages> = { es, en };

function compareKeys(reference: unknown, candidate: unknown, path: string): void {
  if (typeof reference === 'string' || Array.isArray(reference)) {
    if (typeof candidate !== typeof reference || Array.isArray(reference) !== Array.isArray(candidate)) {
      throw new Error(`Translation type mismatch: ${path}`);
    }
    if (Array.isArray(reference) && Array.isArray(candidate)) {
      if (reference.length !== candidate.length) throw new Error(`Translation length mismatch: ${path}`);
      reference.forEach((item, index) => compareKeys(item, candidate[index], `${path}.${index}`));
    }
    return;
  }
  if (typeof reference === 'object' && reference !== null && typeof candidate === 'object' && candidate !== null) {
    const expected = Object.keys(reference).sort();
    const actual = Object.keys(candidate).sort();
    if (expected.join('\0') !== actual.join('\0')) throw new Error(`Translation keys mismatch: ${path}`);
    for (const key of expected) {
      compareKeys(
        (reference as Record<string, unknown>)[key],
        (candidate as Record<string, unknown>)[key],
        path ? `${path}.${key}` : key,
      );
    }
    return;
  }
  throw new Error(`Translation value mismatch: ${path}`);
}

function checkPublishedText(value: unknown, path = ''): void {
  if (typeof value === 'string') {
    if (/[\u2013\u2014]/u.test(value)) throw new Error(`Long dash in published text: ${path}`);
    if (!value.trim()) throw new Error(`Empty published text: ${path}`);
    return;
  }
  if (Array.isArray(value)) {
    value.forEach((item, index) => checkPublishedText(item, `${path}.${index}`));
    return;
  }
  if (typeof value === 'object' && value !== null) {
    for (const [key, item] of Object.entries(value)) checkPublishedText(item, `${path}.${key}`);
  }
}

export function validateDictionaries(): void {
  compareKeys(dictionaries[defaultLocale], dictionaries[defaultLocale === 'es' ? 'en' : 'es'], '');
  for (const locale of Object.keys(dictionaries)) checkPublishedText(dictionaries[locale as Locale], locale);
}

export function getDictionary(locale: Locale): Messages {
  return dictionaries[locale];
}

validateDictionaries();
