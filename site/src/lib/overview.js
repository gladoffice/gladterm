import { home } from './pages';
import { release, repo, version } from './links';
import { translator } from './locales';

export function overview(site, page = home) {
  const t = translator(page.locale);
  return `# GladTerm

> ${page.description}

${t('GladTerm is a Linux terminal emulator built with Rust and GPUI. A background service keeps sessions alive when you close a window. Stopping the service ends those sessions.')}

${t('The current Linux x64 / ARM64 preview is v{version}. Choose one package from the release page. Install agent CLIs separately. Claude Code and Codex can use the same running session in Terminal and Chat. An ACP launch can open a separate session.').replace('{version}', version)}

## ${t('Project')}

- [${t('Homepage')}](${new URL(page.href, site)})
- [${t('Download the Linux preview')}](${release})
- [${t('Source code')}](${repo})
- [${t('Apache 2.0 license')}](${repo}/blob/main/LICENSE)
`;
}
