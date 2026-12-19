import { execFileSync } from 'node:child_process';
import { defaultLocale } from './languages';

// Catalog columns are French, Spanish, Simplified Chinese, Japanese and Korean.
// Convert values together so English keys, examples and markup never enter OpenCC.
const catalogs = import.meta.glob('../i18n/*.json', { eager: true, import: 'default' });
const rows = new Map();
const columns = ['fr', 'es', 'zh', 'ja', 'ko'];
const tokens = (s) => (s.match(/\{\w+\}/g) ?? []).sort().join();
for (const catalog of Object.values(catalogs)) {
  for (const [source, translations] of Object.entries(catalog)) {
    if (
      translations.length !== columns.length ||
      translations.some((text) => !text.trim() || tokens(text) !== tokens(source))
    )
      throw new Error('Check translations and placeholders for ' + source);
    if (rows.has(source) && rows.get(source).some((text, i) => text !== translations[i]))
      throw new Error('Conflicting translations for ' + source);
    rows.set(source, translations);
  }
}
// Use the Taiwan software term for “customize” before OpenCC converts the text.
const simplified = Array.from(rows.values(), (row) =>
  row[columns.indexOf('zh')].replaceAll('定制', '自订'),
);
const traditional = JSON.parse(
  execFileSync('opencc', ['-c', 's2twp.json'], {
    input: JSON.stringify(simplified),
    encoding: 'utf8',
  }),
);
columns.push('zh-Hant');
let index = 0;
for (const [key, row] of rows) rows.set(key, [...row, traditional[index++]]);

export function translator(locale = defaultLocale) {
  const column = columns.indexOf(locale);
  return (source) => {
    if (locale === defaultLocale) return source;
    const text = rows.get(source)?.[column];
    if (!text) throw new Error('Missing ' + locale + ' translation for ' + source);
    return text;
  };
}
