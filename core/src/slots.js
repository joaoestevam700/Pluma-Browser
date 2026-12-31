// Caixas de publicidade do Pluma: acha e esconde os espaços de anúncio que as listas não pegam
// porque o site troca o nome deles a cada visita (ids sorteados como "yfzuum").
//
// Dois sinais, nada de nomes:
//   1. O RÓTULO. Um texto sozinho dizendo "Publicidade", "Anúncio", "Sponsored"... sobre uma
//      caixa que tem imagem/quadro e quase nenhum texto: some o rótulo e a caixa inteira.
//   2. O QUADRO. Um <iframe> de outro site, com o tamanho exato dos formatos de anúncio
//      (300x250, 728x90, 160x600...), que não seja de um serviço conhecido (vídeo, mapa,
//      captcha, pagamento...): some o quadro e a caixa vazia que o envolve.
//
// Depois de achar o anúncio, sobe pelas caixas que só existem para segurá-lo (a caixa que tem só
// ele e o rótulo "Publicidade", mesmo escrito por CSS) e esconde a mais alta: assim não sobram o
// rótulo nem o espaço em branco do tamanho do anúncio.
//
// Só esconde (display:none por CSSOM, que a política de segurança do site não bloqueia). Nunca
// mexe em <video>, formulários, <main> nem <article>. Roda em páginas em que o bloqueador está
// ligado e a opção "Esconder caixas de publicidade" também.
//
// Chamado assim: (função)({labels: bool, frames: bool});
(function (CFG) {
  'use strict';
  try {
    if (window.__plumaSlots || window !== window.top) return;
    Object.defineProperty(window, '__plumaSlots', { value: true });

    var LABEL = /^[\s\-–—•·:|*()\[\]]*(publicidade|publicidad|publicite|anuncio|anuncios|anuncio publicitario|propaganda|advertisement|sponsored|patrocinado|conteudo patrocinado|werbung|anzeige|pubblicita)[\s\-–—•·:|*()\[\]]*$/;
    var SIZES = ['300x250', '336x280', '728x90', '970x250', '970x90', '468x60', '320x50', '320x100', '160x600', '300x600', '120x600', '250x250', '200x200', '300x50', '234x60', '125x125', '300x1050', '980x120', '930x180', '750x200', '580x400', '120x240', '180x150', '240x400', '728x15', '200x446'];
    var SAFE = /(^|\.)(youtube\.com|youtube-nocookie\.com|youtu\.be|vimeo\.com|dailymotion\.com|twitch\.tv|spotify\.com|soundcloud\.com|bandcamp\.com|mixcloud\.com|recaptcha\.net|hcaptcha\.com|cloudflare\.com|stripe\.com|stripe\.network|paypal\.com|facebook\.com|twitter\.com|x\.com|instagram\.com|tiktok\.com|disqus\.com|codepen\.io|jsfiddle\.net|github\.com|calendly\.com|typeform\.com|openstreetmap\.org|wikipedia\.org|loom\.com|wistia\.com|wistia\.net|vidyard\.com|streamable\.com|rumble\.com|odysee\.com|jwplatform\.com|jwplayer\.com|mercadopago\.com|mercadopago\.com\.br|pagseguro\.uol\.com\.br|pix\.bcb\.gov\.br|gov\.br)$/;

    function norm(s) {
      return String(s || '').toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/\s+/g, ' ').trim();
    }
    function textLen(el) { return (el.textContent || '').replace(/\s+/g, ' ').trim().length; }
    function root(host) {
      var parts = host.split('.');
      if (parts.length <= 2) return host;
      var tail = parts.slice(-2).join('.');
      return /^(com|net|org|gov|edu|co)\.[a-z]{2}$/.test(tail) ? parts.slice(-3).join('.') : tail;
    }
    var pageRoot = root(String(location.hostname || '').toLowerCase());

    var done = new WeakSet();
    function hide(el) {
      if (!el || done.has(el)) return;
      done.add(el);
      try {
        el.style.setProperty('display', 'none', 'important');
        el.setAttribute('data-pluma-slot', '1');
      } catch (e) { /* nada */ }
    }

    var MEDIA = 'iframe,ins,img,canvas,embed,object,svg,picture';
    var NEVER = 'video,audio,form,input,textarea,select,button,h1,h2,main,article,nav,[role=main],[role=navigation]';
    function viewportArea() { return Math.max(1, window.innerWidth * window.innerHeight); }

    // ----- caixa que só serve para segurar o anúncio -----
    var CONTENT = 'a[href],iframe,img,canvas,video,audio,svg,picture,embed,object,input,button,select,textarea,form,nav,h1,h2,h3,h4,h5,h6,ul,ol,table,[role=button],[role=link]';
    // Há, em `parent`, algo visível fora de `inner` que não seja só o rótulo "Publicidade"?
    function hasOtherContent(parent, inner) {
      var list = parent.querySelectorAll(CONTENT);
      for (var i = 0; i < list.length; i++) {
        var n = list[i];
        if (n === inner || inner.contains(n)) continue;
        var r = n.getBoundingClientRect();
        if (r.width <= 0 || r.height <= 0) continue; // escondido
        // ícone pequeno (o "i" do anúncio, por exemplo) não é conteúdo
        if (r.width <= 24 && r.height <= 24 && !n.matches('input,button,select,textarea')) continue;
        return true;
      }
      var walker = document.createTreeWalker(parent, NodeFilter.SHOW_TEXT, {
        acceptNode: function (t) {
          if (inner.contains(t)) return NodeFilter.FILTER_REJECT;
          var pe = t.parentElement;
          if (!pe || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(pe.nodeName)) return NodeFilter.FILTER_REJECT;
          if (pe.getClientRects().length === 0) return NodeFilter.FILTER_REJECT;
          return NodeFilter.FILTER_ACCEPT;
        }
      });
      var text = '', t;
      while ((t = walker.nextNode())) {
        text += ' ' + t.nodeValue;
        if (text.length > 400) return true;
      }
      text = norm(text);
      return text !== '' && !LABEL.test(text);
    }
    // A caixa mais alta que só tem `el` (e talvez o rótulo "Publicidade"). Devolve `el` se não houver.
    function pureWrapper(el) {
      var start = el.getBoundingClientRect(), best = el, node = el;
      for (var hops = 0; hops < 5; hops++) {
        var parent = node.parentElement;
        if (!parent || parent === document.body || parent === document.documentElement) break;
        if (parent.matches('main,article,form,nav,[role=main],[role=navigation]')) break;
        if (hasOtherContent(parent, node)) break;
        var r = parent.getBoundingClientRect();
        if (r.height > start.height + 260 || r.width * r.height > viewportArea() * 0.5) break;
        best = node = parent;
      }
      return best;
    }
    // Um rótulo "Publicidade" que ficou sozinho ao lado de um anúncio que já escondemos.
    function besideHiddenSlot(label) {
      var node = label;
      for (var hops = 0; hops < 3; hops++) {
        var parent = node.parentElement;
        if (!parent || parent === document.body || parent === document.documentElement) return false;
        if (parent.matches('main,article,form,nav,[role=main],[role=navigation]')) return false;
        if (parent.querySelector('[data-pluma-slot]')) return true;
        node = parent;
      }
      return false;
    }

    // ----- 1. rótulos -----
    function slotAfterLabel(label) {
      var labelLen = textLen(label), node = label, best = null;
      for (var hops = 0; hops < 4; hops++) {
        var parent = node.parentElement;
        if (!parent || parent === document.body || parent === document.documentElement) break;
        if (textLen(parent) - labelLen > 40) break;
        if (parent.matches('main,article,form,nav,header,footer,[role=main]') || parent.querySelector(NEVER)) break;
        node = parent;
        if (parent.querySelector(MEDIA)) best = parent;
      }
      if (best) {
        var r = best.getBoundingClientRect();
        if (r.width * r.height > viewportArea() * 0.6 || r.height > 900) best = null;
      }
      if (best) return [best];
      // sem caixa isolada: o rótulo e o irmão seguinte que tenha imagem ou quadro
      var out = [label];
      var next = label.nextElementSibling;
      for (var i = 0; next && i < 2; i++, next = next.nextElementSibling) {
        if (textLen(next) <= 40 && next.querySelector(MEDIA) || next.matches(MEDIA)) {
          if (!next.querySelector(NEVER) && !next.matches('video,audio,form')) { out.push(next); return out; }
        }
      }
      return [];
    }
    function scanLabels() {
      if (!document.body) return;
      var walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      var node, seen = 0, found = [];
      while ((node = walker.nextNode()) && seen < 60000) {
        seen++;
        var value = node.nodeValue;
        if (!value || value.length > 40 || !/\S/.test(value)) continue;
        if (!LABEL.test(norm(value))) continue;
        var el = node.parentElement;
        if (!el || done.has(el) || el.closest('a,button,label,option,select,textarea,input,script,style,noscript,[contenteditable],[data-pluma-slot]')) continue;
        // o elemento só pode ter esse texto (um parágrafo que cita "publicidade" não conta)
        if (!LABEL.test(norm(el.textContent))) continue;
        found.push(el);
      }
      found.forEach(function (label) {
        var parts = slotAfterLabel(label);
        if (!parts.length && label.querySelector(MEDIA) && !label.querySelector(NEVER)) {
          // o próprio elemento do rótulo é a caixa do anúncio (texto + quadro dentro dele)
          var lr = label.getBoundingClientRect();
          if (lr.width * lr.height <= viewportArea() * 0.6 && lr.height <= 900) parts = [label];
        }
        if (parts.length) {
          parts.slice(1).forEach(hide);
          hide(pureWrapper(parts[0]));
          hide(label);
        } else if (besideHiddenSlot(label)) {
          hide(label);
        }
      });
    }

    // ----- 2. quadros do tamanho de anúncio -----
    function sizeMatches(w, h) {
      for (var dw = -1; dw <= 1; dw++) {
        for (var dh = -1; dh <= 1; dh++) {
          if (SIZES.indexOf((w + dw) + 'x' + (h + dh)) !== -1) return true;
        }
      }
      return false;
    }
    function sizeKey(el) {
      var r = el.getBoundingClientRect();
      // quadro com borda padrão (2px) mede 304x254: vale também o tamanho de dentro da borda
      return sizeMatches(Math.round(r.width), Math.round(r.height)) || sizeMatches(el.clientWidth, el.clientHeight);
    }
    function frameLooksLikeAd(frame) {
      if (done.has(frame) || !sizeKey(frame)) return false;
      var allow = (frame.getAttribute('allow') || '').toLowerCase();
      if (frame.hasAttribute('allowfullscreen') || /fullscreen|encrypted-media|camera|microphone|payment/.test(allow)) return false;
      var src = frame.getAttribute('src') || '';
      if (!src || /^(about:|javascript:)/i.test(src)) {
        // quadro montado por script (sem endereço): só com nome de anúncio conhecido
        return /^(google_ads|aswift|ad[-_]|ads[-_]|div-gpt)/i.test((frame.id || '') + ' ' + (frame.name || '')) || /^(google_ads|aswift|ad[-_]|ads[-_])/i.test(frame.name || '');
      }
      var url;
      try { url = new URL(src, document.baseURI); } catch (e) { return false; }
      if (!/^https?:$/.test(url.protocol)) return false;
      var host = url.hostname.toLowerCase();
      if (root(host) === pageRoot || SAFE.test(host)) return false;
      if (/\/maps\/embed|\/recaptcha\/|\/embed\//.test(url.pathname)) return false;
      return true;
    }
    function boxAround(frame) {
      var fr = frame.getBoundingClientRect();
      var best = frame, node = frame;
      for (var hops = 0; hops < 3; hops++) {
        var parent = node.parentElement;
        if (!parent || parent === document.body || parent === document.documentElement) break;
        if (textLen(parent) > 20 || parent.querySelector(NEVER) || parent.matches('main,article,form,nav,header,footer,[role=main]')) break;
        if (parent.querySelectorAll(MEDIA).length > 1) break;
        var r = parent.getBoundingClientRect();
        if (r.width > fr.width + 80 || r.height > fr.height + 80) break;
        best = node = parent;
      }
      return best;
    }
    function scanFrames() {
      var frames = document.querySelectorAll('iframe');
      for (var i = 0; i < frames.length && i < 300; i++) {
        if (frameLooksLikeAd(frames[i])) hide(pureWrapper(boxAround(frames[i])));
      }
    }

    // ----- quando rodar -----
    var timer = 0, runs = 0, windowStart = Date.now();
    function scan() {
      timer = 0;
      var now = Date.now();
      if (now - windowStart > 60000) { windowStart = now; runs = 0; }
      if (++runs > 40) return;
      try {
        // primeiro os quadros: o rótulo que sobrar ao lado de um quadro escondido vai junto
        if (CFG.frames) scanFrames();
        if (CFG.labels) scanLabels();
      } catch (e) { /* uma página estranha não pode quebrar o resto */ }
    }
    function later(delay) {
      if (timer) return;
      timer = setTimeout(scan, delay);
    }
    scan();
    window.addEventListener('load', function () { later(300); later(2500); });
    if (typeof MutationObserver === 'function') {
      new MutationObserver(function (records) {
        for (var i = 0; i < records.length; i++) {
          if (records[i].addedNodes && records[i].addedNodes.length) { later(500); return; }
        }
      }).observe(document.documentElement, { childList: true, subtree: true });
    }
    // quadros de anúncio só ganham tamanho depois de carregar
    window.addEventListener('resize', function () { later(600); });
  } catch (e) { /* nada */ }
})
