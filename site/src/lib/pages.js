import { guides, translations } from './guides';
import { languages, homePath, space } from './languages';
import { translator } from './locales';

export const homes = Object.keys(languages).map((locale) => {
  const t = translator(locale);
  const headline = [t('Customizable terminal'), t('for the AI era')];
  return {
    locale,
    headline,
    title: 'GladTerm · ' + headline.join(space(locale)),
    description: t(
      'GladTerm is a GPU-accelerated, Lua-scriptable terminal for Linux, macOS and Windows with a full-fledged file explorer and editor. Built for shells and AI agents.',
    ),
    href: homePath(locale),
  };
});
export const home = homes[0];
// Pages with a text of their own. A guide without a translation points to the English page.
export const pages = [...homes, ...guides, ...translations];
// Translated guides share the image of the English guide.
export const shared = [...homes, ...guides];
export const shareId = ({ english, href }) =>
  href === '/' ? 'gladterm' : (english?.href ?? href).slice(1, -1);
