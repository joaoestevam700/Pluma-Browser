// Modo leitura do Pluma: tira o texto principal da página e o mostra limpo, por cima dela.
//
// Roda quando a pessoa aperta o botão (ou F9), nunca sozinho. Chamar de novo fecha.
// Segurança: nada da página é copiado como HTML. O texto é refeito peça por peça, só com as
// marcas da lista abaixo (parágrafos, títulos, listas, tabelas, imagens e links http/https),
// então scripts, atributos de evento e estilos do site não chegam à tela de leitura.
(function () {
  'use strict';
  var HOST_ID = 'pluma-reader-host';
  var existing = document.getElementById(HOST_ID);
  if (existing) {
    if (typeof existing.__plumaClose === 'function') existing.__plumaClose();
    else existing.remove();
    return;
  }

  var MAX_NODES = 20000;
  var MAX_TEXT = 600000;
  var MIN_ARTICLE = 200;

  // ---------- achar o texto principal ----------
  function textOf(node) { return (node.textContent || '').replace(/\s+/g, ' ').trim(); }
  function linkText(node) {
    var total = 0, links = node.querySelectorAll('a');
    for (var i = 0; i < links.length && i < 200; i++) total += textOf(links[i]).length;
    return total;
  }

  function findRoot() {
    var scores = new Map();
    var add = function (el, amount) { if (el && el !== document.body && el !== document.documentElement) scores.set(el, (scores.get(el) || 0) + amount); };
    var paragraphs = document.querySelectorAll('p');
    for (var i = 0; i < paragraphs.length && i < 3000; i++) {
      var p = paragraphs[i];
      var length = textOf(p).length;
      if (length < 40) continue;
      var value = Math.max(0, length - linkText(p) * 2);
      add(p.parentElement, value);
      if (p.parentElement) add(p.parentElement.parentElement, value / 2);
    }
    var best = null, bestScore = 0;
    scores.forEach(function (score, el) { if (score > bestScore) { best = el; bestScore = score; } });
    // um <article> com quase tanto texto quanto o melhor candidato é o que o site quis dizer
    var articles = document.querySelectorAll('article'), article = null, articleScore = 0;
    for (var a = 0; a < articles.length && a < 50; a++) {
      var inner = 0, ps = articles[a].querySelectorAll('p');
      for (var j = 0; j < ps.length && j < 1000; j++) { var l = textOf(ps[j]).length; if (l >= 40) inner += l; }
      if (inner > articleScore) { article = articles[a]; articleScore = inner; }
    }
    if (article && articleScore >= MIN_ARTICLE && articleScore >= bestScore * 0.6) { best = article; bestScore = Math.max(bestScore, articleScore); }
    return bestScore >= MIN_ARTICLE ? best : null;
  }

  // ---------- refazer o texto só com marcas conhecidas ----------
  var SKIP = /^(script|style|noscript|iframe|frame|form|nav|aside|footer|button|input|select|textarea|svg|canvas|video|audio|object|embed|template|dialog|link|meta|map|head)$/;
  var JUNK = /(^|[\s_-])(comments?|share|sharing|social|related|newsletter|promo|advert|ads?|sponsor|cookie|subscribe|popup|modal|breadcrumbs?|toolbar|sidebar|widget)([\s_-]|$)/i;
  var KEEP = { p: 1, blockquote: 1, pre: 1, ul: 1, ol: 1, li: 1, strong: 1, b: 1, em: 1, i: 1, code: 1, sup: 1, sub: 1, figure: 1, figcaption: 1, table: 1, thead: 1, tbody: 1, tfoot: 1, tr: 1, th: 1, td: 1, caption: 1, dl: 1, dt: 1, dd: 1, mark: 1, small: 1, u: 1, s: 1, del: 1, ins: 1, kbd: 1, q: 1, cite: 1, abbr: 1 };
  var HEADING = { h1: 'h2', h2: 'h2', h3: 'h3', h4: 'h4', h5: 'h4', h6: 'h4' };
  var nodes = 0, textLength = 0;

  function safeUrl(value) {
    try {
      var url = new URL(value, document.baseURI);
      return /^https?:$/.test(url.protocol) ? url.href : '';
    } catch (e) { return ''; }
  }
  function hidden(el) {
    if (el.hidden) return true;
    try { var cs = getComputedStyle(el); return cs.display === 'none' || cs.visibility === 'hidden'; } catch (e) { return false; }
  }

  function convert(parent, target, root) {
    for (var child = parent.firstChild; child; child = child.nextSibling) {
      if (nodes > MAX_NODES || textLength > MAX_TEXT) return;
      if (child.nodeType === 3) {
        var text = child.nodeValue;
        if (!text || !/\S/.test(text)) { if (text && target.lastChild) { target.appendChild(document.createTextNode(' ')); } continue; }
        textLength += text.length; nodes++;
        target.appendChild(document.createTextNode(text));
        continue;
      }
      if (child.nodeType !== 1) continue;
      var tag = child.tagName.toLowerCase();
      if (SKIP.test(tag)) continue;
      if (child !== root && (hidden(child) || JUNK.test((child.getAttribute('class') || '') + ' ' + (child.id || '')))) continue;
      var element;
      if (HEADING[tag]) {
        element = document.createElement(HEADING[tag]);
      } else if (tag === 'br') {
        target.appendChild(document.createElement('br')); nodes++; continue;
      } else if (tag === 'hr') {
        target.appendChild(document.createElement('hr')); nodes++; continue;
      } else if (tag === 'a') {
        var href = safeUrl(child.getAttribute('href') || '');
        if (!href || href.split('#')[0] === location.href.split('#')[0] && (child.getAttribute('href') || '').charAt(0) === '#') { convert(child, target, root); continue; }
        element = document.createElement('a');
        element.setAttribute('href', href);
        element.setAttribute('rel', 'noopener noreferrer');
      } else if (tag === 'img' || tag === 'picture') {
        var img = tag === 'img' ? child : child.querySelector('img');
        if (!img) continue;
        var source = safeUrl(img.currentSrc || img.getAttribute('data-src') || img.getAttribute('src') || '');
        // tamanho de verdade da imagem; sem ele (ainda não carregou) vale o declarado na página
        var w = img.naturalWidth || parseInt(img.getAttribute('width') || '0', 10) || 0;
        var h = img.naturalHeight || parseInt(img.getAttribute('height') || '0', 10) || 0;
        if (!source || (w && w < 80) || (h && h < 60)) continue;
        var copy = document.createElement('img');
        copy.setAttribute('src', source);
        copy.setAttribute('alt', (img.getAttribute('alt') || '').slice(0, 300));
        copy.setAttribute('loading', 'lazy');
        copy.setAttribute('referrerpolicy', 'no-referrer');
        target.appendChild(copy); nodes++;
        continue;
      } else if (KEEP[tag]) {
        element = document.createElement(tag);
      } else {
        // div, section, span, article, main...: só passa o conteúdo adiante
        convert(child, target, root);
        continue;
      }
      nodes++;
      convert(child, element, root);
      if (element.tagName === 'A' || textOf(element) || element.querySelector('img')) target.appendChild(element);
    }
  }

  // ---------- a tela de leitura ----------
  var root = findRoot();
  var host = document.createElement('div');
  host.id = HOST_ID;
  var shadow = host.attachShadow({ mode: 'open' });

  var CSS = [
    ':host{all:initial}',
    '*{box-sizing:border-box}',
    '.wrap{position:fixed;inset:0;overflow:auto;background:var(--bg);color:var(--fg);font:var(--size,20px)/1.7 Georgia,"Times New Roman",serif;-webkit-text-size-adjust:none}',
    '.wrap.claro{--bg:#fbfaf7;--fg:#222;--soft:#666;--link:#0b6b64;--line:#ddd}',
    '.wrap.sepia{--bg:#f4ecd8;--fg:#3b3020;--soft:#7a6a4f;--link:#7a4a12;--line:#d8c9a6}',
    '.wrap.escuro{--bg:#16181b;--fg:#d8d8d4;--soft:#9a9a95;--link:#6fd3c9;--line:#33363a}',
    '.bar{position:sticky;top:0;display:flex;gap:8px;justify-content:flex-end;align-items:center;padding:10px 16px;background:var(--bg);border-bottom:1px solid var(--line);font:14px system-ui,sans-serif}',
    '.bar .grow{flex:1;color:var(--soft)}',
    'button{font:14px system-ui,sans-serif;color:var(--fg);background:transparent;border:1px solid var(--line);border-radius:8px;padding:6px 12px;cursor:pointer}',
    'button:hover,button:focus-visible{border-color:var(--link);outline:none}',
    'article{max-width:42rem;margin:0 auto;padding:40px 24px 120px;overflow-wrap:anywhere}',
    'h1{font-size:1.7em;line-height:1.25;margin:0 0 .3em}',
    '.site{font:14px system-ui,sans-serif;color:var(--soft);margin:0 0 2em}',
    'h2,h3,h4{line-height:1.3;margin:1.6em 0 .5em}',
    'p,ul,ol,pre,figure,table,blockquote,dl{margin:0 0 1.1em}',
    'a{color:var(--link)}',
    'img{max-width:100%;height:auto;display:block;margin:1em auto;border-radius:4px}',
    'figcaption,caption{font:14px system-ui,sans-serif;color:var(--soft);text-align:center}',
    'blockquote{border-left:3px solid var(--line);margin-left:0;padding-left:1em;color:var(--soft)}',
    'pre{overflow:auto;background:rgba(127,127,127,.12);padding:12px;border-radius:6px;font-size:.8em;white-space:pre-wrap}',
    'code,kbd{font-family:Consolas,monospace;font-size:.9em}',
    'table{border-collapse:collapse;display:block;overflow:auto}',
    'th,td{border:1px solid var(--line);padding:4px 8px}',
    'hr{border:0;border-top:1px solid var(--line);margin:2em 0}',
    '.msg{position:fixed;left:50%;top:24px;transform:translateX(-50%);background:#222;color:#fff;font:15px system-ui,sans-serif;padding:12px 18px;border-radius:10px;box-shadow:0 4px 18px rgba(0,0,0,.35);max-width:90vw}',
    '@media print{.bar{display:none}.wrap{position:static;overflow:visible;background:#fff;color:#000}article{max-width:none;padding:0}a{color:#000}}'
  ].join('\n');

  function addStyle(target, css) {
    try {
      var sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
      if ('adoptedStyleSheets' in target) { target.adoptedStyleSheets = target.adoptedStyleSheets.concat([sheet]); return sheet; }
    } catch (e) { /* cai para <style> */ }
    var style = document.createElement('style');
    style.textContent = css;
    (target === document ? document.head || document.documentElement : target).appendChild(style);
    return style;
  }

  var previousOverflow = document.documentElement.style.overflow;
  var bodyWasInert = document.body ? document.body.inert : false;
  var docSheet = null;
  var timer = 0;
  function close() {
    clearTimeout(timer);
    document.removeEventListener('keydown', onKey, true);
    if (docSheet) {
      if (docSheet instanceof CSSStyleSheet) document.adoptedStyleSheets = document.adoptedStyleSheets.filter(function (s) { return s !== docSheet; });
      else docSheet.remove();
    }
    document.documentElement.style.overflow = previousOverflow;
    if (document.body) document.body.inert = bodyWasInert;
    host.remove();
  }
  host.__plumaClose = close;
  function onKey(event) {
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); close(); }
  }

  addStyle(shadow, CSS);
  var wrap = document.createElement('div');
  wrap.className = 'wrap claro';
  wrap.setAttribute('role', 'dialog');
  wrap.setAttribute('aria-label', 'Modo leitura');
  wrap.tabIndex = -1;
  shadow.appendChild(wrap);

  if (!root) {
    var message = document.createElement('div');
    message.className = 'msg';
    message.setAttribute('role', 'status');
    message.textContent = 'Esta página não parece ter um texto para ler.';
    shadow.appendChild(message);
    wrap.style.pointerEvents = 'none';
    wrap.style.background = 'transparent';
    document.documentElement.appendChild(host);
    timer = setTimeout(close, 3500);
    message.onclick = close;
    return;
  }

  var heading = root.querySelector('h1') || document.querySelector('h1');
  var title = (heading && textOf(heading)) || document.title || '';
  var bar = document.createElement('div');
  bar.className = 'bar';
  var grow = document.createElement('span');
  grow.className = 'grow';
  grow.textContent = 'Modo leitura';
  bar.appendChild(grow);
  var size = 20;
  var themes = ['claro', 'sepia', 'escuro'];
  var theme = 0;
  function button(label, action, name) {
    var b = document.createElement('button');
    b.type = 'button';
    b.textContent = label;
    b.setAttribute('aria-label', name || label);
    b.onclick = action;
    bar.appendChild(b);
    return b;
  }
  function resize(delta) { size = Math.max(14, Math.min(36, size + delta)); wrap.style.setProperty('--size', size + 'px'); }
  button('A−', function () { resize(-2); }, 'Letra menor');
  button('A+', function () { resize(2); }, 'Letra maior');
  var themeButton = button('Claro', function () {
    theme = (theme + 1) % themes.length;
    wrap.className = 'wrap ' + themes[theme];
    themeButton.textContent = themes[theme].charAt(0).toUpperCase() + themes[theme].slice(1);
  }, 'Trocar o tema de cores');
  button('Imprimir', function () { window.print(); }, 'Imprimir ou salvar em PDF');
  button('Fechar', close, 'Fechar o modo leitura (Esc)');
  wrap.appendChild(bar);

  var article = document.createElement('article');
  var h1 = document.createElement('h1');
  h1.textContent = title;
  article.appendChild(h1);
  var site = document.createElement('p');
  site.className = 'site';
  site.textContent = location.hostname;
  article.appendChild(site);
  var body = document.createElement('div');
  convert(root, body, root);
  // o título já aparece em cima: tira o igual de dentro do texto
  var first = body.querySelector('h2');
  if (first && textOf(first) === title) first.remove();
  article.appendChild(body);
  wrap.appendChild(article);

  // para imprimir só a leitura: a página some na impressão
  docSheet = addStyle(document, '@media print{body{display:none!important}#' + HOST_ID + '{position:static!important;display:block!important}}');
  document.documentElement.style.overflow = 'hidden';
  if (document.body) document.body.inert = true;
  document.documentElement.appendChild(host);
  document.addEventListener('keydown', onKey, true);
  wrap.addEventListener('keydown', function (event) {
    if (event.key === '+' || event.key === '=') resize(2);
    else if (event.key === '-') resize(-2);
  });
  wrap.focus();
})();
