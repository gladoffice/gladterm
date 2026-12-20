// Pick a link from the published table. Detection stays in the browser.
async function linuxArchitecture() {
  const hints = navigator.userAgentData;
  const ua = navigator.userAgent;
  if (hints?.mobile || /Android|CrOS|Mobile|iPhone|iPad/i.test(ua)) return;
  if (hints?.platform && hints.platform !== 'Linux') return;
  if (hints?.platform === 'Linux' && hints.getHighEntropyValues) {
    try {
      const { architecture, bitness } = await hints.getHighEntropyValues(['architecture', 'bitness']);
      if (bitness !== '64') return;
      if (architecture === 'x86') return 'x64';
      if (architecture === 'arm') return 'ARM64';
      return;
    } catch {
      return;
    }
  }
  // Without client hints, require an explicit Linux CPU token.
  const platform = navigator.platform || '';
  if (platform && !/^Linux\b/i.test(platform)) return;
  const match = /\bLinux (x86_64|amd64|aarch64|arm64)\b/i.exec(platform || ua);
  if (!match) return;
  return /arm|aarch/i.test(match[1]) ? 'ARM64' : 'x64';
}

linuxArchitecture().then((arch) => {
  if (!arch) return;
  const cells = document.querySelectorAll(`[data-system="Linux"] [data-arch="${arch}"]`);
  const link = Array.from(cells).find((cell) => cell.querySelector('a'))?.querySelector('a');
  if (!link) return;
  for (const cell of cells) cell.classList.add('matched');
  const direct = document.querySelector('#direct-download');
  direct.href = link.href;
  direct.querySelector('span').textContent = link.getAttribute('aria-label');
  direct.hidden = false;
  document.querySelector('#all-downloads').classList.add('plain');
});
