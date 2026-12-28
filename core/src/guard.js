// Guarda do Pluma: roda no começo de toda página e quadro, antes dos scripts do site.
// Faz duas coisas que as listas de bloqueio não alcançam:
//   0. Endereço limpo: tira `utm_`, `fbclid` e semelhantes do endereço que a página enxerga.
//   1. Janelas que abrem sozinhas ("popunders" e "clique em qualquer lugar"): só deixa abrir
//      uma janela se ela vier de um clique de verdade do usuário em algo que parece clicável.
//   2. Avisos falsos de "permitir notificações": o site passa a ver o pedido como já recusado,
//      e por isso quase nunca chega a desenhar a falsa janela por cima da página.
// Não executa texto de fora: a única entrada é CFG (dois sim/não) e a lista de sites em que o
// usuário desligou o bloqueador.
//
// Chamado assim: (função)({popups: bool, notifications: bool, track: null | {exact, prefix}}, DESLIGADOS)
(function (CFG, OFF) {
  'use strict';
  try {
    if (window.__plumaGuard) return;
    var host = String(location.hostname || '').toLowerCase();
    if (!host || OFF.indexOf(host) !== -1) return;
    Object.defineProperty(window, '__plumaGuard', { value: true });

    // ----- 0. rastros no endereço (utm_, fbclid...): a página e quem copia o link veem o endereço limpo -----
    if (CFG.track && window === window.top) {
      try {
        if (/^https?:$/.test(location.protocol) && location.search.length > 1) {
          var pairs = location.search.slice(1).split('&');
          var kept = pairs.filter(function (pair) {
            var name = pair.split('=')[0].toLowerCase();
            if (CFG.track.exact.indexOf(name) !== -1) return false;
            return !CFG.track.prefix.some(function (prefix) { return name.indexOf(prefix) === 0; });
          }).filter(Boolean);
          if (kept.length !== pairs.length) {
            history.replaceState(history.state, '', location.pathname + (kept.length ? '?' + kept.join('&') : '') + location.hash);
          }
        }
      } catch (e) { /* nada */ }
    }

    var noop = function () {};
    var counter = 0;
    function blocked() { counter++; try { window.__plumaGuardBlocked = counter; } catch (e) { /* nada */ } }

    // ----- 1. avisos falsos de notificação -----
    if (CFG.notifications) {
      try {
        if (typeof Notification === 'function') {
          Object.defineProperty(Notification, 'permission', { get: function () { return 'denied'; }, configurable: true });
          Notification.requestPermission = function (callback) {
            if (typeof callback === 'function') { try { callback('denied'); } catch (e) { /* nada */ } }
            return Promise.resolve('denied');
          };
        }
      } catch (e) { /* o site tem um Notification diferente: deixa como está */ }
      try {
        if (navigator.permissions && typeof navigator.permissions.query === 'function') {
          var realQuery = navigator.permissions.query;
          navigator.permissions.query = function (descriptor) {
            var name = descriptor && descriptor.name;
            if (name === 'notifications' || name === 'push') {
              return Promise.resolve({ name: name, state: 'denied', onchange: null, addEventListener: noop, removeEventListener: noop, dispatchEvent: function () { return false; } });
            }
            return realQuery.apply(this, arguments);
          };
        }
      } catch (e) { /* nada */ }
      try {
        if (typeof PushManager === 'function') {
          PushManager.prototype.subscribe = function () {
            return Promise.reject(new DOMException('Permission denied', 'NotAllowedError'));
          };
        }
      } catch (e) { /* nada */ }
    }

    // ----- 2. janelas que abrem sozinhas -----
    if (!CFG.popups) return;

    var INTERACTIVE = 'a[href],button,input,select,textarea,summary,label,[role=button],[role=link],[role=menuitem],[role=tab],[role=option],[role=checkbox],[role=switch]';
    var nativeOpen = window.open;
    var nativeClick = HTMLElement.prototype.click;
    var nativeDispatch = EventTarget.prototype.dispatchEvent;
    var nativeSubmit = HTMLFormElement.prototype.submit;
    var last = null; // o último clique ou tecla de verdade: { t: hora, ok: parecia clicável }

    // Um elemento enorme e (quase) invisível por cima da página: o truque do "clique em qualquer lugar".
    function overlayLike(el) {
      try {
        var box = el.getBoundingClientRect();
        if (box.width < innerWidth * 0.5 || box.height < innerHeight * 0.5) return false;
        var cs = getComputedStyle(el);
        if (parseFloat(cs.opacity) < 0.05 || cs.visibility === 'hidden') return true;
        var positioned = cs.position === 'fixed' || cs.position === 'absolute';
        var clear = /^(transparent|rgba\(\s*0,\s*0,\s*0,\s*0\s*\))$/.test(cs.backgroundColor) && cs.backgroundImage === 'none';
        var empty = !el.querySelector('img,video,canvas,svg,iframe,picture') && el.textContent.trim().length < 3;
        return positioned && clear && empty;
      } catch (e) { return false; }
    }

    // O que o usuário clicou parece mesmo um botão ou link (e não uma camada invisível)?
    function clickable(target) {
      var node = target, depth = 0;
      while (node && node.nodeType === 1 && depth < 7) {
        var tag = node.tagName;
        if (tag === 'BODY' || tag === 'HTML') return false;
        var looks = false;
        try {
          looks = node.matches(INTERACTIVE) || getComputedStyle(node).cursor === 'pointer';
        } catch (e) { looks = false; }
        if (looks) return !overlayLike(node);
        node = node.parentElement || (node.getRootNode && node.getRootNode().host) || null;
        depth++;
      }
      return false;
    }

    function note(ev) {
      if (!ev.isTrusted) return;
      var ok = true;
      if (/^(click|mouseup|mousedown|pointerup|pointerdown|touchend|touchstart|auxclick)$/.test(ev.type)) {
        var path = typeof ev.composedPath === 'function' ? ev.composedPath() : [];
        ok = clickable(path[0] || ev.target);
      }
      last = { t: Date.now(), ok: ok };
    }
    ['click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'touchstart', 'touchend', 'auxclick', 'keydown', 'keyup'].forEach(function (type) {
      window.addEventListener(type, note, true);
    });

    // Pode abrir uma janela agora? Precisa de ativação do usuário (clique/tecla recente) e,
    // se o último clique foi num lugar que não parece clicável, não.
    function allowed() {
      var ua = navigator.userActivation;
      if (ua && !ua.isActive) return false;
      return !last || last.ok || Date.now() - last.t > 5000;
    }

    // Um "janela" de mentira: o site acha que abriu e não reclama de bloqueio de pop-up.
    function decoy() {
      var fake;
      var handler = {
        get: function (target, key) {
          if (key === 'closed') return false;
          if (key === 'then') return undefined;
          if (key === Symbol.toPrimitive) return function () { return ''; };
          return fake;
        },
        set: function () { return true; },
        apply: function () { return fake; },
        construct: function () { return fake; }
      };
      fake = new Proxy(function () {}, handler);
      return fake;
    }

    function popupTarget(target) {
      return !!target && !/^_(self|parent|top)$/i.test(String(target));
    }

    window.open = function () {
      if (allowed()) return nativeOpen.apply(window, arguments);
      blocked();
      return decoy();
    };
    HTMLElement.prototype.click = function () {
      if (this instanceof HTMLAnchorElement && popupTarget(this.target) && !allowed()) { blocked(); return; }
      return nativeClick.apply(this, arguments);
    };
    EventTarget.prototype.dispatchEvent = function (event) {
      if (event && event.type === 'click' && this instanceof HTMLAnchorElement && popupTarget(this.target) && !allowed()) {
        blocked();
        return false;
      }
      return nativeDispatch.apply(this, arguments);
    };
    HTMLFormElement.prototype.submit = function () {
      if (popupTarget(this.target) && !allowed()) { blocked(); return; }
      return nativeSubmit.apply(this, arguments);
    };

    // Link em tela cheia, invisível, que abre outra aba ao clicar em qualquer ponto da página.
    window.addEventListener('click', function (ev) {
      if (!ev.isTrusted) return;
      var path = typeof ev.composedPath === 'function' ? ev.composedPath() : [];
      var link = null;
      for (var i = 0; i < path.length; i++) {
        if (path[i] instanceof HTMLAnchorElement) { link = path[i]; break; }
      }
      if (link && popupTarget(link.target) && overlayLike(link)) {
        ev.preventDefault();
        ev.stopImmediatePropagation();
        blocked();
      }
    }, true);
  } catch (e) { /* a guarda nunca pode quebrar a página */ }
})
