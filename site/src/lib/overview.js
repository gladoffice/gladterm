import { home } from './pages';
import { release, repo, version } from './links';
import { translator } from './locales';

export function overview(site, page = home) {
  const t = translator(page.locale);
  return `# GladTerm

> ${page.description}

${t('GladTerm is a terminal emulator built with Rust and GPUI. It is made for Linux first, with early previews for macOS and Windows. A background service keeps sessions alive when you close a window. Stopping the service ends those sessions.')}

${t('The current release is v{version}. It has packages for Linux on x64 and ARM64, macOS 11 or later and Windows 11 on x64 and ARM64. Choose one package from the release page. Install agent CLIs separately. Claude Code, Codex, OpenCode and, on Linux, Antigravity can use the same running session in Terminal and Chat. An ACP launch can open a separate session.').replace('{version}', version)}

## ${t('Project')}

- [${t('Homepage')}](${new URL(page.href, site)})
- [${t('Download')}](${release})
- [${t('Source code')}](${repo})
- [${t('Apache 2.0 license')}](${repo}/blob/main/LICENSE)
`;
}
