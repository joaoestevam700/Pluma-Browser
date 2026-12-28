// Scriptlets do Pluma: pequenos "remendos" de JavaScript que rodam no começo de cada página.
// Servem para o que só a lista de bloqueio de rede não resolve: anúncios de vídeo do YouTube
// e avisos de "desative o bloqueador". São escritos aqui, à mão; as listas só escolhem qual usar
// e com quais argumentos. Nunca é executado texto vindo das listas: os argumentos são só dados
// (nomes de propriedades, valores simples e textos de busca).
//
// Chamado assim: (função)(TABELA, DESLIGADOS)
//   TABELA: linhas "\nsite.com\t[\"nome\",\"arg\",...]\n"; com "!" antes do "[" é uma exceção
//   DESLIGADOS: sites em que o usuário desligou o bloqueador
(function (TABLE, OFF) {
  'use strict';
  try {
    if (window.__plumaScriptlets) return;
    var host = String(location.hostname || '').toLowerCase();
    if (!host || OFF.indexOf(host) !== -1) return;

    // ----- escolher as regras deste site -----
    var rules = [], exceptions = [], parts = host.split('.');
    for (var i = 0; i < parts.length - 1; i++) {
      var key = '\n' + parts.slice(i).join('.') + '\t';
      var at = 0;
      while ((at = TABLE.indexOf(key, at)) !== -1) {
        var start = at + key.length;
        var end = TABLE.indexOf('\n', start);
        if (end === -1) end = TABLE.length;
        var line = TABLE.slice(start, end);
        at = end;
        try {
          if (line.charAt(0) === '!') exceptions.push(JSON.parse(line.slice(1)));
          else rules.push(JSON.parse(line));
        } catch (e) { /* linha estragada: ignora */ }
      }
    }
    if (!rules.length) return;
    window.__plumaScriptlets = true;
    var off = {};
    exceptions.forEach(function (e) { off[e.length ? JSON.stringify(e) : '*'] = true; });

    // ----- ferramentas -----
    var native = {
      parse: JSON.parse, stringify: JSON.stringify, fetch: window.fetch,
      setTimeout: window.setTimeout, setInterval: window.setInterval,
      addEventListener: EventTarget.prototype.addEventListener,
      fnToString: Function.prototype.toString
    };
    var noop = function () {};
    var token = String.fromCharCode(97 + Math.floor(Math.random() * 26)) + Math.random().toString(36).slice(2, 10);

    // texto simples = "contém"; /regex/ = expressão; "!" na frente inverte
    function matcher(needle) {
      needle = String(needle == null ? '' : needle);
      var negate = needle.charAt(0) === '!';
      if (negate) needle = needle.slice(1);
      var test, parsed = /^\/(.+)\/([gimsuy]*)$/.exec(needle);
      if (parsed) {
        try {
          var re = new RegExp(parsed[1], parsed[2].replace(/[gy]/g, ''));
          test = function (s) { return re.test(s); };
        } catch (e) { test = function () { return false; }; }
      } else {
        test = function (s) { return needle === '' || String(s).indexOf(needle) !== -1; };
      }
      return function (s) { return test(s) !== negate; };
    }

    var CONSTANTS = {
      'undefined': undefined, 'false': false, 'true': true, 'null': null, 'yes': 'yes', 'no': 'no',
      '': '', "''": '', 'emptyStr': '', 'emptyObj': {}, 'emptyArr': [], '{}': {}, '[]': [],
      'noopFunc': noop, 'noopCallbackFunc': function () { return noop; }, 'trueFunc': function () { return true; }, 'falseFunc': function () { return false; },
      'throwFunc': function () { throw new Error(token); }
    };
    var NONE = {};
    function constant(raw) {
      if (Object.prototype.hasOwnProperty.call(CONSTANTS, raw)) {
        var v = CONSTANTS[raw];
        // objetos e listas novos a cada uso, para um uso não contaminar o outro
        return raw === 'emptyObj' || raw === '{}' ? {} : raw === 'emptyArr' || raw === '[]' ? [] : v;
      }
      if (/^-?\d{1,5}$/.test(raw)) { var n = +raw; if (Math.abs(n) <= 32767) return n; }
      return NONE;
    }

    // Vai até o fim de "a.b.c" mesmo que a ou b ainda não existam: fica esperando alguém
    // criá-los e então continua. `final(dono, nome)` age sobre a última propriedade.
    function onChain(chain, final) {
      (function walk(owner, path) {
        var dot = path.indexOf('.');
        if (dot === -1) return final(owner, path);
        var head = path.slice(0, dot), rest = path.slice(dot + 1), current;
        try { current = owner[head]; } catch (e) { return; }
        if (current && (typeof current === 'object' || typeof current === 'function')) return walk(current, rest);
        var desc = Object.getOwnPropertyDescriptor(owner, head);
        if (desc && desc.configurable === false) return;
        var stored = current;
        try {
          Object.defineProperty(owner, head, {
            configurable: true, enumerable: desc ? desc.enumerable !== false : true,
            get: function () { return stored; },
            set: function (v) {
              stored = v;
              if (v && (typeof v === 'object' || typeof v === 'function')) walk(v, rest);
            }
          });
        } catch (e) { /* não dá para vigiar este caminho */ }
      })(window, chain);
    }

    // ----- os scriptlets -----
    var S = {};

    S['set-constant'] = function (chain, raw) {
      var value = constant(raw);
      if (!chain || value === NONE) return;
      onChain(chain, function (owner, name) {
        var desc = Object.getOwnPropertyDescriptor(owner, name);
        if (desc && desc.configurable === false) return;
        try {
          Object.defineProperty(owner, name, {
            configurable: true, enumerable: desc ? desc.enumerable !== false : true,
            get: function () { return value; }, set: noop
          });
        } catch (e) { /* ignora */ }
      });
    };

    S['abort-on-property-read'] = function (chain) {
      if (!chain) return;
      onChain(chain, function (owner, name) {
        var desc = Object.getOwnPropertyDescriptor(owner, name);
        if (desc && desc.configurable === false) return;
        try {
          Object.defineProperty(owner, name, {
            configurable: true, enumerable: desc ? desc.enumerable !== false : true,
            get: function () { throw new ReferenceError(token); }, set: noop
          });
        } catch (e) { /* ignora */ }
      });
    };

    S['abort-on-property-write'] = function (chain) {
      if (!chain) return;
      onChain(chain, function (owner, name) {
        var desc = Object.getOwnPropertyDescriptor(owner, name);
        if (desc && desc.configurable === false) return;
        var value = owner[name];
        try {
          Object.defineProperty(owner, name, {
            configurable: true, enumerable: desc ? desc.enumerable !== false : true,
            get: function () { return value; }, set: function () { throw new ReferenceError(token); }
          });
        } catch (e) { /* ignora */ }
      });
    };

    // Aborta o script que mexe na propriedade, se o texto ou o endereço dele combinar.
    S['abort-current-script'] = function (chain, needle) {
      if (!chain) return;
      var test = matcher(needle);
      function culprit() {
        var script = document.currentScript;
        if (!script) return false;
        return test(script.src || script.textContent || '');
      }
      onChain(chain, function (owner, name) {
        var desc = Object.getOwnPropertyDescriptor(owner, name);
        if (desc && desc.configurable === false) return;
        var value = owner[name];
        try {
          Object.defineProperty(owner, name, {
            configurable: true, enumerable: desc ? desc.enumerable !== false : true,
            get: function () { if (culprit()) throw new ReferenceError(token); return value; },
            set: function (v) { if (culprit()) throw new ReferenceError(token); value = v; }
          });
        } catch (e) { /* ignora */ }
      });
    };

    // --- json-prune e parentes: apaga campos de respostas JSON ---
    function pathTokens(list) {
      return String(list || '').split(/\s+/).filter(Boolean).map(function (p) { return p.split('.'); });
    }
    function exists(node, tokens, i) {
      if (!node || typeof node !== 'object') return false;
      var t = tokens[i], last = i === tokens.length - 1, keys;
      if (t === '[]' || t === '{}' || t === '*') {
        keys = Object.keys(node);
        return keys.some(function (k) { return last || exists(node[k], tokens, i + 1); });
      }
      if (!Object.prototype.hasOwnProperty.call(node, t)) return false;
      return last || exists(node[t], tokens, i + 1);
    }
    function remove(node, tokens, i) {
      if (!node || typeof node !== 'object') return false;
      var t = tokens[i], last = i === tokens.length - 1, done = false;
      if (t === '[]' || t === '{}' || t === '*') {
        Object.keys(node).forEach(function (k) {
          if (last) { if (!Array.isArray(node)) { delete node[k]; done = true; } }
          else done = remove(node[k], tokens, i + 1) || done;
        });
        return done;
      }
      if (!Object.prototype.hasOwnProperty.call(node, t)) return false;
      if (last) { delete node[t]; return true; }
      return remove(node[t], tokens, i + 1);
    }
    function pruner(paths, needles) {
      var prune = pathTokens(paths), need = pathTokens(needles);
      if (!prune.length) return null;
      return function (data) {
        if (!data || typeof data !== 'object') return false;
        if (!need.every(function (t) { return exists(data, t, 0); })) return false;
        var changed = false;
        prune.forEach(function (t) { changed = remove(data, t, 0) || changed; });
        return changed;
      };
    }
    // "url:/youtubei/ method:POST" -> função que diz se o pedido vale (sem nada: vale sempre).
    // Só entende a opção "propsToMatch"; qualquer outra coisa faz o remendo não agir.
    function requestMatcher(args) {
      var tests = [], usable = true;
      if (args[2] !== undefined && args[2] !== '') {
        if (args[2] !== 'propsToMatch') usable = false;
        String(args[3] || '').split(/\s+/).filter(Boolean).forEach(function (token) {
          var at = token.indexOf(':');
          var name = at === -1 ? 'url' : token.slice(0, at), value = at === -1 ? token : token.slice(at + 1);
          if (name === 'url' || name === 'method') tests.push([name, matcher(value)]);
        });
      }
      return {
        usable: usable,
        test: function (url, method) {
          return tests.every(function (t) { return t[1](t[0] === 'url' ? url : method); });
        }
      };
    }

    S['json-prune'] = function (paths, needles) {
      var prune = pruner(paths, needles);
      if (!prune) return;
      JSON.parse = new Proxy(JSON.parse, {
        apply: function (target, self, args) {
          var result = Reflect.apply(target, self, args);
          try { prune(result); } catch (e) { /* ignora */ }
          return result;
        }
      });
      if (window.Response && Response.prototype.json) {
        var nativeJson = Response.prototype.json;
        Response.prototype.json = function () {
          return nativeJson.apply(this, arguments).then(function (data) {
            try { prune(data); } catch (e) { /* ignora */ }
            return data;
          });
        };
      }
    };

    S['json-prune-fetch-response'] = function (paths, needles) {
      var prune = pruner(paths, needles);
      var wanted = requestMatcher(arguments);
      if (!prune || !wanted.usable || !native.fetch) return;
      var previousFetch = window.fetch;
      window.fetch = function (input, init) {
        var url = typeof input === 'string' ? input : (input && input.url) || String(input);
        var method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();
        var result = previousFetch.apply(this, arguments);
        if (!wanted.test(url, method)) return result;
        return result.then(function (response) {
          return response.clone().text().then(function (text) {
            var data;
            try { data = native.parse(text); } catch (e) { return response; }
            if (!prune(data)) return response;
            var changed = new Response(native.stringify(data), {
              status: response.status, statusText: response.statusText, headers: response.headers
            });
            try { Object.defineProperty(changed, 'url', { value: response.url }); } catch (e) { /* ignora */ }
            return changed;
          }, function () { return response; });
        });
      };
    };

    S['json-prune-xhr-response'] = function (paths, needles) {
      var prune = pruner(paths, needles);
      var wanted = requestMatcher(arguments);
      if (!prune || !wanted.usable || !window.XMLHttpRequest) return;
      var proto = XMLHttpRequest.prototype, nativeOpen = proto.open, cache = new WeakMap();
      proto.open = function (method, url) {
        try { cache.delete(this); this.__plumaWanted = wanted.test(String(url), String(method).toUpperCase()); } catch (e) { /* ignora */ }
        return nativeOpen.apply(this, arguments);
      };
      ['response', 'responseText'].forEach(function (name) {
        var desc = Object.getOwnPropertyDescriptor(proto, name);
        if (!desc || !desc.get) return;
        Object.defineProperty(proto, name, {
          configurable: true, enumerable: desc.enumerable,
          get: function () {
            var value = desc.get.call(this);
            if (!this.__plumaWanted || this.readyState !== 4) return value;
            if (cache.has(this) && cache.get(this).name === name) return cache.get(this).value;
            try {
              var data = typeof value === 'string' ? native.parse(value) : value;
              if (data && typeof data === 'object' && prune(data)) {
                value = typeof value === 'string' ? native.stringify(data) : data;
                cache.set(this, { name: name, value: value });
              }
            } catch (e) { /* não era JSON: devolve como veio */ }
            return value;
          }
        });
      });
    };

    // --- avisos e temporizadores de "desative o bloqueador" ---
    function timerDefuser(name) {
      return function (needle, delay) {
        var matchCode = matcher(needle), matchDelay = delay === undefined || delay === '' || delay === '*' ? null : String(delay);
        var original = window[name];
        window[name] = function (callback, ms) {
          try {
            var code = typeof callback === 'function' ? native.fnToString.call(callback) : String(callback);
            var delayOk = matchDelay === null || (matchDelay.charAt(0) === '!' ? String(ms) !== matchDelay.slice(1) : String(ms) === matchDelay);
            if (delayOk && matchCode(code)) {
              var args = Array.prototype.slice.call(arguments);
              args[0] = noop;
              return original.apply(this, args);
            }
          } catch (e) { /* ignora */ }
          return original.apply(this, arguments);
        };
      };
    }
    S['no-setTimeout-if'] = timerDefuser('setTimeout');
    S['no-setInterval-if'] = timerDefuser('setInterval');

    S['prevent-addEventListener'] = function (typeNeedle, handlerNeedle) {
      var matchType = matcher(typeNeedle), matchHandler = matcher(handlerNeedle);
      var previousAdd = EventTarget.prototype.addEventListener;
      EventTarget.prototype.addEventListener = function (type, handler) {
        try {
          var code = typeof handler === 'function' ? native.fnToString.call(handler)
            : handler && typeof handler.handleEvent === 'function' ? native.fnToString.call(handler.handleEvent) : String(handler);
          if (matchType(String(type)) && matchHandler(code)) return;
        } catch (e) { /* ignora */ }
        return previousAdd.apply(this, arguments);
      };
    };

    // window.open(...) que combina com o texto não abre nada
    S['window.open-defuser'] = function (needle) {
      var test = matcher(needle), original = window.open;
      window.open = function (url) {
        try { if (test(String(url))) return null; } catch (e) { /* ignora */ }
        return original.apply(this, arguments);
      };
    };

    S['nowebrtc'] = function () {
      ['RTCPeerConnection', 'webkitRTCPeerConnection', 'mozRTCPeerConnection'].forEach(function (name) {
        if (name in window) {
          try {
            window[name] = function () { throw new Error('WebRTC desligado'); };
          } catch (e) { /* ignora */ }
        }
      });
    };

    // --- mexer na página depois de pronta ---
    function whenReady(run, stay, selector) {
      var scheduled = false;
      function go() { scheduled = false; try { run(); } catch (e) { /* ignora */ } }
      function later() { if (!scheduled) { scheduled = true; setTimeout(go, 50); } }
      if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go, { once: true });
      else go();
      window.addEventListener('load', go, { once: true });
      if (stay && window.MutationObserver) {
        new MutationObserver(later).observe(document, { childList: true, subtree: true, attributes: true });
      }
    }
    function selectorOf(selector, fallback) {
      return selector && selector.length < 500 ? selector : fallback;
    }

    S['remove-attr'] = function (attrs, selector, opts) {
      var names = String(attrs || '').split('|').filter(function (n) { return /^[\w:.-]+$/.test(n); });
      if (!names.length) return;
      var query = selectorOf(selector, names.map(function (n) { return '[' + n + ']'; }).join(','));
      whenReady(function () {
        document.querySelectorAll(query).forEach(function (node) {
          names.forEach(function (n) { node.removeAttribute(n); });
        });
      }, /stay/.test(opts || ''));
    };

    S['remove-class'] = function (classes, selector, opts) {
      var names = String(classes || '').split('|').filter(function (n) { return /^[\w-]+$/.test(n); });
      if (!names.length) return;
      var query = selectorOf(selector, names.map(function (n) { return '.' + n; }).join(','));
      whenReady(function () {
        document.querySelectorAll(query).forEach(function (node) {
          names.forEach(function (n) { node.classList.remove(n); });
        });
      }, /stay/.test(opts || ''));
    };

    // Esvazia scripts (ou outros nós de texto) cujo conteúdo combina com o padrão.
    S['remove-node-text'] = function (nodeName, pattern) {
      var name = String(nodeName || '').toLowerCase(), test = matcher(pattern);
      if (!name || !window.MutationObserver) return;
      function check(node) {
        try {
          if (node.nodeName.toLowerCase() === name && test(node.textContent || '')) node.textContent = '';
        } catch (e) { /* ignora */ }
      }
      new MutationObserver(function (records) {
        records.forEach(function (r) { r.addedNodes.forEach(function (n) { check(n); if (n.nodeType === 3 && n.parentNode) check(n.parentNode); }); });
      }).observe(document, { childList: true, subtree: true });
      document.querySelectorAll(name).forEach(check);
    };

    // --- pedidos de rede: fetch e XMLHttpRequest que combinam com o texto não saem do navegador ---
    // "url:/pagead/ method:POST" ou só um pedaço de endereço. Sem nenhum critério não vale (evita
    // desligar a rede da página por uma regra mal escrita).
    function propsMatcher(props) {
      var tests = [];
      String(props || '').split(/\s+/).filter(Boolean).forEach(function (token) {
        var m = /^(url|method):(.*)$/.exec(token), name = m ? m[1] : 'url', value = m ? m[2] : token;
        if (value !== '') tests.push([name, matcher(value)]);
      });
      return {
        usable: tests.length > 0,
        test: function (url, method) {
          return tests.every(function (t) { return t[1](t[0] === 'url' ? url : method); });
        }
      };
    }
    function fakeBody(kind) { return kind === 'emptyObj' ? '{}' : ''; }

    S['no-fetch-if'] = function (props, bodyKey, body) {
      var wanted = propsMatcher(props);
      if (!wanted.usable || !native.fetch || !window.Response) return;
      var previous = window.fetch;
      window.fetch = function (input, init) {
        try {
          var url = typeof input === 'string' ? input : (input && input.url) || String(input);
          var method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();
          if (wanted.test(url, method)) {
            return Promise.resolve(new Response(fakeBody(bodyKey === 'responseBody' ? body : ''), { status: 200, statusText: 'OK' }));
          }
        } catch (e) { /* ignora */ }
        return previous.apply(this, arguments);
      };
    };

    S['no-xhr-if'] = function (props, bodyKey, body) {
      var wanted = propsMatcher(props);
      if (!wanted.usable || !window.XMLHttpRequest) return;
      var proto = XMLHttpRequest.prototype, nativeOpen = proto.open, nativeSend = proto.send;
      var marked = new WeakMap();
      proto.open = function (method, url) {
        try { marked.set(this, wanted.test(String(url), String(method).toUpperCase())); } catch (e) { /* ignora */ }
        return nativeOpen.apply(this, arguments);
      };
      proto.send = function () {
        if (!marked.get(this)) return nativeSend.apply(this, arguments);
        var xhr = this, text = fakeBody(bodyKey === 'responseBody' ? body : '');
        var fields = { readyState: 4, status: 200, statusText: 'OK', response: text, responseText: text, responseURL: '' };
        try {
          Object.keys(fields).forEach(function (k) {
            Object.defineProperty(xhr, k, { configurable: true, get: function () { return fields[k]; } });
          });
        } catch (e) { /* ignora */ }
        setTimeout(function () {
          ['readystatechange', 'load', 'loadend'].forEach(function (type) {
            try { xhr.dispatchEvent(new Event(type)); } catch (e) { /* ignora */ }
          });
        }, 1);
      };
    };

    // --- guardar valores simples: cookie, localStorage, sessionStorage (só valores de uma lista) ---
    var STORABLE = { 'true': 'true', 'false': 'false', 'yes': 'yes', 'no': 'no', 'on': 'on', 'off': 'off', 'accept': 'accept',
      'accepted': 'accepted', 'reject': 'reject', 'rejected': 'rejected', 'allow': 'allow', 'allowed': 'allowed',
      'deny': 'deny', 'denied': 'denied', 'granted': 'granted', 'decline': 'decline', 'declined': 'declined',
      'essential': 'essential', 'necessary': 'necessary', 'dismiss': 'dismiss', 'dismissed': 'dismissed', 'hide': 'hide',
      'hidden': 'hidden', 'ok': 'ok', 'null': 'null', 'undefined': 'undefined', 'emptyStr': '', '': '', 'emptyObj': '{}',
      'emptyArr': '[]', '{}': '{}', '[]': '[]' };
    function storable(raw) {
      raw = String(raw == null ? '' : raw);
      if (Object.prototype.hasOwnProperty.call(STORABLE, raw)) return STORABLE[raw];
      if (/^\d{1,3}$/.test(raw)) return raw;
      return null;
    }
    S['set-cookie'] = function (name, value) {
      var v = storable(value);
      if (!/^[\w.-]{1,60}$/.test(String(name || '')) || v === null || v === '{}' || v === '[]') return;
      try { document.cookie = name + '=' + encodeURIComponent(v) + '; path=/; max-age=31536000; SameSite=Lax'; } catch (e) { /* ignora */ }
    };
    function storageSetter(which) {
      return function (key, value) {
        var v = value === '$remove$' ? '$remove$' : storable(value);
        if (!/^[\w.:-]{1,80}$/.test(String(key || '')) || v === null) return;
        try {
          var store = window[which];
          if (v === '$remove$') store.removeItem(key); else store.setItem(key, v);
        } catch (e) { /* sem acesso ao armazenamento */ }
      };
    }
    S['set-local-storage-item'] = storageSetter('localStorage');
    S['set-session-storage-item'] = storageSetter('sessionStorage');

    S['set-attr'] = function (selector, attr, value) {
      var v = storable(value);
      if (!selector || String(selector).length > 500 || !/^[\w:.-]{1,40}$/.test(String(attr || '')) || v === null || /^on/i.test(attr)) return;
      whenReady(function () {
        document.querySelectorAll(selector).forEach(function (node) { node.setAttribute(attr, v); });
      }, true);
    };

    // --- coisas que abrem janelas, rodam código ou escondem o destino de um link ---
    S['disable-newtab-links'] = function () {
      document.addEventListener('click', function (event) {
        for (var node = event.target; node; node = node.parentNode) {
          if (node.localName === 'a' && node.hasAttribute && node.hasAttribute('target') && /^_blank$/i.test(node.getAttribute('target'))) {
            event.stopPropagation(); event.preventDefault(); return;
          }
        }
      }, true);
    };
    S['noeval'] = function () { window.eval = noop; };
    S['noeval-if'] = function (needle) {
      var test = matcher(needle), previous = window.eval;
      if (needle === undefined || needle === '') return;
      window.eval = function (code) {
        try { if (test(String(code))) return undefined; } catch (e) { /* ignora */ }
        return previous.apply(this, arguments);
      };
    };
    // Troca o endereço de links "de passagem" pelo endereço de verdade, antes do clique.
    S['href-sanitizer'] = function (selector, source) {
      source = source || 'text';
      if (!selector || String(selector).length > 500) return;
      function target(node) {
        var raw;
        if (source === 'text') raw = (node.textContent || '').trim();
        else if (source.charAt(0) === '[' && source.slice(-1) === ']') raw = node.getAttribute(source.slice(1, -1)) || '';
        else if (source.charAt(0) === '?') {
          try { raw = new URL(node.href, location.href).searchParams.get(source.slice(1)) || ''; } catch (e) { raw = ''; }
        } else return null;
        if (!raw) return null;
        try {
          var url = new URL(raw, location.href);
          return /^https?:$/.test(url.protocol) ? url.href : null;
        } catch (e) { return null; }
      }
      whenReady(function () {
        document.querySelectorAll(selector).forEach(function (node) {
          if (node.localName !== 'a') return;
          var real = target(node);
          if (real && real !== node.href) node.setAttribute('href', real);
        });
      }, true);
    };

    // --- acelerar contagens regressivas ---
    function timerBooster(name) {
      return function (needle, delay, boost) {
        var matchCode = matcher(needle), wanted = delay === undefined || delay === '' || delay === '*' ? 1000 : parseInt(delay, 10);
        var factor = parseFloat(boost);
        if (!(factor >= 0.001 && factor <= 50)) factor = 0.05;
        var original = window[name];
        window[name] = function (callback, ms) {
          try {
            var code = typeof callback === 'function' ? native.fnToString.call(callback) : String(callback);
            if ((ms === undefined ? 0 : +ms) === wanted && matchCode(code)) {
              var args = Array.prototype.slice.call(arguments);
              args[1] = Math.max(1, Math.round(wanted * factor));
              return original.apply(this, args);
            }
          } catch (e) { /* ignora */ }
          return original.apply(this, arguments);
        };
      };
    }
    S['adjust-setTimeout'] = timerBooster('setTimeout');
    S['adjust-setInterval'] = timerBooster('setInterval');

    // ----- aplicar -----
    var ALIAS = {
      'set': 'set-constant', 'aopr': 'abort-on-property-read', 'aopw': 'abort-on-property-write',
      'acs': 'abort-current-script', 'abort-current-inline-script': 'abort-current-script', 'acis': 'abort-current-script',
      'ra': 'remove-attr', 'rc': 'remove-class', 'rmnt': 'remove-node-text',
      'nostif': 'no-setTimeout-if', 'setTimeout-defuser': 'no-setTimeout-if',
      'nosiif': 'no-setInterval-if', 'setInterval-defuser': 'no-setInterval-if',
      'aeld': 'prevent-addEventListener', 'addEventListener-defuser': 'prevent-addEventListener',
      'nowoif': 'window.open-defuser', 'no-window-open-if': 'window.open-defuser',
      'prevent-fetch': 'no-fetch-if', 'prevent-xhr': 'no-xhr-if',
      'nano-stb': 'adjust-setTimeout', 'nano-setTimeout-booster': 'adjust-setTimeout',
      'nano-sib': 'adjust-setInterval', 'nano-setInterval-booster': 'adjust-setInterval'
    };
    if (off['*']) return;
    rules.forEach(function (rule) {
      try {
        if (off[JSON.stringify(rule)]) return;
        var name = String(rule[0]).replace(/\.js$/, '');
        name = ALIAS[name] || name;
        if (Object.prototype.hasOwnProperty.call(S, name)) S[name].apply(null, rule.slice(1));
      } catch (e) { /* uma regra com problema não derruba as outras */ }
    });
  } catch (e) { /* nunca atrapalha a página */ }
})
