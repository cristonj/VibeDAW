// The portal builder embeds the same catalog used by the desktop and companion.
(() => {
  const translations = /* VIBE_CATALOG */ {};
  const select = document.querySelector('#language');
  const key = 'vibeLanguage';
  try { select.value = localStorage.getItem(key) || 'system'; } catch {}
  if (!select.value) select.value = 'system';

  function language() {
    if (select.value !== 'system') return select.value;
    for (const locale of navigator.languages || [navigator.language]) {
      const tag = locale.toLowerCase().replaceAll('_', '-');
      const base = tag.split('-')[0];
      if (base === 'en' || base === 'es') return base;
      if (base === 'zh' && !/-(hant|tw|hk|mo)\b/.test(tag)) return 'zh-Hans';
    }
    return 'en';
  }

  // Only translate authored text on the landing page. Leave SVGs, terminal
  // examples, project names, the legal footer and download URLs intact.
  const nodes = new Map();
  for (const element of document.querySelectorAll(
    '.hero h1, .download .primary, .choose, h2, h2 .ink, .phone p, .phone .notice span, .remote-link, .community > p'
  )) {
    for (const node of element.childNodes) {
      if (node.nodeType === Node.TEXT_NODE && Object.hasOwn(translations, node.data.trim()))
        nodes.set(node, node.data);
    }
  }
  const download = document.querySelector('.download .primary');
  const toggle = document.querySelector('#formats summary');
  function render() {
    const tag = language();
    document.documentElement.lang = tag;
    const t = (source) => translations[source]?.[tag] || source;
    for (const [node, source] of nodes)
      node.data = source.replace(source.trim(), t(source.trim()));
    select.setAttribute('aria-label', t('Language'));
    select.options[0].text = t('System');
    if (download) {
      download.setAttribute('aria-label', download.textContent.trim() + ', ' + download.title);
      toggle.setAttribute('aria-label', t('Other downloads'));
    }
  }
  select.addEventListener('change', () => {
    try { localStorage.setItem(key, select.value); } catch {}
    render();
  });
  window.addEventListener('languagechange', render);
  render();
})();
