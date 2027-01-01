// "Bloquear elemento": o usuário clica no que quer esconder (ou segura e arrasta para pegar uma
// área inteira) e o Pluma guarda uma regra. Roda dentro da página, só quando o usuário aperta o botão. Os dois valores da última
// linha (a senha da conversa e se a aba é anônima) são trocados pelo Pluma antes de o
// script ser injetado.
(function (token, priv) {
  'use strict';
  try {
    if (window.__plumaPicker) window.__plumaPicker();
  } catch (e) {}
  var doc = document;
  var root = doc.documentElement;
  if (!root) return;

  // ----- a interface (dentro de uma sombra fechada: o CSS do site não mexe nela) -----
  var host = doc.createElement('pluma-picker');
  host.style.cssText =
    'all:initial!important;position:fixed!important;left:0!important;top:0!important;' +
    'width:100vw!important;height:100vh!important;z-index:2147483647!important;display:block!important';
  var shadow = host.attachShadow({ mode: 'closed' });
  var style = doc.createElement('style');
  style.textContent =
    '.cover{position:fixed;inset:0;cursor:crosshair;background:transparent}' +
    '.box{position:fixed;border:2px solid #e5484d;background:rgba(229,72,77,.2);' +
    'pointer-events:none;box-sizing:border-box;display:none}' +
    '.sel{position:fixed;border:1.5px dashed #e5484d;background:rgba(229,72,77,.12);' +
    'pointer-events:none;box-sizing:border-box;display:none}' +
    '.bar{position:fixed;left:50%;bottom:16px;transform:translateX(-50%);' +
    'box-sizing:border-box;width:min(460px,calc(100vw - 24px));background:#1f2430;color:#fff;' +
    'font:13px/1.4 system-ui,"Segoe UI",sans-serif;padding:10px 12px;border-radius:10px;' +
    'box-shadow:0 6px 24px rgba(0,0,0,.45);display:flex;flex-wrap:wrap;gap:8px;' +
    'align-items:center;justify-content:center;cursor:default}' +
    '.msg{flex:1 1 100%;text-align:center;overflow-wrap:anywhere}' +
    'button{font:inherit;color:#fff;background:#3b4256;border:0;border-radius:6px;' +
    'padding:5px 12px;cursor:pointer}' +
    'button:hover{background:#4b5470}button.go{background:#e5484d}' +
    'button.go:hover{background:#f05a5f}button:disabled{opacity:.4;cursor:default}';
  var cover = doc.createElement('div');
  cover.className = 'cover';
  var box = doc.createElement('div');
  box.className = 'box';
  var sel = doc.createElement('div'); // o retângulo que aparece enquanto se arrasta
  sel.className = 'sel';
  var bar = doc.createElement('div');
  bar.className = 'bar';
  var msg = doc.createElement('div');
  msg.className = 'msg';
  function button(label, title, extra) {
    var b = doc.createElement('button');
    b.type = 'button';
    b.textContent = label;
    b.title = title;
    if (extra) b.className = extra;
    bar.appendChild(b);
    return b;
  }
  bar.appendChild(msg);
  var bigger = button('Maior', 'Escolher o bloco que contém este');
  var smaller = button('Menor', 'Voltar ao anterior ou escolher o que está por baixo');
  var go = button('Bloquear', 'Esconder este elemento neste site', 'go');
  var cancel = button('Cancelar', 'Sair sem bloquear (Esc)');
  shadow.appendChild(style);
  shadow.appendChild(cover);
  shadow.appendChild(box);
  shadow.appendChild(sel);
  shadow.appendChild(bar);

  // ----- escolher o seletor -----
  function ident(s) {
    return /^[A-Za-z_][A-Za-z0-9_-]*$/.test(s) && s.length <= 40;
  }
  // nomes que mudam a cada carregamento ou a cada clique não servem de regra
  function volatile(s) {
    if (/\d{4,}/.test(s)) return true;
    if (/^(active|open|opened|closed|show|shown|hide|hidden|visible|selected|current|focus|focused|hover|loaded|loading|disabled|enabled)$/i.test(s)) return true;
    var changes = 0;
    var cases = 0;
    for (var i = 1; i < s.length; i++) {
      if (/\d/.test(s[i]) !== /\d/.test(s[i - 1])) changes++;
      if (/[a-z]/.test(s[i - 1]) && /[A-Z]/.test(s[i])) cases++;
    }
    if (changes >= 3 || cases >= 5) return true;
    return s.split(/[-_]/).some(gibberish);
  }
  // Palavras que sites usam em nomes de verdade: quem tem uma delas não é "sorteado".
  var WORDS = /(ban|wrap|contain|content|head|foot|side|widget|butt|nav|promo|spons|slot|box|block|frame|play|video|imag|list|item|menu|main|page|text|titl|link|logo|search|form|input|modal|popup|card|grid|row|col|sect|artic|post|comm|soci|shar|top|left|right|bott|inner|outer|hold|area|zone|panel|stage|layout|body|site|app|root|view|hero|thumb|float|sticky|fixed|overlay|adver|sky|leader|rect|mobile|desk|wide|narrow|mid|center|group|tab|bar|bread|crumb|load|more|read|related|trend|news|stor|cover|wall|label|name|date|time|author|tag|categ|filter|sort|drop|down|toggle|switch|check|radio|select|option|field|error|warn|alert|notice|toast|badge|icon|avatar|profile|user|login|sign|cart|shop|price|prod|offer|deal|sale|gallery|slide|carous|scroll|spinner|embed|clear|flex|inline|table|cell|span|font|color|size|small|large|full|half|first|last|next|prev|back|forward|home|about|contact|help|terms|policy|privacy|cookie|consent|anchor|press|script|string|strong|board|bill)/;
  // Nome de uma palavra só, comprido, sem vogais suficientes e sem nenhuma palavra conhecida
  // (como "yfzuum"): quase sempre é gerado por script e muda a cada visita. Errar para este lado
  // só faz o Pluma escolher outro jeito de apontar para o elemento.
  function gibberish(token) {
    if (!/^[A-Za-z]{5,}$/.test(token)) return false;
    var t = token.toLowerCase();
    if (WORDS.test(t)) return false;
    var vowels = (t.match(/[aeiou]/g) || []).length;
    return vowels / t.length <= 0.34 || /[^aeiou]{4,}/.test(t);
  }
  function esc(s) {
    return window.CSS && CSS.escape ? CSS.escape(s) : s.replace(/[^A-Za-z0-9_-]/g, '\\$&');
  }
  function unique(sel, el) {
    try {
      var list = doc.querySelectorAll(sel);
      return list.length === 1 && list[0] === el;
    } catch (e) {
      return false;
    }
  }
  function part(el) {
    var classes = Array.prototype.filter
      .call(el.classList, function (c) {
        return ident(c) && !volatile(c);
      })
      .slice(0, 3);
    return (
      el.localName +
      classes
        .map(function (c) {
          return '.' + esc(c);
        })
        .join('')
    );
  }
  function indexed(el, p) {
    var parent = el.parentElement;
    if (!parent) return p;
    var same = Array.prototype.filter.call(parent.children, function (n) {
      return n.localName === el.localName;
    });
    return same.length > 1 ? p + ':nth-of-type(' + (same.indexOf(el) + 1) + ')' : p;
  }
  function stableId(el) {
    var id = el.id;
    return id && ident(id) && !volatile(id) ? id : '';
  }
  // sem id, classe, atributo nem posição, o seletor valeria para a página inteira do site
  function weak(sel) {
    return !/[.#\[]/.test(sel);
  }
  function rootOf(host) {
    var labels = host.split('.');
    var n = labels.length;
    if (n <= 2) return host;
    var long = labels[n - 1].length === 2 && /^(co|com|org|net|gov|edu|ac|or|ne|go)$/.test(labels[n - 2]);
    return labels.slice(long ? -3 : -2).join('.');
  }
  // Quadro de anúncio de outro site: o endereço de quem o entrega (que não muda) vale mais
  // que a caixa em volta (que costuma ter nome sorteado a cada visita).
  function frameSelector(el) {
    if (el.localName !== 'iframe') return '';
    var url;
    try {
      url = new URL(el.getAttribute('src') || '', doc.baseURI);
    } catch (e) {
      return '';
    }
    if (!/^https?:$/.test(url.protocol)) return '';
    var host = url.hostname.toLowerCase();
    if (!/^[a-z0-9.-]+$/.test(host) || rootOf(host) === rootOf(location.hostname.toLowerCase())) return '';
    var sel = 'iframe[src*="' + rootOf(host) + '"]';
    return el.matches(sel) ? sel : '';
  }
  function selectorFor(el) {
    var byFrame = frameSelector(el);
    if (byFrame) return byFrame;
    var tail = '';
    var cur = el;
    for (var depth = 0; cur && cur !== root && depth < 8; depth++) {
      var id = stableId(cur);
      var p = id ? '#' + esc(id) : part(cur);
      var plain = tail ? p + ' > ' + tail : p;
      if (unique(plain, el) && !weak(plain)) return plain.length <= 400 ? plain : '';
      var pinned = tail ? (id ? p : indexed(cur, p)) + ' > ' + tail : id ? p : indexed(cur, p);
      if (pinned !== plain && unique(pinned, el) && !weak(pinned)) {
        return pinned.length <= 400 ? pinned : '';
      }
      tail = pinned;
      cur = cur.parentElement;
    }
    // páginas sem nenhuma pista (só tags): o caminho exato desde o corpo da página
    return tail && tail.length <= 400 && unique(tail, el) ? tail : '';
  }

  // ----- caixa que só serve para segurar o item (o rótulo "Publicidade" e o espaço dele) -----
  // Mesma ideia do slots.js: sobe enquanto a caixa de fora não tiver nada além do item e do
  // rótulo "Publicidade". Assim, ao bloquear um quadro de anúncio, não sobra o espaço em branco.
  var LABEL = /^[\s\-–—•·:|*()\[\]]*(publicidade|publicidad|publicite|anuncio|anuncios|anuncio publicitario|propaganda|advertisement|sponsored|patrocinado|conteudo patrocinado|werbung|anzeige|pubblicita)[\s\-–—•·:|*()\[\]]*$/;
  var CONTENT =
    'a[href],iframe,img,canvas,video,audio,svg,picture,embed,object,input,button,select,textarea,form,nav,h1,h2,h3,h4,h5,h6,ul,ol,table,[role=button],[role=link]';
  function plain(s) {
    return String(s || '')
      .toLowerCase()
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .replace(/\s+/g, ' ')
      .trim();
  }
  function otherContent(parent, inner) {
    var list = parent.querySelectorAll(CONTENT);
    for (var i = 0; i < list.length; i++) {
      var n = list[i];
      if (n === inner || inner.contains(n)) continue;
      var r = n.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) continue;
      if (r.width <= 24 && r.height <= 24 && !n.matches('input,button,select,textarea')) continue;
      return true;
    }
    var walker = doc.createTreeWalker(parent, NodeFilter.SHOW_TEXT, {
      acceptNode: function (t) {
        if (inner.contains(t)) return NodeFilter.FILTER_REJECT;
        var pe = t.parentElement;
        if (!pe || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(pe.nodeName)) return NodeFilter.FILTER_REJECT;
        if (pe.getClientRects().length === 0) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      }
    });
    var text = '';
    var t;
    while ((t = walker.nextNode())) {
      text += ' ' + t.nodeValue;
      if (text.length > 400) return true;
    }
    text = plain(text);
    return text !== '' && !LABEL.test(text);
  }
  // o item e, de baixo para cima, cada caixa de fora que só tem ele (e o rótulo)
  function wrapperChain(el) {
    var chain = [el];
    var start = el.getBoundingClientRect();
    var node = el;
    for (var hops = 0; hops < 5; hops++) {
      var parent = node.parentElement;
      if (!parent || whole(parent)) break;
      if (parent.matches('main,article,form,nav,[role=main],[role=navigation]')) break;
      if (otherContent(parent, node)) break;
      var r = parent.getBoundingClientRect();
      if (r.height > start.height + 260 || r.width * r.height > Math.max(1, window.innerWidth * window.innerHeight) * 0.5) break;
      chain.push(parent);
      node = parent;
    }
    return chain;
  }
  var MEDIA = 'iframe,ins,img,canvas,embed,object,svg,picture';

  // ----- estado -----
  var current = null; // elemento escolhido
  var selector = '';
  var earlier = []; // para o botão "Menor" desfazer o "Maior"
  var below = []; // o que há sob o último clique, de cima para baixo
  var finished = false;
  // Área escolhida arrastando o mouse: os itens que cabem nela e quantos ficaram de fora.
  var area = null; // { items: [elementos], left: n, skipped: n }
  var marks = []; // uma moldura vermelha para cada item da área
  var drag = null; // { x, y, lastX, lastY, moved }: o mouse está apertado
  var dragged = false; // o "click" que vem logo depois de um arrasto não escolhe nada
  var DRAG_MIN = 6;

  function say(text) {
    msg.textContent = text;
  }
  function draw(el) {
    if (!el) {
      box.style.display = 'none';
      return;
    }
    var r = el.getBoundingClientRect();
    box.style.cssText =
      'display:block;left:' + r.left + 'px;top:' + r.top + 'px;width:' + r.width + 'px;height:' + r.height + 'px';
  }
  function whole(el) {
    return el === root || el === doc.body || el === doc.head;
  }
  function drawMarks() {
    var items = area ? area.items : [];
    while (marks.length < items.length) {
      var m = doc.createElement('div');
      m.className = 'box';
      shadow.appendChild(m);
      marks.push(m);
    }
    for (var i = 0; i < marks.length; i++) {
      if (i >= items.length) {
        marks[i].style.display = 'none';
        continue;
      }
      var r = items[i].getBoundingClientRect();
      marks[i].style.cssText =
        'display:block;left:' + r.left + 'px;top:' + r.top + 'px;width:' + r.width + 'px;height:' + r.height + 'px';
    }
  }
  function clearArea() {
    area = null;
    drawMarks();
  }
  function refresh() {
    draw(current);
    drawMarks();
    bigger.disabled = !current || !current.parentElement || whole(current.parentElement);
    smaller.disabled = !current || (!earlier.length && !lower());
    go.disabled = !selector;
    if (area) {
      var n = area.items.length;
      var out = area.left + area.skipped;
      say(
        n + (n === 1 ? ' item' : ' itens') + ' dentro da área. Bloquear esconde ' + (n === 1 ? 'ele' : 'todos') +
          '. Arraste de novo para refazer.' +
          (out ? ' ' + out + (out === 1 ? ' ficou' : ' ficaram') + ' de fora: depois, repita a seleção nessa parte.' : '')
      );
    } else if (!current) {
      say('Clique no que você quer esconder, ou segure e arraste para pegar uma área. Esc cancela.');
    } else if (!selector) {
      say('Não consegui montar uma regra para isso. Tente outro elemento.');
    } else {
      say('Escolhido: ' + (selector.length > 90 ? selector.slice(0, 90) + '…' : selector));
    }
  }
  function choose(el) {
    if (!el || whole(el) || el === host) {
      say('Isso é a página inteira. Escolha algo menor.');
      return;
    }
    area = null;
    current = el;
    selector = selectorFor(el);
    refresh();
  }
  // ----- selecionar uma área arrastando -----
  // Escolhe os itens que cabem (quase) inteiros no retângulo: de cada um, só o mais externo.
  // O que cabe é medido pela caixa do item; quem passa da borda do retângulo por mais de um
  // quarto da própria área fica de fora (é parte de algo maior que o usuário não pegou).
  var NOT_ITEMS = /^(script|style|link|meta|head|title|noscript|template|source|track|param|br|wbr|area|base|col|colgroup|option|optgroup|datalist)$/;
  var MAX_SCAN = 12000;
  var MAX_ITEMS = 40;
  var MAX_JOINED = 1000;
  function share(r, L, T, R, B) {
    var w = r.right - r.left;
    var h = r.bottom - r.top;
    if (w <= 0 || h <= 0) return 0;
    var iw = Math.min(r.right, R) - Math.max(r.left, L);
    var ih = Math.min(r.bottom, B) - Math.max(r.top, T);
    if (iw <= 0 || ih <= 0) return 0;
    return (iw * ih) / (w * h);
  }
  function itemsIn(L, T, R, B) {
    var found = [];
    var stack = [];
    var kids = doc.body ? doc.body.children : [];
    for (var i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
    var screen = Math.max(1, window.innerWidth * window.innerHeight);
    var scanned = 0;
    while (stack.length && scanned < MAX_SCAN) {
      var el = stack.pop();
      scanned++;
      if (el === host || NOT_ITEMS.test(el.localName)) continue;
      var r = el.getBoundingClientRect();
      if (share(r, L, T, R, B) >= 0.75) {
        var size = (r.right - r.left) * (r.bottom - r.top);
        var cs = window.getComputedStyle(el);
        // um bloco que ocupa quase a tela toda só vale se for uma camada por cima do site
        var page = size > screen * 0.8 && cs.position !== 'fixed';
        if (cs.visibility !== 'hidden' && !page) {
          found.push({ el: el, size: size });
          continue;
        }
      }
      if (el.localName === 'svg') continue;
      var c = el.children;
      for (var j = c.length - 1; j >= 0; j--) stack.push(c[j]);
    }
    return found;
  }
  function selectArea(L, T, R, B) {
    var found = itemsIn(L, T, R, B);
    found.sort(function (a, b) {
      return b.size - a.size;
    });
    var items = [];
    var parts = [];
    var length = 0;
    var left = 0;
    var skipped = 0;
    for (var i = 0; i < found.length; i++) {
      if (items.length >= MAX_ITEMS) {
        left += found.length - i;
        break;
      }
      var rule = selectorFor(found[i].el);
      if (!rule) {
        skipped++;
        continue;
      }
      if (parts.indexOf(rule) !== -1) {
        items.push(found[i].el);
        continue;
      }
      var add = length ? rule.length + 2 : rule.length;
      if (length + add > MAX_JOINED) {
        left++;
        continue;
      }
      parts.push(rule);
      items.push(found[i].el);
      length += add;
    }
    current = null;
    earlier = [];
    below = [];
    if (!items.length) {
      area = null;
      selector = '';
      refresh();
      say(
        found.length
          ? 'Não consegui montar uma regra para o que está na área. Tente outra área ou clique no item.'
          : 'Nada coube inteiro nessa área. Arraste uma área que envolva o que quer esconder, ou clique no item.'
      );
      return;
    }
    area = { items: items, left: left, skipped: skipped };
    selector = parts.join(', ');
    refresh();
  }
  function showSel(x0, y0, x1, y1) {
    sel.style.cssText =
      'display:block;left:' + Math.min(x0, x1) + 'px;top:' + Math.min(y0, y1) + 'px;width:' +
      Math.abs(x1 - x0) + 'px;height:' + Math.abs(y1 - y0) + 'px';
  }
  function cancelDrag() {
    drag = null;
    sel.style.display = 'none';
    bar.style.pointerEvents = '';
  }
  function moveDrag(x, y) {
    drag.lastX = x;
    drag.lastY = y;
    if (!drag.moved && Math.hypot(x - drag.x, y - drag.y) < DRAG_MIN) return;
    drag.moved = true;
    box.style.display = 'none';
    // por cima da barra, o "solta" iria para um botão desligado (que não recebe o evento)
    bar.style.pointerEvents = 'none';
    showSel(drag.x, drag.y, x, y);
  }
  function endDrag(x, y) {
    var d = drag;
    cancelDrag();
    if (!d.moved) return; // foi só um clique: o "click" que vem a seguir escolhe o item
    dragged = true;
    selectArea(Math.min(d.x, x), Math.min(d.y, y), Math.max(d.x, x), Math.max(d.y, y));
  }

  // Se o item é um quadro/imagem que está sozinho numa caixa (com ou sem rótulo "Publicidade"),
  // a escolha já começa na caixa mais alta que tenha uma regra firme (id ou classe de verdade;
  // nunca só a posição, que valeria para outras páginas do site). "Menor" volta ao item.
  function wrapUp() {
    if (!current || !current.matches(MEDIA)) return;
    var chain;
    try {
      chain = wrapperChain(current);
    } catch (e) {
      return;
    }
    for (var i = chain.length - 1; i > 0; i--) {
      var sel = selectorFor(chain[i]);
      if (sel && sel.indexOf(':nth-of-type') === -1) {
        earlier = chain.slice(0, i);
        choose(chain[i]);
        return;
      }
    }
  }
  function under(x, y) {
    var list = [];
    try {
      list = Array.prototype.slice.call(doc.elementsFromPoint(x, y));
    } catch (e) {}
    return list.filter(function (n) {
      return n !== host && !whole(n);
    });
  }
  // o próximo item sob o clique que não seja um bloco que contém o atual
  function lower() {
    var at = below.indexOf(current);
    for (var i = at + 1; at >= 0 && i < below.length; i++) {
      if (!below[i].contains(current)) return below[i];
    }
    return null;
  }

  // ----- eventos -----
  var last = null;
  // Os eventos do mouse são interceptados na janela, antes de qualquer script do site
  // (a barra do Pluma é a única parte que recebe cliques de verdade).
  var CAUGHT = [
    'click', 'dblclick', 'auxclick', 'mousedown', 'mouseup', 'contextmenu',
    'pointerdown', 'pointerup', 'touchstart', 'touchend', 'mouseover', 'mouseout',
    'mousemove', 'pointermove', 'pointerover', 'pointerout'
  ];
  function inBar(x, y) {
    var r = bar.getBoundingClientRect();
    return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
  }
  function onmouse(e) {
    if (finished) return;
    var t = e.changedTouches && e.changedTouches[0] ? e.changedTouches[0] : e;
    var x = t.clientX;
    var y = t.clientY;
    if (typeof x !== 'number' || typeof y !== 'number') return;
    // com o mouse apertado, o arrasto segue mesmo por cima da barra
    if (drag && (e.type === 'mousemove' || e.type === 'mouseup')) {
      e.stopImmediatePropagation();
      e.preventDefault();
      if (e.type === 'mouseup' || e.buttons === 0) endDrag(x, y);
      else moveDrag(x, y);
      return;
    }
    if (inBar(x, y)) return;
    e.stopImmediatePropagation();
    if (e.type === 'click' || e.type === 'contextmenu' || e.type === 'mousedown') e.preventDefault();
    if (e.type === 'mousedown') {
      dragged = false;
      if (e.button === 0) drag = { x: x, y: y, lastX: x, lastY: y, moved: false };
    } else if (e.type === 'click') {
      if (dragged) {
        dragged = false;
        return;
      }
      below = under(x, y);
      earlier = [];
      choose(below[0]);
      wrapUp();
    } else if ((e.type === 'mousemove' || e.type === 'pointermove') && !current && !area) {
      var hit = under(x, y)[0];
      if (hit !== last) {
        last = hit;
        draw(hit);
      }
    }
  }
  bigger.addEventListener('click', function () {
    if (!current || !current.parentElement || whole(current.parentElement)) return;
    earlier.push(current);
    choose(current.parentElement);
  });
  smaller.addEventListener('click', function () {
    if (earlier.length) {
      choose(earlier.pop());
      return;
    }
    var next = lower();
    if (next) choose(next);
  });

  function hide(rule, items) {
    var css = rule + '{display:none!important}';
    try {
      var sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
      doc.adoptedStyleSheets = Array.prototype.concat.call(doc.adoptedStyleSheets, [sheet]);
    } catch (e) {
      items.forEach(function (item) {
        try {
          item.style.setProperty('display', 'none', 'important');
        } catch (e2) {}
      });
    }
  }
  // Nesta visita, esconde também a caixa que só tinha o item (o espaço em branco e o rótulo).
  // A regra guardada é só a do item; nas próximas visitas quem fecha o espaço é o slots.js.
  function collapseNow(chain) {
    try {
      var top = chain && chain[chain.length - 1];
      if (top && top !== chain[0]) top.style.setProperty('display', 'none', 'important');
    } catch (e) {}
  }
  function send(sel) {
    var m = 'pluma-pick\t' + token + '\t' + sel;
    try {
      if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(m);
      else window.chrome.webview.postMessage(m);
    } catch (e) {}
  }
  function stop() {
    finished = true;
    window.removeEventListener('keydown', onkey, true);
    CAUGHT.forEach(function (name) {
      window.removeEventListener(name, onmouse, true);
    });
    window.removeEventListener('resize', onmove, true);
    window.removeEventListener('scroll', onmove, true);
    if (host.parentNode) host.parentNode.removeChild(host);
    if (window.__plumaPicker === stop) window.__plumaPicker = null;
  }
  function block() {
    if (finished || !selector) return;
    finished = true;
    var items = area ? area.items : [current];
    // antes de esconder: depois o item não tem mais tamanho
    var chains = items.map(function (item) {
      try {
        return wrapperChain(item);
      } catch (e) {
        return null;
      }
    });
    hide(selector, items);
    chains.forEach(collapseNow);
    send(selector);
    box.style.display = 'none';
    marks.forEach(function (m) {
      m.style.display = 'none';
    });
    bigger.disabled = smaller.disabled = go.disabled = cancel.disabled = true;
    var many = items.length > 1;
    say(
      priv
        ? 'Escondido só nesta página. A aba anônima não guarda regras.'
        : many
          ? 'Pronto! Esses ' + items.length + ' itens não vão mais aparecer neste site.'
          : 'Pronto! Isso não vai mais aparecer neste site.'
    );
    setTimeout(stop, 1800);
  }
  function leave() {
    if (finished) return;
    send('');
    stop();
  }
  function onkey(e) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopImmediatePropagation();
      // no meio de um arrasto, Esc só desiste da área
      if (drag) {
        // ao soltar o botão depois disso, o "click" que vem a seguir não escolhe nada
        if (drag.moved) dragged = true;
        cancelDrag();
        return;
      }
      leave();
    } else if (e.key === 'Enter' && selector && !finished) {
      e.preventDefault();
      e.stopImmediatePropagation();
      block();
    }
  }
  function onmove() {
    if (finished) return;
    if (area) drawMarks();
    else draw(current || last);
  }
  go.addEventListener('click', block);
  cancel.addEventListener('click', leave);
  window.addEventListener('keydown', onkey, true);
  CAUGHT.forEach(function (name) {
    window.addEventListener(name, onmouse, { capture: true, passive: false });
  });
  window.addEventListener('resize', onmove, true);
  window.addEventListener('scroll', onmove, true);
  window.__plumaPicker = stop;
  refresh();
  root.appendChild(host);
})('__TOKEN__', __PRIVATE__);
