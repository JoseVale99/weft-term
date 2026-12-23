export const locales = ['es', 'en'] as const;
export type Locale = (typeof locales)[number];

export const sectionIds = ['hero', 'features', 'screenshots', 'native', 'benchmark', 'download', 'versions', 'contributors', 'faq'] as const;
export type SectionId = (typeof sectionIds)[number];

export interface SiteConfig {
  url: string;
  repository: string;
  releases: string;
  docs: string;
  userGuide: string;
  license: string;
  microsoftStore: string;
  defaultLocale: Locale;
  sections: readonly { id: SectionId; visible: boolean; navigation: boolean }[];
}

export const site: SiteConfig = {
  url: 'https://www.weft.qd.je',
  repository: 'https://github.com/JoseVale99/weft-term',
  releases: 'https://github.com/JoseVale99/weft-term/releases',
  docs: 'https://github.com/JoseVale99/weft-term/tree/main/docs',
  userGuide: 'https://github.com/JoseVale99/weft-term/blob/main/docs/USER_GUIDE.md',
  license: 'https://github.com/JoseVale99/weft-term/blob/main/LICENSE',
  microsoftStore: 'https://apps.microsoft.com/detail/9NKB5VVPQQQ0',
  defaultLocale: 'es',
  sections: [
    { id: 'hero', visible: true, navigation: false },
    { id: 'features', visible: true, navigation: true },
    { id: 'screenshots', visible: true, navigation: true },
    { id: 'native', visible: true, navigation: false },
    { id: 'benchmark', visible: true, navigation: true },
    { id: 'download', visible: true, navigation: true },
    { id: 'versions', visible: true, navigation: false },
    { id: 'contributors', visible: true, navigation: false },
    { id: 'faq', visible: true, navigation: false },
  ],
};

export const defaultLocale = site.defaultLocale;
export const openGraphLocales: Record<Locale, string> = { es: 'es_ES', en: 'en_US' };

export function validateSiteConfig(config: SiteConfig = site): void {
  if (!locales.includes(config.defaultLocale)) {
    throw new Error(`Unknown default locale: ${config.defaultLocale}`);
  }
  const ids = config.sections.map(({ id }) => id);
  if (new Set(ids).size !== ids.length) throw new Error('Duplicate section id');
  if (!ids.includes('hero') || !config.sections.find(({ id }) => id === 'hero')?.visible) {
    throw new Error('The hero section must exist and be visible');
  }
  if (!URL.canParse(config.url)) throw new Error(`Invalid site URL: ${config.url}`);
}

export function localePath(locale: Locale, config: SiteConfig = site): string {
  return locale === config.defaultLocale ? '/' : `/${locale}/`;
}

export function localeFromPath(path: string): Locale {
  return locales.find((locale) => localePath(locale) === `/${path.split('/')[1]}/`) ?? defaultLocale;
}

export function otherLocale(locale: Locale): Locale {
  return locales.find((candidate) => candidate !== locale) ?? locale;
}

export function sectionHref(locale: Locale, id: SectionId): string {
  return id === 'hero' ? localePath(locale) : `${localePath(locale)}${id}/`;
}

export function navigation(config: SiteConfig = site) {
  return config.sections.filter(({ visible, navigation }) => visible && navigation);
}

export function isVisible(id: SectionId): boolean {
  return site.sections.find((section) => section.id === id)?.visible ?? false;
}

validateSiteConfig();
