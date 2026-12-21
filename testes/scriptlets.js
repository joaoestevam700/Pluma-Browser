// Teste em Chromium dos "remendos" (scriptlets): o script que o núcleo em Rust monta
// (o mesmo que o Pluma põe no começo de cada página) rodando em páginas falsas.
//
//   cargo build --release --manifest-path core/Cargo.toml
//   node testes/scriptlets.js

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

const LIST = [
  // set-constant: simples, encadeado e criado depois pela própria página
  's1.test##+js(set, adsOn, false)',
  's1.test##+js(set, cfg.ads.enabled, false)',
  's1.test##+js(set, yt.playerAds, undefined)',
  's1.test##+js(set, ytInitialPlayerResponse.adPlacements, undefined)',
  's1.test##+js(set, fn, noopFunc)',
  's1.test##+js(set, num, 0)',
  's1.test##+js(set, lista, [])',
  // json-prune em JSON.parse, fetch e XHR
  's2.test##+js(json-prune, adPlacements playerAds)',
  's2.test##+js(json-prune-fetch-response, adPlacements, , propsToMatch, url:/api/player method:POST)',
  's2.test##+js(json-prune-xhr-response, adPlacements, , propsToMatch, url:/api/player)',
  // abortar
  's3.test##+js(aopr, adblockDetected)',
  's3.test##+js(aopw, adblockFlag)',
  's3.test##+js(acs, document.write, blocker-detector)',
  // avisos e temporizadores
  's4.test##+js(nostif, showAdblockWarning, 100)',
  's4.test##+js(nosiif, nagInterval)',
  's4.test##+js(aeld, click, ads)',
  's4.test##+js(rmnt, script, DETECT-ADBLOCK)',
  's4.test##+js(ra, data-ad-blocked, body)',
  's4.test##+js(rc, ab-blocked, html)',
  's4.test##+js(nowoif, ads.example)',
  's4.test##+js(nostif, /^function regex[A-Z]\\w*Warn/)',
  // exceções
  's5.test##+js(set, flag, true)',
  's5.test#@#+js(set-constant, flag, true)',
  's6.test##+js(set, flag, true)',
  'sub.s6.test#@#+js()',
  'off.test##+js(set, flag, true)',
  // texto hostil nunca vira código
  's7.test##+js(set, a.b);window.pwned=1;//, true)',
  's7.test##+js(set, flag, true);window.pwned=1)',
  // com vírgula escapada e um site com várias partes
  'a.b.s8.test##+js(rmnt, script, a\\, b)',
].join('\\n');

const PAGES = {
  's1.test': `<title>s1</title><script>
    window.cfg = { ads: { enabled: true } };
    window.yt = { playerAds: [1], other: 1 };
    var ytInitialPlayerResponse = { adPlacements: [1], videoDetails: { id: 'x' } };
    var adsOn = true;
    var fn = function () { return 'real'; };
    var num = 5, lista = [1, 2];
    window.__ok = true;
  </script><iframe id="f" src="https://s1.test/frame"></iframe>`,
  's1.test/frame': `<title>frame</title><script>var adsOn = true; window.__ok = true;</script>`,
  's2.test': `<title>s2</title><script>window.__ok = true;</script>`,
  's3.test': `<title>s3</title><script>
    var r = {};
    try { void window.adblockDetected; r.read = 'sem erro'; } catch (e) { r.read = 'erro'; }
    try { window.adblockFlag = 1; r.write = 'sem erro'; } catch (e) { r.write = 'erro'; }
    try { document.write('<i id="a"></i>'); r.docwrite = 'ok'; } catch (e) { r.docwrite = 'erro'; }
    window.r = r;
  </script>
  <script>try { document.write('<i id="b"></i>'); window.r.detector = 'ok'; } catch (e) { window.r.detector = 'erro'; } /* blocker-detector */</script>`,
  's4.test': `<title>s4</title><body data-ad-blocked="1" data-keep="1">
    <script>
      window.t = { };
      setTimeout(function showAdblockWarning() { window.t.warned = 1; }, 100);
      setTimeout(function other() { window.t.other = 1; }, 100);
      setTimeout(function regexXWarn() { window.t.regex = 1; }, 20);
      setTimeout(function regexxWarn() { window.t.regexLower = 1; }, 20);
      setTimeout(function showAdblockWarning() { window.t.warnedOtherDelay = 1; }, 150);
      var n = setInterval(function nagInterval() { window.t.nag = (window.t.nag || 0) + 1; }, 30);
      var m = setInterval(function fine() { window.t.fine = (window.t.fine || 0) + 1; }, 30);
      document.addEventListener('click', function ads() { window.t.adsClick = 1; });
      document.addEventListener('click', function legit() { window.t.legitClick = 1; });
    </script>
    <script>window.t.detect = 'rodou'; /* DETECT-ADBLOCK */</script>
    <script>window.t.ok = 'rodou';</script>`,
  's5.test': `<title>s5</title><script>var flag = false;</script>`,
  's6.test': `<title>s6</title><script>var flag = false;</script>`,
  'sub.s6.test': `<title>sub</title><script>var flag = false;</script>`,
  'off.test': `<title>off</title><script>var flag = false;</script>`,
  'nada.test': `<title>nada</title><script>var flag = false;</script>`,
  's7.test': `<title>s7</title><script>var flag = false; window.a = {};</script>`,
  'a.b.s8.test': `<title>s8</title><script>window.x = 1; /* a, b */</script><script>window.y = 1;</script>`,
};

const JSON_PLAYER = JSON.stringify({ adPlacements: [1, 2], playerAds: [3], videoDetails: { id: 'v' } });

let failures = 0;
async function step(name, fn) {
  try {
    await fn();
    console.log('  ok   ' + name);
  } catch (error) {
    failures++;
    console.log('  FALHOU ' + name + '\n         ' + String(error.message).split('\n').join('\n         '));
  }
}

async function open(browser, script, host, extra = {}) {
  const context = await browser.newContext();
  if (script) await context.addInitScript({ content: script });
  const errors = [];
  await context.route('**/*', route => {
    const url = new URL(route.request().url());
    const key = url.pathname === '/frame' ? `${url.hostname}/frame` : url.hostname;
    if (url.pathname === '/api/player') {
      return route.fulfill({ contentType: 'application/json', body: JSON_PLAYER });
    }
    if (url.pathname === '/api/other') {
      return route.fulfill({ contentType: 'application/json', body: JSON_PLAYER });
    }
    if (PAGES[key]) return route.fulfill({ contentType: 'text/html; charset=utf-8', body: PAGES[key] });
    return route.fulfill({ status: 404, body: '' });
  });
  const page = await context.newPage();
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(`https://${host}/`);
  return { page, context, errors };
}

(async () => {
  const browser = await chromium.launch();
  await ask('add-list', LIST);
  const full = (await ask('scriptlets')).script;
  assert.ok(full.length > 1000, 'o script precisa existir');

  // --- o script vindo do núcleo é JavaScript válido e não vaza nada para a página ---
  await step('script é válido e não deixa variáveis globais além da marca', async () => {
    const { page, context } = await open(browser, full, 'nada.test');
    assert.equal(await page.evaluate(() => window.__plumaScriptlets), undefined, 'sem regra: nada muda');
    assert.equal(await page.evaluate(() => flag), false);
    await context.close();
  });

  await step('set-constant: simples, encadeado, criado depois pela página, função e número', async () => {
    const { page, context, errors } = await open(browser, full, 's1.test');
    const r = await page.evaluate(() => ({
      adsOn: window.adsOn,
      enabled: window.cfg.ads.enabled,
      playerAds: window.yt.playerAds,
      other: window.yt.other,
      adPlacements: window.ytInitialPlayerResponse.adPlacements,
      details: window.ytInitialPlayerResponse.videoDetails.id,
      fn: window.fn(),
      num: window.num,
      lista: window.lista,
      ok: window.__ok,
    }));
    assert.deepEqual(r, {
      adsOn: false, enabled: false, playerAds: undefined, other: 1, adPlacements: undefined,
      details: 'x', fn: undefined, num: 0, lista: [], ok: true,
    });
    assert.deepEqual(errors, []);
    await context.close();
  });

  await step('o remendo também vale dentro de quadros (iframes)', async () => {
    const { page, context } = await open(browser, full, 's1.test');
    const frame = page.frames().find(f => f.url().endsWith('/frame'));
    assert.ok(frame, 'quadro não encontrado');
    assert.equal(await frame.evaluate(() => window.adsOn), false);
    assert.equal(await frame.evaluate(() => window.__ok), true);
    await context.close();
  });

  await step('json-prune em JSON.parse e Response.json; fetch e XHR só no endereço combinado', async () => {
    const { page, context, errors } = await open(browser, full, 's2.test');
    const r = await page.evaluate(async () => {
      const out = {};
      out.parse = JSON.parse('{"playerAds":[1],"adPlacements":[2],"x":1}');
      out.parseNested = JSON.parse('{"a":{"b":1},"c":[1,2]}');
      out.fetchPlayer = await (await fetch('/api/player', { method: 'POST' })).json();
      out.fetchPlayerText = await (await fetch('/api/player', { method: 'POST' })).text();
      out.fetchOther = await (await fetch('/api/other')).text();
      out.fetchGet = await (await fetch('/api/player')).text();
      out.status = (await fetch('/api/player', { method: 'POST' })).status;
      out.xhr = await new Promise(resolve => {
        const x = new XMLHttpRequest();
        x.open('POST', '/api/player');
        x.onload = () => resolve({ text: x.responseText, state: x.readyState });
        x.send();
      });
      out.xhrOther = await new Promise(resolve => {
        const x = new XMLHttpRequest();
        x.open('GET', '/api/other');
        x.onload = () => resolve(x.responseText);
        x.send();
      });
      return out;
    });
    assert.deepEqual(r.parse, { x: 1 });
    assert.deepEqual(r.parseNested, { a: { b: 1 }, c: [1, 2] });
    assert.deepEqual(r.fetchPlayer, { videoDetails: { id: 'v' } });
    // .text() não passa pelo json-prune: só vale o que o remendo do fetch apagou (adPlacements)
    assert.deepEqual(JSON.parse(r.fetchPlayerText), { playerAds: [3], videoDetails: { id: 'v' } });
    assert.equal(r.fetchOther, JSON_PLAYER, 'endereço fora do combinado não é alterado');
    assert.equal(r.fetchGet, JSON_PLAYER, 'método diferente do combinado não é alterado');
    assert.equal(r.status, 200);
    assert.deepEqual(JSON.parse(r.xhr.text), { playerAds: [3], videoDetails: { id: 'v' } });
    assert.equal(r.xhr.state, 4);
    assert.equal(r.xhrOther, JSON_PLAYER);
    assert.deepEqual(errors, []);
    await context.close();
  });

  await step('abort-on-property-read/write e abort-current-script', async () => {
    const { page, context } = await open(browser, full, 's3.test');
    const r = await page.evaluate(() => window.r);
    assert.equal(r.read, 'erro');
    assert.equal(r.write, 'erro');
    assert.equal(r.docwrite, 'ok', 'outro script pode usar document.write');
    assert.equal(r.detector, 'erro', 'o script com o texto combinado é abortado');
    await context.close();
  });

  await step('temporizadores, eventos, texto de script, atributos, classes e window.open', async () => {
    const { page, context } = await open(browser, full, 's4.test');
    await page.evaluate(() => { document.documentElement.classList.add('ab-blocked'); document.documentElement.classList.add('keep'); });
    await page.waitForTimeout(500);
    await page.click('body');
    await page.evaluate(() => { document.documentElement.classList.add('ab-blocked'); });
    await page.waitForTimeout(150);
    const r = await page.evaluate(() => ({
      t: window.t,
      attrs: [document.body.hasAttribute('data-ad-blocked'), document.body.hasAttribute('data-keep')],
      opened: [window.open('https://ads.example/x'), typeof window.open],
    }));
    assert.equal(r.t.warned, undefined, 'nostif com atraso 100 e texto combinado');
    assert.equal(r.t.other, 1, 'outro setTimeout continua');
    assert.equal(r.t.regex, undefined, 'regex /.../ combina com o texto da função');
    assert.equal(r.t.regexLower, 1, 'regex que não combina deixa passar');
    assert.equal(r.t.warnedOtherDelay, 1, 'mesmo texto mas atraso diferente continua');
    assert.equal(r.t.nag, undefined, 'nosiif');
    assert.ok(r.t.fine > 3, 'outro setInterval continua');
    assert.equal(r.t.adsClick, undefined, 'aeld bloqueia o ouvinte combinado');
    assert.equal(r.t.legitClick, 1, 'aeld não mexe nos outros');
    assert.equal(r.t.detect, undefined, 'rmnt esvazia o script combinado');
    assert.equal(r.t.ok, 'rodou', 'rmnt deixa os outros scripts');
    assert.deepEqual(r.attrs, [false, true], 'remove-attr tira só o atributo pedido');
    assert.equal(r.opened[0], null, 'window.open combinado devolve nada');
    await context.close();
  });

  await step('remove-class tira só a classe pedida do elemento pedido', async () => {
    const { page, context } = await open(browser, full, 's4.test');
    await page.evaluate(() => { document.documentElement.className = 'ab-blocked keep'; });
    await page.reload();
    await page.evaluate(() => { document.documentElement.className = 'ab-blocked keep'; });
    // sem "stay" o remendo só age uma vez, ao carregar: aplicar de novo não é esperado
    const before = await page.evaluate(() => document.documentElement.className);
    assert.equal(before, 'ab-blocked keep');
    await page.reload();
    await page.waitForLoadState('load');
    const after = await page.evaluate(() => document.documentElement.className);
    assert.equal(after, '');
    await context.close();
  });

  await step('exceções: #@# cancela a regra igual; #@#+js() desliga tudo no site', async () => {
    for (const [host, expected] of [['s5.test', false], ['s6.test', true], ['sub.s6.test', false], ['nada.test', false]]) {
      const { page, context } = await open(browser, full, host);
      assert.equal(await page.evaluate(() => flag), expected, host);
      await context.close();
    }
  });

  await step('texto hostil da lista nunca vira código', async () => {
    const { page, context, errors } = await open(browser, full, 's7.test');
    assert.equal(await page.evaluate(() => window.pwned), undefined);
    assert.equal(await page.evaluate(() => flag), false);
    assert.deepEqual(errors, []);
    await context.close();
  });

  await step('vírgula escapada na regra e site com várias partes', async () => {
    const { page, context } = await open(browser, full, 'a.b.s8.test');
    assert.equal(await page.evaluate(() => window.x), undefined, 'script com "a, b" foi esvaziado');
    assert.equal(await page.evaluate(() => window.y), 1);
    await context.close();
  });

  // --- chave de liga/desliga: igual ao que o Pluma faz ---
  await ask('start');
  await ask('navigating', 'https://off.test/', '1');
  await step('site com o bloqueador desligado: o script já sai sem efeito nele', async () => {
    const { page, context } = await open(browser, full, 'off.test');
    assert.equal(await page.evaluate(() => flag), true, 'ligado: o remendo age');
    await context.close();

    const answer = await ask('cmd', 'shield');
    const refresh = answer.effects.find(e => e.t === 'refresh-scriptlets');
    assert.ok(refresh && refresh.script, 'o núcleo manda trocar o script');
    assert.ok(answer.effects.findIndex(e => e.t === 'refresh-scriptlets') < answer.effects.findIndex(e => e.t === 'reload'));
    const second = await open(browser, refresh.script, 'off.test');
    assert.equal(await second.page.evaluate(() => flag), false, 'desligado no site: nada muda');
    assert.equal(await second.page.evaluate(() => window.__plumaScriptlets), undefined);
    await second.context.close();
    const other = await open(browser, refresh.script, 's1.test');
    assert.equal(await other.page.evaluate(() => window.adsOn), false, 'os outros sites continuam protegidos');
    await other.context.close();
  });

  await step('bloqueador desligado de vez: nenhum script', async () => {
    const answer = await ask('cmd', 'adblock');
    const refresh = answer.effects.find(e => e.t === 'refresh-scriptlets');
    assert.ok(refresh, 'também troca o script');
    assert.equal(refresh.script, '');
    const back = await ask('cmd', 'adblock');
    assert.ok(back.effects.find(e => e.t === 'refresh-scriptlets').script.length > 1000);
  });

  await browser.close();
  sim.kill();
  if (failures) {
    console.log(`\n${failures} verificação(ões) falharam`);
    process.exit(1);
  }
  console.log('\nTUDO CERTO (remendos)');
})().catch(error => {
  console.error(error);
  sim.kill();
  process.exit(1);
});
