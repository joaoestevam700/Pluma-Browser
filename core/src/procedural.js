// Filtros "procedurais" do Pluma: regras de esconder elementos que o CSS sozinho não faz, como
// `div.aviso:has-text(cookies)`, `span.x:upward(2)`, `div:xpath(...)`, `div:remove()` e
// `body:style(overflow: auto !important)`. As regras vêm das listas de bloqueio (já conferidas
// pelo núcleo); aqui elas só viram buscas na página. Nunca se executa texto de lista como código:
// os pedaços viram seletor CSS, expressão regular, XPath (só leitura) ou pares "propriedade: valor".
//
// Chamado assim: (função)(["regra", ...])
(function (RULES) {
  'use strict';
  try {
    if (document.__plumaProcedural) return;
    Object.defineProperty(document, '__plumaProcedural', { value: true });
    var MAX_RULES = 3000, MAX_NODES = 4000, MAX_RUN_MS = 40;
    var OPS = ['has-text', 'min-text-length', 'matches-css', 'matches-attr', 'upward', 'xpath', 'remove', 'style'];

    // ----- ler uma regra: base CSS + operadores (e pedaços de CSS depois deles) -----
    function closeOf(text, open) {
      var depth = 0, quote = '';
      for (var i = open; i < text.length; i++) {
        var c = text.charAt(i);
        if (quote) { if (c === '\\') i++; else if (c === quote) quote = ''; continue; }
        if (c === '"' || c === "'") { quote = c; continue; }
        if (c === '(') depth++;
        else if (c === ')') { depth--; if (depth === 0) return i; }
      }
      return -1;
    }
    function parse(rule) {
      var steps = [], css = '', i = 0;
      while (i < rule.length) {
        var m = /^:(has-text|min-text-length|matches-css|matches-attr|upward|xpath|remove|style)\(/.exec(rule.slice(i));
        if (m) {
          var open = i + m[0].length - 1, close = closeOf(rule, open);
          if (close === -1) return null;
          if (css !== '') steps.push({ t: 'css', v: css });
          css = '';
          steps.push({ t: m[1], v: rule.slice(open + 1, close) });
          i = close + 1;
          continue;
        }
        var c = rule.charAt(i);
        if (c === '(' || c === '[') {
          // não procurar operadores dentro de (...) e [...] do CSS comum
          var end = c === '(' ? closeOf(rule, i) : rule.indexOf(']', i);
          if (end === -1) return null;
          css += rule.slice(i, end + 1);
          i = end + 1;
          continue;
        }
        css += c;
        i++;
      }
      if (css !== '') steps.push({ t: 'css', v: css });
      return steps.length ? steps : null;
    }

    // texto simples = "contém"; /regex/ = expressão regular (limitada)
    function matcher(arg) {
      arg = String(arg).trim();
      var re = /^\/(.{1,300})\/([imsu]*)$/.exec(arg);
      if (re) {
        try { var rx = new RegExp(re[1], re[2]); return function (s) { return rx.test(s); }; }
        catch (e) { return function () { return false; }; }
      }
      if (arg.length > 1 && /^(['"]).*\1$/.test(arg)) arg = arg.slice(1, -1);
      return function (s) { return s.indexOf(arg) !== -1; };
    }
    function pair(arg) {
      var cut = arg.indexOf(':');
      if (cut < 1) return null;
      return [arg.slice(0, cut).trim().toLowerCase(), arg.slice(cut + 1).trim()];
    }
    function declarations(text) {
      var out = [];
      String(text).split(';').forEach(function (part) {
        var p = pair(part);
        if (!p || !/^[a-z-]{1,40}$/.test(p[0])) return;
        var value = p[1].replace(/\s*!important\s*$/i, '');
        if (!value || /url\s*\(|expression\s*\(|javascript:|@import|[<>{}]/i.test(value)) return;
        out.push([p[0], value]);
      });
      return out;
    }

    // ----- aplicar -----
    function unique(list) {
      var seen = new Set(), out = [];
      list.forEach(function (n) { if (n && !seen.has(n)) { seen.add(n); out.push(n); } });
      return out;
    }
    function run(steps) {
      var nodes = null, action = null;
      for (var s = 0; s < steps.length; s++) {
        var step = steps[s];
        if (step.t === 'css') {
          var text = step.v;
          if (nodes === null) {
            nodes = text.trim() === '' ? [] : Array.prototype.slice.call(document.querySelectorAll(text), 0, MAX_NODES);
          } else {
            var next = [];
            nodes.forEach(function (n) {
              try { next.push.apply(next, n.querySelectorAll(':scope ' + text)); } catch (e) { /* seletor ruim */ }
            });
            nodes = unique(next).slice(0, MAX_NODES);
          }
        } else if (nodes === null) {
          if (step.t !== 'xpath') return;
          nodes = [document];
        }
        if (step.t === 'has-text') {
          var test = matcher(step.v);
          nodes = nodes.filter(function (n) { return test(n.textContent || ''); });
        } else if (step.t === 'min-text-length') {
          var min = parseInt(step.v, 10) || 0;
          nodes = nodes.filter(function (n) { return (n.textContent || '').length >= min; });
        } else if (step.t === 'matches-css') {
          var kv = pair(step.v);
          if (!kv || !/^[a-z-]{1,40}$/.test(kv[0])) return;
          var want = matcher(kv[1]);
          nodes = nodes.filter(function (n) { return want(getComputedStyle(n).getPropertyValue(kv[0])); });
        } else if (step.t === 'matches-attr') {
          var am = /^\s*"([^"]{1,80})"\s*(?:=\s*"([^"]{0,200})")?\s*$/.exec(step.v);
          if (!am) return;
          var valueTest = am[2] === undefined ? null : matcher(am[2]);
          nodes = nodes.filter(function (n) {
            return n.nodeType === 1 && n.hasAttribute(am[1]) && (!valueTest || valueTest(n.getAttribute(am[1])));
          });
        } else if (step.t === 'upward') {
          var levels = /^\d{1,2}$/.test(step.v.trim()) ? parseInt(step.v, 10) : 0;
          nodes = unique(nodes.map(function (n) {
            if (levels) { var up = n; for (var k = 0; k < levels && up; k++) up = up.parentElement; return up; }
            return n.parentElement ? n.parentElement.closest(step.v.trim()) : null;
          }));
        } else if (step.t === 'xpath') {
          var found = [];
          nodes.forEach(function (n) {
            try {
              var snap = document.evaluate(step.v, n, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
              for (var j = 0; j < snap.snapshotLength && found.length < MAX_NODES; j++) found.push(snap.snapshotItem(j));
            } catch (e) { /* expressão ruim */ }
          });
          nodes = unique(found).filter(function (n) { return n.nodeType === 1; });
        } else if (step.t === 'remove') {
          action = { t: 'remove' };
        } else if (step.t === 'style') {
          action = { t: 'style', v: declarations(step.v) };
        }
        if (!nodes.length) return;
      }
      if (!nodes || nodes === null) return;
      nodes.forEach(function (n) {
        if (n.nodeType !== 1 || n === document.documentElement && !action) return;
        if (action && action.t === 'remove') {
          if (n !== document.documentElement && n !== document.body) n.remove();
        } else if (action && action.t === 'style') {
          action.v.forEach(function (d) { n.style.setProperty(d[0], d[1], 'important'); });
        } else if (n !== document.documentElement && n !== document.body) {
          n.style.setProperty('display', 'none', 'important');
        }
      });
    }

    var parsed = [];
    RULES.slice(0, MAX_RULES).forEach(function (rule) {
      var steps = typeof rule === 'string' && rule.length <= 1000 ? parse(rule) : null;
      if (steps) parsed.push(steps);
    });
    if (!parsed.length) return;

    var scheduled = false;
    function pass() {
      scheduled = false;
      var start = Date.now();
      for (var i = 0; i < parsed.length; i++) {
        try { run(parsed[i]); } catch (e) { /* uma regra ruim não derruba as outras */ }
        if (Date.now() - start > MAX_RUN_MS && i + 1 < parsed.length) { schedule(); break; }
      }
    }
    function schedule() {
      if (scheduled) return;
      scheduled = true;
      setTimeout(pass, 250);
    }
    pass();
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', schedule, { once: true });
    new MutationObserver(schedule).observe(document, { childList: true, subtree: true, characterData: true });
  } catch (e) { /* nunca quebra a página */ }
})
