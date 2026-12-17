import en from './en.json';
import es from './es.json';

export const locales = ['en', 'es'] as const;
export type Lang = (typeof locales)[number];
export const defaultLang: Lang = 'en';

const dicts: Record<Lang, unknown> = { en, es };
const REPO = 'https://github.com/SimioDev/monkeyshell';

function walk(lang: Lang, path: string): unknown {
  let cur: unknown = dicts[lang];
  for (const part of path.split('.')) {
    if (cur == null || typeof cur !== 'object' || !(part in (cur as object))) {
      throw new Error(`i18n: missing key "${path}" for locale "${lang}"`);
    }
    cur = (cur as Record<string, unknown>)[part];
  }
  return cur;
}

export function useT(lang: Lang) {
  const raw = <T = unknown>(path: string) => walk(lang, path) as T;
  const t = (path: string, vars: Record<string, string> = {}) => {
    const v = walk(lang, path);
    if (typeof v !== 'string') throw new Error(`i18n: "${path}" is not a string`);
    return Object.entries({ repo: REPO, ...vars }).reduce((s, [k, x]) => s.replaceAll(`{${k}}`, x), v);
  };
  const html = (v: string) => v.replaceAll('{repo}', REPO);
  return { t, raw, html };
}

export function localePath(lang: Lang, base: string) {
  return `${base}${lang === defaultLang ? '' : '/' + lang}/`;
}

export const htmlLang: Record<Lang, string> = { en: 'en', es: 'es' };
export const ogLocale: Record<Lang, string> = { en: 'en_US', es: 'es_ES' };

import docsEn from './docs/en.json';
import docsEs from './docs/es.json';

const docsDicts: Record<Lang, unknown> = { en: docsEn, es: docsEs };

export function useDocs(lang: Lang) {
  const dict = docsDicts[lang] as Record<string, any>;
  const pick = <T = any>(path: string): T => {
    let cur: any = dict;
    for (const part of path.split('.')) {
      if (cur == null || typeof cur !== 'object' || !(part in cur)) {
        throw new Error(`i18n(docs): missing key "${path}" for locale "${lang}"`);
      }
      cur = cur[part];
    }
    return cur as T;
  };
  const t = (path: string, vars: Record<string, string> = {}) => {
    const v = pick<string>(path);
    return Object.entries(vars).reduce((s, [k, x]) => s.replaceAll(`{${k}}`, x), v);
  };
  return { t, pick };
}
