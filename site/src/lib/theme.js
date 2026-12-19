// Choose the page colors before the browser paints the header.
const preference = window.matchMedia('(prefers-color-scheme: dark)');
function siteTheme() {
  let saved;
  try {
    saved = localStorage.getItem('gladterm-theme');
  } catch {
    // Browser storage may be disabled.
  }
  document.documentElement.dataset.theme = saved || (preference.matches ? 'dark' : 'light');
}
siteTheme();

document.addEventListener('DOMContentLoaded', () => {
  const themeButton = document.getElementById('theme');
  function labelTheme() {
    const dark = document.documentElement.dataset.theme === 'dark';
    themeButton.title = dark ? themeButton.dataset.light : themeButton.dataset.dark;
    themeButton.setAttribute('aria-label', themeButton.title);
  }
  labelTheme();
  themeButton.onclick = () => {
    const root = document.documentElement;
    root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
    labelTheme();
    try {
      localStorage.setItem('gladterm-theme', root.dataset.theme);
    } catch {
      // The current page still works without storage.
    }
  };
  function syncTheme() {
    siteTheme();
    labelTheme();
  }
  preference.addEventListener('change', syncTheme);
  window.addEventListener('storage', (event) => {
    if (event.key === 'gladterm-theme') syncTheme();
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) syncTheme();
  });
});
