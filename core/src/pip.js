// Imagem sobre imagem (PiP) do Pluma. Roda no começo de TODA página e quadro e fica quieto até
// o botão da barra pedir (por `window.__plumaPip`). Faz três coisas:
//
//   scan(senha)                 acha os vídeos da página, inclusive os de quadros (iframes) de outros sites,
//                               e conta ao navegador quais são, quais estão tocando e o tamanho;
//   arm(senha, caminho, n)      leva o vídeo escolhido para a tela e diz onde ele está; o navegador então faz
//                               um clique de verdade em cima dele e, nesse clique, o vídeo vira flutuante
//                               (o Chromium só deixa isso acontecer depois de um clique do usuário);
//   fallback(senha, caminho, n) plano B: põe um botão "Flutuar este vídeo" sobre o vídeo para a pessoa clicar.
//
// Em todo quadro, desde o começo, ela também mantém duas travas dos sites fora do caminho: tira a marca
// `disablepictureinpicture` dos vídeos (e de novo se o site a recolocar) e põe `picture-in-picture` no
// `allow` dos quadros que a página criar (sem isso o player de dentro de um quadro não pode flutuar).
// O vídeo protegido (DRM) flutua pelo próprio navegador, como qualquer outro: o Pluma não copia nem
// quebra proteção de conteúdo, só impede que o site desligue o botão.
//
// Só quadro principal fala com o navegador (`window.ipc`); os quadros de dentro conversam com ele por
// postMessage, que funciona entre sites diferentes. Nada que vem da página é executado: só números,
// textos curtos e posições. A "senha" vem do navegador e só vale para a operação em andamento.
(function () {
  'use strict';
  try {
    if (window.__plumaPip) return;
    var MAX_ITEMS = 12, MAX_VIDEOS = 200, MAX_FRAMES = 40, MAX_ELEMENTS = 20000;
    var SCAN_WAIT = 900, ARM_WAIT = 4500, ARM_CLICK_WAIT = 3500, BADGE_TIME = 15000;
    var isTop = window === window.top;
    var op = null;      // quadro principal: a operação em andamento
    var armed = null;   // quadro do vídeo: esperando o clique
    var badge = null;   // quadro do vídeo: botão do plano B
    var CLICKS = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click'];

    function post(target, data) {
      try { target.postMessage(data, '*'); } catch (e) { /* ignora */ }
    }
    function ipc(token, kind, payload) {
      try {
        window.ipc.postMessage('pluma-pip\t' + token + '\t' + kind + '\t' + JSON.stringify(payload));
      } catch (e) { /* sem canal com o navegador */ }
    }
    function iframes() {
      return Array.prototype.slice.call(document.querySelectorAll('iframe,frame'), 0, MAX_FRAMES);
    }

    // ----- vigias que impedem o site de travar o modo flutuante -----
    var PIP_ALLOW = /(^|;)\s*picture-in-picture(\s[^;]*)?\s*(?=;|$)/gi;
    function allowPip(frame) {
      try {
        var allow = frame.getAttribute('allow') || '';
        if (/(^|;)\s*picture-in-picture\s+\*\s*(;|$)/i.test(allow)) return;
        var rest = allow.replace(PIP_ALLOW, '').replace(/^[\s;]+|[\s;]+$/g, '');
        frame.setAttribute('allow', (rest ? rest + '; ' : '') + 'picture-in-picture *');
      } catch (e) { /* ignora */ }
    }
    var relocked = typeof WeakMap === 'function' ? new WeakMap() : null;
    function unlockWatch(video) {
      try {
        if (!video.hasAttribute('disablepictureinpicture')) return;
        // um site que recoloca a marca sem parar não prende o navegador num laço
        var times = relocked ? (relocked.get(video) || 0) : 0;
        if (times >= 25) return;
        if (relocked) relocked.set(video, times + 1);
        video.removeAttribute('disablepictureinpicture');
      } catch (e) { /* ignora */ }
    }
    function sweep(node) {
      if (!node || node.nodeType !== 1) return;
      var name = node.localName;
      if (name === 'iframe' || name === 'frame') allowPip(node);
      else if (name === 'video') unlockWatch(node);
      if (!node.childElementCount) return;
      var frames = node.getElementsByTagName('iframe');
      for (var i = 0; i < frames.length && i < MAX_FRAMES * 5; i++) allowPip(frames[i]);
      var videos = node.getElementsByTagName('video');
      for (var j = 0; j < videos.length && j < MAX_VIDEOS; j++) unlockWatch(videos[j]);
    }
    function watchPage() {
      if (typeof MutationObserver !== 'function') return;
      new MutationObserver(function (records) {
        var budget = 300;
        for (var i = 0; i < records.length && budget > 0; i++) {
          var r = records[i];
          if (r.type === 'attributes') {
            if (r.attributeName === 'allow') allowPip(r.target);
            else unlockWatch(r.target);
            continue;
          }
          for (var k = 0; k < r.addedNodes.length && budget-- > 0; k++) sweep(r.addedNodes[k]);
        }
      }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['allow', 'disablepictureinpicture'] });
    }
    watchPage();

    // ----- achar e descrever os vídeos de um documento -----
    function collect(root, out, budget) {
      budget = budget || { left: MAX_ELEMENTS };
      Array.prototype.forEach.call(root.querySelectorAll('video'), function (v) {
        if (out.length < MAX_VIDEOS) out.push(v);
      });
      // players feitos com elementos personalizados guardam o <video> num "shadow root" aberto
      var all = root.querySelectorAll('*');
      for (var i = 0; i < all.length && budget.left-- > 0; i++) {
        var shadow = all[i].shadowRoot;
        if (shadow) collect(shadow, out, budget);
      }
      return out;
    }
    function label(video, path) {
      var text = video.getAttribute('aria-label') || video.title || '';
      if (!text && !path.length) text = document.title || '';
      if (!text && path.length) text = location.hostname || '';
      return String(text).replace(/\s+/g, ' ').trim().slice(0, 80);
    }
    // número = vídeo que dá para listar; "off" = o site proíbe; null = não vale a pena
    function describe(video, index, path) {
      var rect = video.getBoundingClientRect(), style = getComputedStyle(video);
      if (rect.width < 120 || rect.height < 68 || style.display === 'none' || style.visibility === 'hidden') return null;
      var playing = !video.paused && !video.ended && video.readyState > 2;
      if (!playing && !(video.currentSrc || video.src || video.readyState > 0)) return null;
      // o aviso `disablePictureInPicture` do próprio vídeo o Pluma tira na hora de flutuar (a pessoa pediu);
      // só o quadro inteiro proibido (política de permissões do site) não tem como contornar
      if (document.pictureInPictureEnabled === false) return 'off';
      return {
        p: path, i: index,
        w: Math.round(video.videoWidth || rect.width), h: Math.round(video.videoHeight || rect.height),
        on: playing, mu: !!video.muted, pip: document.pictureInPictureElement === video,
        t: label(video, path), f: path.length ? String(location.hostname || '').slice(0, 80) : '',
        a: Math.round(rect.width * rect.height)
      };
    }
    function scanHere(token, path) {
      var items = [], off = 0;
      collect(document, []).forEach(function (video, index) {
        var d = describe(video, index, path);
        if (d === 'off') off++;
        else if (d) items.push(d);
      });
      var frames = iframes();
      frames.forEach(function (frame, i) {
        if (frame.contentWindow) post(frame.contentWindow, { pluma: 'pip', type: 'scan', token: token, path: path.concat(i) });
      });
      return { items: items, off: off, frames: frames.length };
    }

    // ----- quadro principal: juntar as respostas -----
    function finishScan() {
      if (!op || op.done) return;
      op.done = true;
      clearTimeout(op.timer);
      op.items.sort(function (a, b) { return (b.on - a.on) || (b.a - a.a); });
      var items = op.items.slice(0, MAX_ITEMS).map(function (d) { delete d.a; return d; });
      ipc(op.token, 'scan', { items: items, off: op.off });
    }
    function absorb(result) {
      if (!op || op.kind !== 'scan' || op.done) return;
      op.items = op.items.concat(result.items);
      op.off += result.off;
      op.expected += result.frames;
      op.got++;
      if (op.got >= op.expected) finishScan();
    }
    function begin(token, kind) {
      if (op) clearTimeout(op.timer);
      op = { token: token, kind: kind, items: [], off: 0, expected: 1, got: 0, done: false, timer: 0 };
      return op;
    }
    function fail(token, why) { deliver(token, false, why); }
    function deliver(token, ok, why) {
      if (!isTop) return post(window.top, { pluma: 'pip', type: 'result', token: token, ok: ok, why: String(why || '').slice(0, 40) });
      if (!op || op.token !== token || op.done) return;
      op.done = true;
      clearTimeout(op.timer);
      ipc(token, 'done', { ok: !!ok, why: String(why || '').slice(0, 40) });
    }

    // ----- levar o vídeo à tela e dizer onde está -----
    function clip(rect) {
      var x = Math.max(0, rect.left), y = Math.max(0, rect.top);
      var r = Math.min(window.innerWidth, rect.left + rect.width), b = Math.min(window.innerHeight, rect.top + rect.height);
      return { left: x, top: y, width: Math.max(0, r - x), height: Math.max(0, b - y) };
    }
    function sendReady(token, rect) {
      var area = clip(rect);
      if (isTop) {
        if (!op || op.token !== token || op.done) return;
        if (area.width < 16 || area.height < 16) return deliver(token, false, 'hidden');
        ipc(token, 'ready', { x: Math.round(area.left), y: Math.round(area.top), w: Math.round(area.width), h: Math.round(area.height) });
      } else {
        post(window.parent, { pluma: 'pip', type: 'ready', token: token, rect: area });
      }
    }
    function scrollTo(element) {
      try { element.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' }); } catch (e) { /* ignora */ }
    }
    function videoAt(index) {
      return collect(document, [])[index] || null;
    }

    function disarm() {
      if (!armed) return;
      clearTimeout(armed.timer);
      CLICKS.forEach(function (type) { window.removeEventListener(type, onClick, true); });
      armed = null;
    }
    // Quando o navegador clica em cima do vídeo, esse clique é só para isso: a página não vê.
    function onClick(event) {
      if (!armed || !event.isTrusted) return;
      event.stopImmediatePropagation();
      if (event.type === 'click') {
        event.preventDefault();
        var current = armed;
        disarm();
        float(current.video, current.token);
      }
    }
    // Sites que não querem o vídeo flutuando marcam o <video> com `disablePictureInPicture`. A pessoa
    // pediu, então a marca sai (propriedade e atributo, que é o que o navegador consulta).
    function unlock(video) {
      try {
        video.disablePictureInPicture = false;
      } catch (e) { /* ignora */ }
      try {
        video.removeAttribute('disablepictureinpicture');
      } catch (e) { /* ignora */ }
    }
    // O navegador consulta o atributo, não o que a propriedade devolve: um site pode mentir na
    // propriedade (getter próprio), então a trava de verdade é a do atributo.
    function locked(video) {
      try {
        return video.hasAttribute('disablepictureinpicture');
      } catch (e) { return false; }
    }
    // Plano C, só para vídeo sem proteção (DRM): flutua uma cópia viva do vídeo (captureStream).
    // O som continua saindo do vídeo da página; tocar/pausar na janelinha vale para os dois.
    function viaCopy(video, done) {
      if (video.mediaKeys || typeof video.captureStream !== 'function') return done(false, 'protected');
      var stream;
      try { stream = video.captureStream(); } catch (e) { return done(false, 'protected'); }
      if (!stream || !stream.getVideoTracks || !stream.getVideoTracks().length) return done(false, 'protected');
      var copy = document.createElement('video');
      copy.muted = true;
      copy.autoplay = true;
      copy.playsInline = true;
      copy.srcObject = stream;
      copy.style.cssText = 'position:fixed;left:0;top:0;width:2px;height:2px;opacity:.01;pointer-events:none;';
      (document.body || document.documentElement).appendChild(copy);
      var finished = false;
      function finish(ok, why) {
        if (finished) return;
        finished = true;
        clearTimeout(timer);
        if (!ok) { try { copy.srcObject = null; copy.remove(); } catch (e) { /* ignora */ } }
        done(ok, why);
      }
      var timer = setTimeout(function () { finish(false, 'error'); }, 3000);
      function enter() {
        copy.requestPictureInPicture().then(function () {
          copy.addEventListener('pause', function () { if (!copy.ended && !video.paused) { try { video.pause(); } catch (e) { /* ignora */ } } });
          copy.addEventListener('play', function () { if (video.paused) { try { video.play(); } catch (e) { /* ignora */ } } });
          copy.addEventListener('leavepictureinpicture', function () { try { copy.srcObject = null; copy.remove(); } catch (e) { /* ignora */ } });
          finish(true, 'enter');
        }, function (e) { finish(false, e && e.name || 'error'); });
      }
      if (copy.readyState >= 1) enter();
      else copy.addEventListener('loadedmetadata', enter, { once: true });
      try { var p = copy.play(); if (p && p.catch) p.catch(function () { /* o autoplay pode recusar: o PiP não precisa tocar */ }); } catch (e) { /* ignora */ }
    }
    // O motivo da falha em palavras curtas (só letras e números, que é o que o navegador aceita).
    // "drm" na frente = o vídeo é protegido; "policy" = o quadro inteiro foi proibido pelo site.
    function reason(video, e) {
      var name = String(e && e.name || 'error').replace(/[^A-Za-z0-9]/g, '').slice(0, 30) || 'error';
      if (document.pictureInPictureEnabled === false) return 'policy';
      return (video.mediaKeys ? 'drm' : '') + name;
    }
    // Entra no modo flutuante pelo próprio navegador (vale também para vídeo com DRM). A marca do site é
    // tirada antes de cada tentativa e, se o motor disser que o vídeo ainda não está pronto ou que a
    // marca voltou, tenta de novo logo em seguida (o clique da pessoa vale por alguns segundos).
    function enter(video, tries, done) {
      unlock(video);
      var request;
      try {
        request = video.requestPictureInPicture();
      } catch (e) { return done(false, reason(video, e)); }
      request.then(function () { done(true, 'enter'); }, function (e) {
        var invalid = e && e.name === 'InvalidStateError';
        if (invalid && tries > 0) {
          if (video.readyState === 0) {
            // ainda sem imagem: espera o vídeo carregar um pouco
            var waited = false;
            var go = function () { if (waited) return; waited = true; clearTimeout(t); enter(video, tries - 1, done); };
            var t = setTimeout(go, 1500);
            video.addEventListener('loadedmetadata', go, { once: true });
            return;
          }
          if (locked(video)) return setTimeout(function () { enter(video, tries - 1, done); }, 30);
        }
        // sem DRM, ainda dá para flutuar uma cópia do vídeo
        if (invalid && !video.mediaKeys) return viaCopy(video, done);
        done(false, reason(video, e));
      });
    }
    function float(video, token) {
      function done(ok, why) { deliver(token, ok, why); }
      try {
        if (document.pictureInPictureElement === video) {
          document.exitPictureInPicture().then(function () { done(true, 'exit'); }, function (e) { done(false, e && e.name || 'error'); });
          return;
        }
        if (typeof video.requestPictureInPicture !== 'function') return done(false, 'unsupported');
        enter(video, 3, done);
      } catch (e) { done(false, 'error'); }
    }
    function armHere(token, index) {
      var video = videoAt(index);
      if (!video) return fail(token, 'missing');
      disarm();
      scrollTo(video);
      armed = { video: video, token: token, timer: setTimeout(function () { var t = armed && armed.token; disarm(); if (t) fail(t, 'timeout'); }, ARM_CLICK_WAIT) };
      CLICKS.forEach(function (type) { window.addEventListener(type, onClick, true); });
      setTimeout(function () { if (armed && armed.video === video) sendReady(token, video.getBoundingClientRect()); }, 160);
    }

    // ----- plano B: um botão sobre o vídeo -----
    function hideBadge() {
      if (!badge) return;
      clearTimeout(badge.timer);
      cancelAnimationFrame(badge.frame);
      try { badge.host.remove(); } catch (e) { /* ignora */ }
      badge = null;
    }
    function badgeHere(token, index) {
      var video = videoAt(index);
      if (!video) return fail(token, 'missing');
      hideBadge();
      scrollTo(video);
      var host = document.createElement('div');
      host.style.cssText = 'all:initial;position:fixed;left:0;top:0;z-index:2147483647;';
      var root = host.attachShadow({ mode: 'closed' });
      var button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Flutuar este vídeo';
      button.style.cssText = 'all:initial;font:600 14px system-ui,Segoe UI,sans-serif;color:#fff;background:rgba(20,20,24,.92);' +
        'border:2px solid #fff;border-radius:999px;padding:10px 18px;cursor:pointer;box-shadow:0 4px 18px rgba(0,0,0,.5);';
      root.appendChild(button);
      (document.documentElement || document).appendChild(host);
      badge = { host: host, frame: 0, timer: setTimeout(hideBadge, BADGE_TIME) };
      function place() {
        if (!badge || badge.host !== host) return;
        var area = clip(video.getBoundingClientRect());
        host.style.transform = 'translate(' + Math.round(area.left + Math.max(8, area.width / 2 - 70)) + 'px,' + Math.round(area.top + Math.max(8, area.height / 2 - 18)) + 'px)';
        badge.frame = requestAnimationFrame(place);
      }
      place();
      button.addEventListener('click', function (event) {
        event.preventDefault();
        event.stopPropagation();
        hideBadge();
        float(video, token);
      });
    }

    // ----- mensagens entre os quadros -----
    function ours(data) {
      return data && typeof data === 'object' && data.pluma === 'pip' && typeof data.token === 'string' && data.token.length <= 64;
    }
    function forward(type, data) {
      var frame = iframes()[data.path[0]];
      if (!frame || !frame.contentWindow) return fail(data.token, 'missing');
      scrollTo(frame);
      post(frame.contentWindow, { pluma: 'pip', type: type, token: data.token, path: data.path.slice(1), index: data.index });
    }
    window.addEventListener('message', function (event) {
      var data = event.data;
      if (!ours(data)) return;
      try {
        var fromParent = !isTop && event.source === window.parent;
        if (data.type === 'scan' && fromParent && Array.isArray(data.path)) {
          var result = scanHere(data.token, data.path.slice(0, 8).map(Number));
          post(window.top, { pluma: 'pip', type: 'found', token: data.token, items: result.items, off: result.off, frames: result.frames });
        } else if ((data.type === 'arm' || data.type === 'fallback') && fromParent && Array.isArray(data.path)) {
          data.path = data.path.slice(0, 8).map(Number);
          if (data.path.length) forward(data.type, data);
          else if (data.type === 'arm') armHere(data.token, Number(data.index));
          else badgeHere(data.token, Number(data.index));
        } else if (data.type === 'ready' && data.rect) {
          // vem de um quadro de dentro: soma a posição do quadro e passa para cima
          var frame = iframes().filter(function (f) { return f.contentWindow === event.source; })[0];
          if (!frame) return;
          var box = frame.getBoundingClientRect(), r = data.rect;
          sendReady(data.token, {
            left: box.left + frame.clientLeft + Number(r.left), top: box.top + frame.clientTop + Number(r.top),
            width: Number(r.width), height: Number(r.height)
          });
        } else if (isTop && data.type === 'found' && Array.isArray(data.items)) {
          if (op && op.token === data.token) {
            absorb({
              items: data.items.slice(0, MAX_ITEMS).filter(function (d) { return d && typeof d === 'object'; }),
              off: Number(data.off) || 0, frames: Math.min(Number(data.frames) || 0, MAX_FRAMES)
            });
          }
        } else if (isTop && data.type === 'result') {
          deliver(data.token, !!data.ok, data.why);
        }
      } catch (e) { /* a conversa entre quadros nunca quebra a página */ }
    }, false);

    // ----- o que o navegador chama no quadro principal -----
    function route(kind, token, path, index) {
      var o = begin(token, kind);
      o.timer = setTimeout(function () { deliver(token, false, 'timeout'); }, kind === 'fallback' ? BADGE_TIME + 1000 : ARM_WAIT);
      path = (Array.isArray(path) ? path : []).slice(0, 8).map(Number);
      index = Number(index);
      if (path.length) return forward(kind, { token: token, path: path, index: index });
      if (kind === 'arm') armHere(token, index); else badgeHere(token, index);
    }
    var api = {
      scan: function (token) {
        token = String(token).slice(0, 64);
        var o = begin(token, 'scan');
        o.timer = setTimeout(finishScan, SCAN_WAIT);
        absorb(scanHere(token, []));
      },
      arm: function (token, path, index) { route('arm', String(token).slice(0, 64), path, index); },
      fallback: function (token, path, index) { route('fallback', String(token).slice(0, 64), path, index); }
    };
    if (isTop) Object.defineProperty(window, '__plumaPip', { value: api });
    else Object.defineProperty(window, '__plumaPip', { value: {} });
  } catch (e) { /* nunca atrapalha a página */ }
})();
