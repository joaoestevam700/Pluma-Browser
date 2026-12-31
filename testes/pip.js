// Teste em Chromium da parte da página do botão de imagem sobre imagem (PiP).
// Faz o mesmo que o navegador: pede a lista de vídeos, "arma" um deles, recebe a posição e dá um
// clique de verdade (o mesmo tipo de clique que o Pluma faz pelo protocolo de depuração).
//
//   node testes/pip.js

const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const assert = require('assert/strict');

const agent = fs.readFileSync(path.join(__dirname, '..', 'core/src/pip.js'), 'utf8');

// O que o Chromium de verdade faria, só que controlado: o PiP exige um gesto do usuário.
const STUBS = `
(function () {
  var current = null;
  window.__pipLog = [];
  Object.defineProperty(document, 'pictureInPictureEnabled', { value: location.hostname !== 'nopip.test', configurable: true });
  Object.defineProperty(document, 'pictureInPictureElement', { get: function () { return current; }, configurable: true });
  HTMLVideoElement.prototype.requestPictureInPicture = function () {
    var video = this;
    var name = video.id || (video.srcObject ? 'cópia' : '?');
    // como o Chromium de verdade: quem vale é o ATRIBUTO, não o que a propriedade devolve
    if (video.hasAttribute('disablepictureinpicture') || video.hasAttribute('data-refuse') ||
        (video.hasAttribute('data-late') && video.readyState === 0)) {
      window.__pipLog.push('recusou: ' + name);
      return Promise.reject(new DOMException('o motor recusou', 'InvalidStateError'));
    }
    if (!navigator.userActivation.isActive) {
      window.__pipLog.push('sem gesto: ' + name);
      return Promise.reject(new DOMException('precisa de gesto', 'NotAllowedError'));
    }
    current = video;
    window.__pipLog.push('flutuou: ' + name);
    return Promise.resolve({});
  };
  // vídeos de teste com cópia ao vivo (captureStream) e vídeos "protegidos" (DRM)
  HTMLVideoElement.prototype.captureStream = function () {
    if (this.hasAttribute('data-nocapture')) throw new DOMException('sem captura', 'NotSupportedError');
    var canvas = document.createElement('canvas');
    canvas.width = 64; canvas.height = 36;
    var ctx = canvas.getContext('2d'), n = 0;
    setInterval(function () { ctx.fillStyle = 'hsl(' + (n++ * 9 % 360) + ',80%,50%)'; ctx.fillRect(0, 0, 64, 36); }, 50);
    return canvas.captureStream(20);
  };
  Object.defineProperty(HTMLMediaElement.prototype, 'mediaKeys', { get: function () { return this.hasAttribute('data-drm') ? {} : null; }, configurable: true });
  document.exitPictureInPicture = function () { window.__pipLog.push('saiu'); var was = current; current = null; if (was) was.dispatchEvent(new Event('leavepictureinpicture')); return Promise.resolve(); };
  Object.defineProperty(HTMLMediaElement.prototype, 'paused', { get: function () { return !this.hasAttribute('data-playing'); }, configurable: true });
  Object.defineProperty(HTMLMediaElement.prototype, 'readyState', { get: function () { return this.hasAttribute('data-playing') ? 4 : 0; }, configurable: true });
  Object.defineProperty(HTMLVideoElement.prototype, 'videoWidth', { get: function () { return +(this.getAttribute('data-vw') || 0); }, configurable: true });
  Object.defineProperty(HTMLVideoElement.prototype, 'videoHeight', { get: function () { return +(this.getAttribute('data-vh') || 0); }, configurable: true });
  window.ipc = { postMessage: function (m) { try { window.__ipc(m); } catch (e) { /* só o quadro principal tem a ponte */ } } };
  window.__seen = [];
  ['mousedown', 'mouseup', 'click', 'pointerdown'].forEach(function (type) {
    document.addEventListener(type, function (event) { window.__seen.push(type + ':' + (event.target.id || event.target.localName)); }, true);
  });
})();
`;

const VIDEO = (id, w, h, extra = '') =>
  `<video id="${id}" style="display:block;width:${w}px;height:${h}px;background:#222" ${extra}></video>`;

const PAGES = {
  'p1.test/': `<!doctype html><title>Página de teste</title><body style="margin:0">
    ${VIDEO('v-main', 640, 360, 'data-playing data-vw="1280" data-vh="720" aria-label="Vídeo principal"')}
    ${VIDEO('v-paused', 320, 180, 'src="data:video/webm;base64,AAAA" data-vw="640" data-vh="360"')}
    ${VIDEO('v-tiny', 50, 30, 'data-playing')}
    ${VIDEO('v-off', 400, 220, 'data-playing data-vw="800" data-vh="450" disablepictureinpicture')}
    ${VIDEO('v-locked', 360, 200, 'data-playing data-vw="800" data-vh="450" disablepictureinpicture data-refuse')}
    ${VIDEO('v-drm', 340, 190, 'data-playing data-vw="800" data-vh="450" data-drm disablepictureinpicture')}
    ${VIDEO('v-empty', 400, 220)}
    <iframe id="same" src="https://p1.test/frame-a" style="width:640px;height:360px;border:0;display:block"></iframe>
    <div style="height:1400px">espaço</div>
    <iframe id="cross" src="https://ext.test/frame-b" style="width:640px;height:420px;border:3px solid red;display:block"></iframe>
    <div style="height:800px">fim</div>
    <script>
      // o site trava a marca de um jeito que não dá para tirar (a propriedade fica sempre true)
      ['v-locked', 'v-drm'].forEach(function (id) {
        Object.defineProperty(document.getElementById(id), 'disablePictureInPicture', { get: function () { return true; }, set: function () {} });
      });
      window.pageSaw = [];
      document.getElementById('v-main').addEventListener('click', function () { window.pageSaw.push('click no vídeo'); });
      window.addEventListener('message', function (e) { window.pageSaw.push('msg'); });
    </script></body>`,
  'p1.test/frame-a': `<!doctype html><body style="margin:0">${VIDEO('v-same', 480, 270, 'data-playing data-vw="960" data-vh="540"')}</body>`,
  'ext.test/frame-b': `<!doctype html><title>quadro de fora</title><body style="margin:0">
    ${VIDEO('v-cross', 480, 240, 'data-playing data-vw="1920" data-vh="1080"')}
    <iframe id="deep" src="https://deep.test/frame-c" style="width:300px;height:160px;border:0;display:block"></iframe></body>`,
  'deep.test/frame-c': `<!doctype html><body style="margin:0">${VIDEO('v-deep', 280, 150, 'data-playing data-vw="640" data-vh="360"')}</body>`,
  'nopip.test/': `<!doctype html><title>quadro proibido</title><body style="margin:0">${VIDEO('v-nopip', 400, 220, 'data-playing data-vw="800" data-vh="450"')}</body>`,
  'empty.test/': `<!doctype html><title>sem vídeo</title><p>nada aqui</p>`,
  'allow.test/': `<!doctype html><title>quadros</title><body>
    <iframe id="a1" src="https://empty.test/"></iframe>
    <iframe id="a2" src="https://empty.test/" allow="fullscreen; picture-in-picture 'none'"></iframe>
    <iframe id="a3" src="https://empty.test/" allow="autoplay; encrypted-media"></iframe>
    <div id="caixa"></div></body>`,
  'extra.test/': `<!doctype html><title>extra</title><body style="margin:0">
    ${VIDEO('v-fight', 420, 230, 'data-playing data-vw="800" data-vh="450" aria-label="fight"')}
    ${VIDEO('v-drm-no', 410, 225, 'data-playing data-drm data-refuse data-vw="800" data-vh="450" aria-label="drm"')}
    ${VIDEO('v-late', 400, 220, 'src="data:video/webm;base64,AAAA" data-late data-vw="800" data-vh="450" aria-label="late"')}
    <script>
      // um site que recoloca a marca na hora e faz as duas primeiras remoções não pegarem
      var fight = document.getElementById('v-fight'), real = fight.removeAttribute;
      window.__removeCalls = 0;
      fight.removeAttribute = function (name) {
        if (/disablepictureinpicture/i.test(name) && window.__removeCalls++ < 2) return;
        return real.call(this, name);
      };
      Object.defineProperty(fight, 'disablePictureInPicture', { get: function () { return this.hasAttribute('disablepictureinpicture'); }, set: function () {} });
      setTimeout(function () { fight.setAttribute('disablepictureinpicture', ''); }, 60);
      // um vídeo que só fica pronto quando a página manda
      window.__metaReady = function () {
        var late = document.getElementById('v-late');
        late.setAttribute('data-playing', '');
        late.dispatchEvent(new Event('loadedmetadata'));
      };
    </script></body>`,
};

let failures = 0;
async function step(name, fn) {
  try { await fn(); console.log('  ok   ' + name); }
  catch (error) { failures++; console.log('  FALHOU  ' + name + '\n         ' + String(error.message || error).split('\n').join('\n         ')); }
}

(async () => {
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1000, height: 700 } });
  await context.addInitScript({ content: STUBS + '\n' + agent });
  await context.route('**/*', route => {
    const url = new URL(route.request().url());
    const body = PAGES[url.hostname + url.pathname];
    if (body) return route.fulfill({ contentType: 'text/html; charset=utf-8', body });
    return route.fulfill({ status: 404, body: '' });
  });
  const page = await context.newPage();
  const messages = [];
  await page.exposeFunction('__ipc', message => messages.push(message));
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));

  let counter = 0;
  const nextToken = () => `senha${++counter}`;
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
  async function reply(token, kind, timeout = 4000) {
    const prefix = `pluma-pip\t${token}\t${kind}\t`;
    const until = Date.now() + timeout;
    while (Date.now() < until) {
      const found = messages.find(m => m.startsWith(prefix));
      if (found) return JSON.parse(found.slice(prefix.length));
      await sleep(25);
    }
    return null;
  }
  async function scan() {
    const token = nextToken();
    await page.evaluate(t => window.__plumaPip.scan(t), token);
    return { token, result: await reply(token, 'scan') };
  }
  const log = async () => {
    const all = [];
    for (const frame of page.frames()) all.push(...await frame.evaluate(() => window.__pipLog.splice(0)));
    return all;
  };

  await page.goto('https://p1.test/');
  await page.waitForTimeout(300);

  let found;
  await step('o botão acha os vídeos da página e dos quadros, os que tocam primeiro', async () => {
    found = await scan();
    const names = found.result.items.map(i => i.t + '|' + i.f + '|' + i.p.join('.') + '|' + i.i);
    assert.equal(found.result.items.length, 8, JSON.stringify(found.result.items));
    // tocando primeiro; entre os que tocam, o maior primeiro (main 640x360, same 480x270, cross 480x240, off 400x220,
    // locked 360x200, drm 340x190, deep 280x150); os vídeos que o site marcou como proibidos entram na lista também
    assert.deepEqual(found.result.items.map(i => i.on), [true, true, true, true, true, true, true, false]);
    assert.equal(found.result.items[0].t, 'Vídeo principal');
    assert.deepEqual([found.result.items[0].w, found.result.items[0].h], [1280, 720], 'tamanho do vídeo, não da caixa');
    assert.deepEqual(found.result.items[1].p, [0], 'quadro do mesmo site');
    assert.equal(found.result.items[2].f, 'ext.test', 'quadro de outro site');
    assert.deepEqual(found.result.items[2].p, [1]);
    assert.deepEqual(found.result.items[6].p, [1, 0], 'quadro dentro de quadro');
    assert.equal(found.result.items[7].on, false, 'o pausado vem por último');
    assert.equal(found.result.off, 0, 'vídeo marcado pelo site como proibido continua na lista: a marca sai na hora de flutuar');
    assert.ok(names.every(n => !n.includes('v-tiny')), 'vídeo pequeno demais não entra');
    assert.deepEqual(errors, []);
  });

  await step('sem pedido do navegador, nada acontece (nem clique nem mensagem forjada)', async () => {
    await page.mouse.click(300, 100);
    await page.evaluate(() => { window.postMessage({ pluma: 'pip', type: 'scan', token: 'forjada', path: [] }, '*'); });
    await page.evaluate(() => { window.postMessage({ pluma: 'pip', type: 'found', token: 'forjada', items: [{ p: [], i: 0 }], off: 0, frames: 0 }, '*'); });
    await page.waitForTimeout(200);
    assert.deepEqual(await log(), []);
    assert.equal(messages.filter(m => m.includes('forjada')).length, 0);
  });

  async function floatVia(item, expectedLog) {
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [token, item.p, item.i]);
    const ready = await reply(token, 'ready');
    assert.ok(ready, 'o navegador recebe a posição');
    assert.ok(ready.w >= 16 && ready.h >= 16);
    assert.ok(ready.x >= 0 && ready.y >= 0 && ready.x + ready.w <= 1000 && ready.y + ready.h <= 700, 'dentro da janela: ' + JSON.stringify(ready));
    await page.mouse.click(ready.x + ready.w / 2, ready.y + ready.h / 2);
    const done = await reply(token, 'done');
    assert.deepEqual(done, { ok: true, why: 'enter' });
    assert.deepEqual(await log(), [].concat(expectedLog));
    return token;
  }

  await step('arma o vídeo da página: o clique do navegador faz flutuar e a página não vê o clique', async () => {
    await page.evaluate(() => { window.scrollTo(0, 0); window.__seen.length = 0; window.pageSaw.length = 0; });
    await floatVia(found.result.items[0], 'flutuou: v-main');
    assert.deepEqual(await page.evaluate(() => window.__seen), [], 'a página não recebeu mouse nem clique');
    assert.deepEqual((await page.evaluate(() => window.pageSaw)).filter(x => x !== 'msg'), []);
    // depois do clique ninguém mais fica de olho: um clique comum chega normal à página
    await page.mouse.click(300, 100);
    assert.ok((await page.evaluate(() => window.__seen)).some(s => s.startsWith('click')), 'cliques voltam ao normal');
    assert.deepEqual(await log(), []);
  });

  await step('de novo no mesmo vídeo: sai do modo flutuante', async () => {
    const fresh = (await scan()).result.items[0];
    assert.equal(fresh.pip, true);
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [token, fresh.p, fresh.i]);
    const ready = await reply(token, 'ready');
    await page.mouse.click(ready.x + ready.w / 2, ready.y + ready.h / 2);
    assert.deepEqual(await reply(token, 'done'), { ok: true, why: 'exit' });
    assert.deepEqual(await log(), ['saiu']);
  });

  await step('vídeo dentro de quadro do mesmo site (rolando a página até ele)', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    await floatVia(found.result.items[1], 'flutuou: v-same');
  });

  await step('vídeo dentro de quadro de OUTRO site, longe na página', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    await floatVia(found.result.items[2], 'flutuou: v-cross');
  });

  await step('vídeo num quadro dentro de outro quadro de outro site', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    await floatVia(found.result.items[6], 'flutuou: v-deep');
  });

  await step('vídeo parado também pode ser escolhido', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    await floatVia(found.result.items[7], 'flutuou: v-paused');
  });

  await step('vídeo que o site marcou como proibido: a marca sai e ele flutua', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    // a vigia do Pluma já tirou a marca quando a página carregou (e a tiraria de novo se o site a recolocasse)
    assert.equal(await page.evaluate(() => document.getElementById('v-off').hasAttribute('disablepictureinpicture')), false);
    await page.evaluate(() => document.getElementById('v-off').setAttribute('disablepictureinpicture', ''));
    await floatVia(found.result.items[3], 'flutuou: v-off');
    assert.equal(await page.evaluate(() => document.getElementById('v-off').hasAttribute('disablepictureinpicture')), false, 'a marca foi tirada');
  });

  await step('o motor recusa o vídeo mesmo sem a marca, vídeo sem proteção: flutua uma cópia ao vivo e o som fica na página', async () => {
    await page.evaluate(() => {
      window.scrollTo(0, 0);
      window.__paused = 0;
      document.getElementById('v-locked').pause = function () { window.__paused++; };
    });
    await floatVia(found.result.items[4], ['recusou: v-locked', 'flutuou: cópia']);
    const state = await page.evaluate(() => {
      const copy = [...document.querySelectorAll('video')].find(v => v.srcObject);
      const info = { copy: !!copy, copyMuted: copy.muted, originalMuted: document.getElementById('v-locked').muted };
      copy.dispatchEvent(new Event('pause'));
      info.paused = window.__paused;
      return info;
    });
    assert.deepEqual(state, { copy: true, copyMuted: true, originalMuted: false, paused: 1 }, 'pausar na janelinha pausa o vídeo da página');
    await page.evaluate(() => document.exitPictureInPicture());
    await log();
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('video')].filter(v => v.srcObject).length), 0, 'a cópia some quando a janelinha fecha');
  });

  await step('vídeo protegido (DRM) com a marca e a propriedade mentirosa do site: flutua pelo próprio navegador, sem cópia', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    assert.equal(await page.evaluate(() => document.getElementById('v-drm').disablePictureInPicture), true, 'o site mente na propriedade');
    await floatVia(found.result.items[5], 'flutuou: v-drm');
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('video')].filter(v => v.srcObject).length), 0, 'nenhuma cópia: DRM não é copiado');
    await page.evaluate(() => document.exitPictureInPicture());
    await log();
  });

  await step('armado e ninguém clica: expira, sem flutuar e sem deixar a página presa', async () => {
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [token, found.result.items[0].p, found.result.items[0].i]);
    assert.ok(await reply(token, 'ready'));
    const done = await reply(token, 'done', 6000);
    assert.deepEqual(done, { ok: false, why: 'timeout' });
    assert.deepEqual(await log(), []);
    await page.evaluate(() => { window.__seen.length = 0; });
    await page.mouse.click(300, 100);
    assert.ok((await page.evaluate(() => window.__seen)).length > 0, 'a página voltou a receber cliques');
  });

  await step('clique inventado pela própria página não faz nada (só clique de verdade conta)', async () => {
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [token, found.result.items[0].p, found.result.items[0].i]);
    assert.ok(await reply(token, 'ready'));
    await page.evaluate(() => {
      const v = document.getElementById('v-main');
      for (const type of ['mousedown', 'mouseup', 'click']) v.dispatchEvent(new MouseEvent(type, { bubbles: true }));
    });
    await page.waitForTimeout(150);
    assert.deepEqual(await log(), []);
    assert.deepEqual(await reply(token, 'done', 6000), { ok: false, why: 'timeout' });
  });

  await step('vídeo que sumiu: avisa em vez de ficar esperando', async () => {
    const token = nextToken();
    await page.evaluate(t => window.__plumaPip.arm(t, [], 99), token);
    assert.deepEqual(await reply(token, 'done'), { ok: false, why: 'missing' });
    const other = nextToken();
    await page.evaluate(t => window.__plumaPip.arm(t, [7], 0), other);
    assert.deepEqual(await reply(other, 'done'), { ok: false, why: 'missing' });
  });

  await step('plano B: o botão "Flutuar este vídeo" sobre o vídeo, em quadro de outro site', async () => {
    await page.evaluate(() => window.scrollTo(0, 0));
    // (o passo anterior deixou esse vídeo flutuando; sai dele para começar do zero)
    await page.frames().find(f => f.url().includes('frame-b')).evaluate(() => document.exitPictureInPicture());
    await log();
    const item = found.result.items[2];
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.fallback(t, p, i), [token, item.p, item.i]);
    await page.waitForTimeout(500);
    const box = await page.frames().find(f => f.url().includes('frame-b')).locator('#v-cross').boundingBox();
    assert.ok(box, 'o vídeo está na tela');
    // o botão fica no meio do vídeo
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    assert.deepEqual(await reply(token, 'done'), { ok: true, why: 'enter' });
    assert.deepEqual(await log(), ['flutuou: v-cross']);
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    assert.deepEqual(await log(), [], 'o botão some depois de usado');
  });

  await step('quadro em que o site proíbe PiP por política de permissões: contado como proibido', async () => {
    const other = await context.newPage();
    await other.exposeFunction('__ipc', m => messages.push(m));
    await other.goto('https://nopip.test/');
    const token = nextToken();
    await other.evaluate(t => window.__plumaPip.scan(t), token);
    assert.deepEqual(await reply(token, 'scan'), { items: [], off: 1 });
    await other.close();
  });

  await step('vigia: o site recoloca a marca do vídeo e ela sai de novo; um site que briga sem parar não trava a página', async () => {
    await page.goto('https://p1.test/');
    await page.evaluate(() => {
      const v = document.getElementById('v-main');
      v.setAttribute('disablepictureinpicture', '');
    });
    await page.waitForTimeout(80);
    assert.equal(await page.evaluate(() => document.getElementById('v-main').hasAttribute('disablepictureinpicture')), false, 'a vigia tirou a marca');
    // um site que recoloca a marca toda vez que ela sai (briga sem fim)
    await page.evaluate(() => {
      const v = document.getElementById('v-tiny');
      window.__fights = 0;
      new MutationObserver(() => { if (!v.hasAttribute('disablepictureinpicture')) { window.__fights++; v.setAttribute('disablepictureinpicture', ''); } })
        .observe(v, { attributes: true, attributeFilter: ['disablepictureinpicture'] });
      v.setAttribute('disablepictureinpicture', '');
    });
    await page.waitForTimeout(300);
    const fights = await page.evaluate(() => window.__fights);
    assert.ok(fights > 3 && fights < 60, 'a vigia desiste depois de um número de tentativas: ' + fights);
    const alive = await Promise.race([page.evaluate(() => 1 + 1), new Promise(r => setTimeout(() => r('travou'), 4000))]);
    assert.equal(alive, 2, 'a página continua respondendo');
  });

  await step('quadros: o Pluma põe picture-in-picture no allow dos quadros que a página cria, mesmo os criados depois', async () => {
    const extra = await context.newPage();
    await extra.exposeFunction('__ipc', m => messages.push(m));
    await extra.goto('https://allow.test/');
    await extra.evaluate(() => {
      const mk = (id, allow) => {
        const f = document.createElement('iframe');
        f.id = id; f.src = 'https://empty.test/'; if (allow !== null) f.setAttribute('allow', allow);
        document.body.appendChild(f);
      };
      mk('a4', null);
      document.getElementById('caixa').innerHTML = '<iframe id="a5" src="https://empty.test/"></iframe>';
      document.getElementById('a1').setAttribute('allow', "picture-in-picture 'none'");   // o site tenta proibir de novo
    });
    await extra.waitForTimeout(150);
    const allows = await extra.evaluate(() => Object.fromEntries([...document.querySelectorAll('iframe')].map(f => [f.id, f.getAttribute('allow')])));
    assert.deepEqual(allows, {
      a1: 'picture-in-picture *',
      a2: 'fullscreen; picture-in-picture *',
      a3: 'autoplay; encrypted-media; picture-in-picture *',
      a4: 'picture-in-picture *',
      a5: 'picture-in-picture *',
    });
    await extra.close();
  });

  const extraPage = 'https://extra.test/';
  await step('tentativas: marca que o site recoloca na hora, vídeo que ainda não carregou e vídeo protegido que o motor recusa', async () => {
    await page.goto(extraPage);
    await page.waitForTimeout(250);
    const list = (await scan()).result.items;
    const by = name => list.find(i => i.t === name);
    assert.equal(list.length, 3, JSON.stringify(list));

    // 1. o site briga: as duas primeiras tentativas de tirar a marca não pegam; o Pluma tenta de novo
    await floatVia(by('fight'), ['recusou: v-fight', 'flutuou: v-fight']);
    await page.evaluate(() => document.exitPictureInPicture());
    await log();
    assert.equal(await page.evaluate(() => window.__removeCalls >= 2), true, 'precisou de mais de uma tentativa');

    // 2. o vídeo ainda não tem imagem: espera carregar e tenta de novo
    const late = by('late');
    const token = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [token, late.p, late.i]);
    const ready = await reply(token, 'ready');
    await page.mouse.click(ready.x + ready.w / 2, ready.y + ready.h / 2);
    await page.waitForTimeout(250);
    assert.equal(await reply(token, 'done', 300), null, 'ainda esperando o vídeo carregar');
    await page.evaluate(() => window.__metaReady());
    assert.deepEqual(await reply(token, 'done'), { ok: true, why: 'enter' });
    assert.ok((await log()).includes('flutuou: v-late'));
    await page.evaluate(() => document.exitPictureInPicture());
    await log();

    // 3. protegido (DRM) e o motor recusa: o motivo vem inteiro, sem cópia
    const drm = by('drm');
    const t3 = nextToken();
    await page.evaluate(([t, p, i]) => window.__plumaPip.arm(t, p, i), [t3, drm.p, drm.i]);
    const r3 = await reply(t3, 'ready');
    await page.mouse.click(r3.x + r3.w / 2, r3.y + r3.h / 2);
    assert.deepEqual(await reply(t3, 'done'), { ok: false, why: 'drmInvalidStateError' });
    assert.equal(await page.evaluate(() => [...document.querySelectorAll('video')].filter(v => v.srcObject).length), 0, 'DRM nunca vira cópia');
    await log();
  });

  await step('página sem vídeo: lista vazia, sem erro', async () => {
    const other = await context.newPage();
    await other.exposeFunction('__ipc', m => messages.push(m));
    await other.goto('https://empty.test/');
    const token = nextToken();
    await other.evaluate(t => window.__plumaPip.scan(t), token);
    assert.deepEqual(await reply(token, 'scan'), { items: [], off: 0 });
    await other.close();
  });

  await step('o texto que volta nunca tem tabulação ou quebra de linha que confunda o navegador', async () => {
    const lines = messages.filter(m => m.startsWith('pluma-pip\t'));
    assert.ok(lines.length > 5);
    for (const line of lines) {
      const parts = line.split('\t');
      assert.equal(parts.length, 4, line);
      assert.doesNotThrow(() => JSON.parse(parts[3]));
    }
  });

  assert.deepEqual(errors, []);
  await browser.close();
  console.log(failures ? `\n${failures} FALHA(S)` : '\nTUDO CERTO (PiP)');
  process.exit(failures ? 1 : 0);
})().catch(error => { console.error(error); process.exit(1); });
