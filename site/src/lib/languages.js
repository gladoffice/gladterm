export const defaultLocale = 'en';
export const languages = {
  en: 'English',
  fr: 'Français',
  es: 'Español',
  zh: '简体中文',
  'zh-Hant': '繁體中文',
  ja: '日本語',
  ko: '한국어',
};
// Chinese and Japanese have no space between sentences or lines.
export const space = (code) => (/^(zh|ja)/.test(code) ? '' : ' ');
export const homePath = (code) => (code === defaultLocale ? '/' : '/' + code + '/');
