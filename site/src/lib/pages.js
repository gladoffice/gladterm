import { guides } from './guides';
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
      'Customize your terminal on Linux, macOS and Windows with Lua, themes and fonts. Keep shells running across windows and switch between Terminal and Chat for Claude Code and Codex.',
    ),
    href: homePath(locale),
  };
});
export const home = homes[0];
export const pages = [...homes, ...guides];
export const shareId = (page) => (page.href === '/' ? 'gladterm' : page.href.slice(1, -1));
