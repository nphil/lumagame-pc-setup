// Loaded in <head> so the saved palette is on the page before its first paint. The one place a look is applied.
(() => {
  const light = matchMedia('(prefers-color-scheme: light)');
  const apply = () => {
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem('lumagame.look')) || {}; } catch { /* unreadable: follow the device */ }
    const scheme = saved.mode === 'light' || saved.mode === 'dark' ? saved.mode : light.matches ? 'light' : 'dark';
    const root = document.documentElement;
    root.dataset.scheme = scheme;
    root.dataset.theme = saved[scheme] || `lucent-${scheme}`;
    // The browser's own bar follows the palette once the stylesheet is there.
    const canvas = getComputedStyle(root).getPropertyValue('--pal-canvas').trim();
    if (canvas) document.querySelector('meta[name="theme-color"]').content = canvas;
  };
  light.addEventListener('change', apply);
  window.applyLook = apply;
  apply();
})();
