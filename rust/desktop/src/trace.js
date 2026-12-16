// With WE1SSCONNECT_TRACE set, the page reports its errors and what it drew to the program's log.
(() => {
  const tell = (text) => window.__TAURI_INTERNALS__.invoke('trace', { text: String(text).slice(0, 2000) }).catch(() => undefined);
  addEventListener('error', (e) => tell(`error: ${e.message ?? ''} ${e.target?.src ?? e.target?.href ?? ''} ${e.error?.stack ?? ''}`), true);
  addEventListener('unhandledrejection', (e) => tell(`rejection: ${e.reason?.stack ?? JSON.stringify(e.reason)}`));
  addEventListener('securitypolicyviolation', (e) => tell(`csp: ${e.violatedDirective} ${e.blockedURI}`));
  for (const level of ['error', 'warn']) {
    const original = console[level];
    console[level] = (...args) => {
      tell(`console.${level}: ${args.map((a) => a?.stack ?? a).join(' ')}`);
      original.apply(console, args);
    };
  }
  setTimeout(() => {
    const fonts = [...document.fonts].map((f) => `${f.family}:${f.status}`).join(',');
    const root = document.getElementById('root');
    const drawn = [...document.querySelectorAll('#root *')].filter((e) => e.childElementCount === 0 && e.textContent);
    const icons = drawn.filter((e) => /ionicons/i.test(getComputedStyle(e).fontFamily)).length;
    tell(`drawn: ${location.href} ${document.readyState} root=${root?.innerHTML.length} text=${root?.innerText.length} icons=${icons} fonts=${fonts}`);
  }, 5000);
})();
