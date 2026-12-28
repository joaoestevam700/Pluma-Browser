// Teste em Chromium da "guarda": janelas que abrem sozinhas e avisos falsos de notificação.
// O script é o que o núcleo em Rust monta (o mesmo que o Pluma põe no começo de cada página e
// quadro); aqui ele roda em páginas falsas, com cliques de verdade (o Chromium marca como
// "do usuário", como o WebView2 faz).
//
//   cargo build --release --manifest-path core/Cargo.toml
//   node testes/guard.js

const { chromium } = require('playwright');
const { spawn } = require('child_process');
const readline = require('readline');
const path = require('path');
const assert = require('assert/strict');

const root = path.join(__dirname, '..');
const sim = spawn(path.join(root, 'core/target/release/sim'), [], { stdio: ['pipe', 'pipe', 'inherit'] });
const waiting = [];
readline.createInterface({ input: sim.stdout }).on('line', line => waiting.shift()(JSON.parse(line)));
const ask = (...parts) => new Promise(resolve => {
  waiting.push(resolve);
  sim.stdin.write(parts.join('\t') + '\n');
});

// Antes da guarda: um window.open de mentira que só anota o que "abriria de verdade".
const RECORDER = `window.__opened = []; window.open = function (url) { window.__opened.push(String(url)); return { real: true, closed: false }; };`;

const PAGES = {
  'pop.test/': `<title>pop</title><body style="margin:0;min-height:100vh">
    <button id="legit" onclick="window.open('https://login.test/oauth')">Entrar</button>
    <div id="pointer" style="cursor:pointer;width:120px;height:40px;background:#ccc" onclick="window.open('https://share.test/')">Compartilhar</div>
    <div id="plain" style="width:200px;height:60px;background:#eee;margin-top:20px">texto comum</div>
    <script>window.__ready = true;</script>`,
  // popunder: o site escuta cliques em qualquer lugar da página
  'under.test/': `<title>under</title><body style="margin:0;min-height:100vh"><p id="plain" style="padding:40px">texto</p>
    <script>document.addEventListener('click', function () { window.open('https://ad.test/under'); });</script>`,
  // camada invisível em tela cheia que abre a janela
  'overlay.test/': `<title>overlay</title><body style="margin:0"><p id="plain" style="padding:40px">texto</p>
    <div id="cover" style="position:fixed;left:0;top:0;width:100vw;height:100vh;opacity:0;cursor:pointer"></div>
    <script>document.getElementById('cover').addEventListener('click', function () { window.open('https://ad.test/cover'); });</script>`,
  // link invisível em tela cheia
  'link.test/': `<title>link</title><body style="margin:0"><p style="padding:40px">texto</p>
    <a id="cover" href="https://ad.test/link" target="_blank" style="position:fixed;left:0;top:0;width:100vw;height:100vh;opacity:0;display:block"></a>`,
  // link comum que o usuário clica de verdade
  'real-link.test/': `<title>real-link</title><body><a id="go" href="https://dest.test/" target="_blank" style="display:inline-block;padding:20px">Abrir</a>`,
  // scripts que clicam sozinhos em links / enviam formulários
  'script.test/': `<title>script</title><body style="margin:0;min-height:100vh"><button id="btn" style="margin:20px">botão</button>
    <script>
      window.auto = function () {
        var a = document.createElement('a'); a.href = 'https://ad.test/auto'; a.target = '_blank';
        document.body.appendChild(a); a.click();
        var f = document.createElement('form'); f.action = 'https://ad.test/form'; f.target = '_blank';
        document.body.appendChild(f); f.submit();
        a.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      };
      document.getElementById('btn').addEventListener('click', function () { window.auto(); });
    </script>`,
  'frames.test/': `<title>frames</title><body style="margin:0"><iframe id="f" src="https://inner.test/" style="width:300px;height:200px;border:0"></iframe>`,
  'inner.test/': `<title>inner</title><body style="margin:0"><button id="ib" style="margin:10px" onclick="window.open('https://pay.test/')">Pagar</button>
    <script>window.early = window.open('https://ad.test/frame');</script>`,
  'off.test/': `<title>off</title><body style="margin:0;min-height:100vh"><p id="plain" style="padding:40px">texto</p>
    <script>document.addEventListener('click', function () { window.open('https://ad.test/off'); });</script>`,
  'notify.test/': `<title>notify</title><body><script>window.__ready = true;</script>`
};

let failures = 0;
async function step(name, fn) {
  try {
    await fn();
    console.log('  ok   ' + name);
  } catch (error) {
    failures++;
    console.log('  FALHOU  ' + name + '\n         ' + String(error.message || error).split('\n').join('\n         '));
  }
}

(async () => {
  const guardScript = async () => (await ask('guard')).script;
  assert.notEqual(await guardScript(), '', 'a guarda vem ligada de fábrica');

  const browser = await chromium.launch();
  const open = async (url, script, { record = true } = {}) => {
    const context = await browser.newContext({ viewport: { width: 800, height: 600 } });
    await context.route('https://*.test/**', route => {
      const u = new URL(route.request().url());
      const body = PAGES[u.host + u.pathname];
      if (body === undefined) return route.fulfill({ status: 200, contentType: 'text/html', body: '<title>x</title>' });
      return route.fulfill({ status: 200, contentType: 'text/html; charset=utf-8', body });
    });
    if (record) await context.addInitScript(RECORDER);
    if (script) await context.addInitScript(script);
    const popups = [];
    context.on('page', p => popups.push(p));
    const page = await context.newPage();
    popups.length = 0;
    await page.goto(url);
    return { context, page, popups };
  };
  const opened = page => page.evaluate(() => window.__opened.slice());
  // O Playwright roda `evaluate` como se fosse um clique do usuário; para testar "sem clique" o
  // código vai pelo protocolo do Chromium, dizendo que não há gesto do usuário.
  const quietly = async (page, expression) => {
    const cdp = await page.context().newCDPSession(page);
    const { result, exceptionDetails } = await cdp.send('Runtime.evaluate', { expression, userGesture: false, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.text + ' ' + JSON.stringify(exceptionDetails.exception && exceptionDetails.exception.description));
    return result.value;
  };
  const settle = page => page.waitForTimeout(150);

  const script = await guardScript();

  await step('sem clique do usuário: nenhuma janela abre, e o site recebe uma janela de mentira', async () => {
    const { context, page } = await open('https://pop.test/', script);
    const result = await quietly(page, `(function () {
      var w = window.open('https://ad.test/x');
      w.location.href = 'https://ad.test/y'; w.document.write('x'); w.focus();
      return { closed: w.closed, got: typeof w };
    })()`);
    assert.deepEqual(await opened(page), []);
    assert.equal(result.closed, false);
    assert.equal(result.got, 'function');
    await context.close();
  });

  await step('clique de verdade num botão: a janela abre (login, pagamento, compartilhar)', async () => {
    const { context, page } = await open('https://pop.test/', script);
    await page.click('#legit');
    assert.deepEqual(await opened(page), ['https://login.test/oauth']);
    await page.click('#pointer');
    assert.deepEqual(await opened(page), ['https://login.test/oauth', 'https://share.test/']);
    await context.close();
  });

  await step('popunder: clicar numa área comum da página não abre nada', async () => {
    const { context, page } = await open('https://under.test/', script);
    await page.mouse.click(400, 400);
    await page.click('#plain');
    await page.mouse.click(5, 5);
    assert.deepEqual(await opened(page), []);
    await context.close();
  });

  await step('camada invisível em tela cheia: não abre', async () => {
    const { context, page } = await open('https://overlay.test/', script);
    await page.mouse.click(300, 300);
    await page.mouse.click(700, 500);
    assert.deepEqual(await opened(page), []);
    await context.close();
  });

  await step('link invisível em tela cheia: o clique não abre outra aba', async () => {
    const { context, page, popups } = await open('https://link.test/', script);
    await page.mouse.click(300, 300);
    await settle(page);
    assert.equal(popups.length, 0);
    assert.equal(await page.evaluate(() => window.__plumaGuardBlocked), 1);
    await context.close();
  });

  await step('link comum e visível: o clique do usuário abre a aba normalmente', async () => {
    const { context, page, popups } = await open('https://real-link.test/', script);
    const waitPopup = context.waitForEvent('page', { timeout: 3000 });
    await page.click('#go');
    const created = await waitPopup;
    assert.ok(created);
    await context.close();
    assert.equal(popups.length >= 1, true);
  });

  await step('script que cria link/formulário "_blank" e clica sozinho: bloqueado sem clique, e também no clique que não parece botão', async () => {
    const { context, page, popups } = await open('https://script.test/', script);
    await quietly(page, 'window.auto()');
    await settle(page);
    assert.equal(popups.length, 0, 'sem clique');
    assert.ok((await page.evaluate(() => window.__plumaGuardBlocked)) >= 3);
    await context.close();
  });

  await step('quadro de outro site: botão do próprio quadro abre; abrir sem clique não', async () => {
    const { context, page } = await open('https://frames.test/', script);
    const frame = page.frames().find(f => f.url().startsWith('https://inner.test'));
    assert.ok(frame, 'achou o quadro');
    assert.deepEqual(await frame.evaluate(() => window.__opened.slice()), [], 'o que o quadro tentou abrir ao carregar');
    assert.equal(await frame.evaluate(() => typeof window.early), 'function');
    await frame.click('#ib');
    assert.deepEqual(await frame.evaluate(() => window.__opened.slice()), ['https://pay.test/']);
    await context.close();
  });

  await step('site com o bloqueador desligado pelo usuário: nada é mexido', async () => {
    await ask('start');
    // o comando "shield" age no site da aba ativa: abre uma aba para off.test primeiro
    await ask('cmd', 'go\thttps://off.test/');
    await ask('navigating', 'https://off.test/', '1');
    await ask('cmd', 'shield');
    const off = await guardScript();
    assert.match(off, /\["off\.test"\]\);$/);
    const { context, page } = await open('https://off.test/', off);
    await page.mouse.click(400, 400);
    assert.deepEqual(await opened(page), ['https://ad.test/off']);
    await context.close();
    await ask('cmd', 'shield');
  });

  await step('opção "janelas" desligada: a guarda só cuida das notificações', async () => {
    await ask('cmd', 'popup-guard\t0');
    const only = await guardScript();
    assert.match(only, /\{"popups":false,"notifications":true,"track":\{/);
    const { context, page } = await open('https://under.test/', only);
    await page.mouse.click(400, 400);
    assert.deepEqual(await opened(page), ['https://ad.test/under']);
    await context.close();
    await ask('cmd', 'popup-guard\t1');
  });

  await step('avisos falsos: o site vê o pedido de notificação como já recusado', async () => {
    const { context, page } = await open('https://notify.test/', script);
    const r = await page.evaluate(async () => {
      const out = {};
      out.permission = Notification.permission;
      out.request = await Notification.requestPermission();
      let called = null;
      await Notification.requestPermission(v => { called = v; });
      out.callback = called;
      out.query = (await navigator.permissions.query({ name: 'notifications' })).state;
      out.other = (await navigator.permissions.query({ name: 'geolocation' })).state;
      try { await PushManager.prototype.subscribe.call({}); out.push = 'abriu'; } catch (e) { out.push = e.name; }
      return out;
    });
    assert.equal(r.permission, 'denied');
    assert.equal(r.request, 'denied');
    assert.equal(r.callback, 'denied');
    assert.equal(r.query, 'denied');
    assert.notEqual(r.other, 'denied', 'outras permissões continuam como estavam');
    assert.equal(r.push, 'NotAllowedError');
    await context.close();
  });

  await step('opção de notificações desligada: o Notification do navegador fica intocado', async () => {
    await ask('cmd', 'notifications\t0');
    const noNotify = await guardScript();
    assert.match(noNotify, /\{"popups":true,"notifications":false,"track":\{/);
    const { context, page } = await open('https://notify.test/', noNotify);
    const native = await page.evaluate(() => /native code/.test(Notification.requestPermission.toString()));
    assert.equal(native, true);
    await context.close();
    await ask('cmd', 'notifications\t1');
  });

  await step('endereço limpo: utm_ e fbclid somem do que a página enxerga, o resto fica', async () => {
    const { context, page } = await open('https://notify.test/?id=7&utm_source=x&fbclid=y&q=a+b#topo', script, { record: false });
    assert.equal(await page.evaluate(() => location.search + location.hash), '?id=7&q=a+b#topo');
    await context.close();
    const only = await open('https://notify.test/?utm_medium=m&gclid=1', script, { record: false });
    assert.equal(await only.page.evaluate(() => location.href), 'https://notify.test/');
    await only.context.close();
  });

  await step('endereço limpo: desligado, o endereço fica como veio', async () => {
    await ask('cmd', 'strip-tracking\t0');
    const noStrip = await guardScript();
    assert.match(noStrip, /"track":null/);
    const { context, page } = await open('https://notify.test/?utm_source=x', noStrip, { record: false });
    assert.equal(await page.evaluate(() => location.search), '?utm_source=x');
    await context.close();
    await ask('cmd', 'strip-tracking\t1');
  });

  await step('tudo desligado: sem script nenhum', async () => {
    await ask('cmd', 'popup-guard\t0');
    await ask('cmd', 'notifications\t0');
    await ask('cmd', 'strip-tracking\t0');
    assert.equal(await guardScript(), '');
    await ask('cmd', 'popup-guard\t1');
    await ask('cmd', 'notifications\t1');
    await ask('cmd', 'strip-tracking\t1');
    assert.notEqual(await guardScript(), '');
  });

  await browser.close();
  sim.kill();
  console.log(failures ? `\n${failures} FALHA(S)` : '\nTUDO CERTO (guarda)');
  process.exit(failures ? 1 : 0);
})().catch(error => {
  console.error(error);
  sim.kill();
  process.exit(1);
});
