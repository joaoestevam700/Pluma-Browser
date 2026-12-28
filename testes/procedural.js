// Teste em Chromium dos filtros "procedurais" (:has-text, :upward, :xpath, :remove, :style...).
// O script é o que o núcleo em Rust monta para a página (o mesmo que o Pluma roda nela).
//
//   cargo build --release --manifest-path core/Cargo.toml
//   node testes/procedural.js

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
  'site.test##div.aviso:has-text(cookies)',
  'site.test##div.aviso2:has-text(/ACEITAR\\s+TUDO/i)',
  'site.test##span.fecha:upward(2)',
  'site.test##a.fechar:upward(div.caixa)',
  'site.test##body:style(overflow: auto !important; background: url(javascript:alert(1)))',
  'site.test##div.pop:has-text(Aceitar):remove()',
  'site.test##:xpath(//div[@id="alvo-xpath"])',
  'site.test##section.lista:xpath(./p[2])',
  'site.test##div.fixa:matches-css(position: fixed)',
  'site.test##div.grande:min-text-length(30)',
  'site.test##div.ad:matches-attr("data-ad"="1")',
  'site.test##div.tardio:has-text(assine)',
  'site.test##body:has-text(texto)',
  'site.test##div.livre:has-text(oi)',
  'site.test#@#div.livre:has-text(oi)',
  'site.test##div.xss:has-text(<img src=x onerror=window.pwned=1>)',
  'site.test##div.nada:has-text(isto nao existe)',
  'site.test##div.vazio:others()',
].join('\\n');

const PAGE = `<!doctype html><title>site</title><body style="overflow:hidden;margin:0">
<div id="a1" class="aviso">Usamos cookies para melhorar</div>
<div id="a2" class="aviso">Outro aviso sem a palavra</div>
<div id="b1" class="aviso2">Aceitar   tudo</div>
<div id="b2" class="aviso2">Recusar</div>
<div class="caixa" id="c1"><div id="c1i"><span class="fecha">x</span></div></div>
<div class="caixa" id="c2"><p><a class="fechar" href="#">fechar</a></p></div>
<div class="pop" id="p1">Aceitar os termos</div><div class="pop" id="p2">Recusar</div>
<div id="alvo-xpath">alvo</div><div id="fora-xpath">fora</div>
<section class="lista"><p id="l1">um</p><p id="l2">dois</p></section>
<div class="fixa" id="f1" style="position:fixed;top:0;right:0">fixa</div>
<div class="fixa" id="f2" style="position:static">estatica</div>
<div class="grande" id="g1">texto bem comprido com mais de trinta caracteres</div><div class="grande" id="g2">curto</div>
<div class="ad" id="ad1" data-ad="1">anuncio</div><div class="ad" id="ad2" data-ad="0">normal</div>
<div class="livre" id="liv">oi</div>
<div class="xss" id="xss"></div>
<div class="nada" id="nada">nada</div>
<p id="texto">texto da página</p>
<script>
  document.getElementById('xss').textContent = 'a <img src=x onerror=window.pwned=1> b';
  setTimeout(function () {
    var d = document.createElement('div'); d.className = 'tardio'; d.id = 'tardio'; d.textContent = 'assine já';
    document.body.appendChild(d);
    var e = document.createElement('div'); e.className = 'aviso'; e.id = 'tardio2'; e.textContent = 'cookies de novo';
    document.body.appendChild(e);
  }, 400);
</script></body>`;

let failures = 0;
async function step(name, fn) {
  try { await fn(); console.log('  ok   ' + name); }
  catch (error) { failures++; console.log('  FALHOU  ' + name + '\n         ' + String(error.message || error).split('\n').join('\n         ')); }
}

(async () => {
  await ask('add-list', LIST);
  await ask('start');
  await ask('cmd', 'go\thttps://site.test/');
  await ask('navigating', 'https://site.test/', '1');
  const reply = await ask('loaded', '', '1');
  const cosmetic = reply.effects.map(e => e).find(e => e.t === 'cosmetic');
  assert.ok(cosmetic && cosmetic.script.includes('__plumaProcedural'), 'o núcleo entrega o script procedural');

  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 800, height: 600 } });
  const page = await context.newPage();
  await page.route('https://site.test/**', route => route.fulfill({ status: 200, contentType: 'text/html; charset=utf-8', body: PAGE }));
  await page.goto('https://site.test/');
  await page.evaluate(script => { (0, eval)(script); }, cosmetic.script);
  await page.waitForTimeout(100);
  const hidden = id => page.evaluate(i => { const el = document.getElementById(i); return !el || getComputedStyle(el).display === 'none'; }, id);
  const exists = id => page.evaluate(i => !!document.getElementById(i), id);

  await step(':has-text: só esconde quem tem o texto', async () => {
    assert.equal(await hidden('a1'), true);
    assert.equal(await hidden('a2'), false);
  });
  await step(':has-text com expressão regular, sem diferenciar maiúsculas', async () => {
    assert.equal(await hidden('b1'), true);
    assert.equal(await hidden('b2'), false);
  });
  await step(':upward com número e com seletor', async () => {
    assert.equal(await hidden('c1'), true, 'dois níveis acima do span');
    assert.equal(await hidden('c2'), true, 'o .caixa mais próximo do link');
  });
  await step(':remove() tira o elemento da página', async () => {
    assert.equal(await exists('p1'), false);
    assert.equal(await exists('p2'), true);
  });
  await step(':style() muda só o que é seguro (url() e javascript: são descartados)', async () => {
    const r = await page.evaluate(() => ({ o: document.body.style.overflow, b: document.body.style.background, bg: document.body.style.backgroundImage }));
    assert.equal(r.o, 'auto');
    assert.equal(r.b, '');
    assert.equal(r.bg, '');
  });
  await step(':xpath no documento e relativo ao elemento', async () => {
    assert.equal(await hidden('alvo-xpath'), true);
    assert.equal(await hidden('fora-xpath'), false);
    assert.equal(await hidden('l2'), true);
    assert.equal(await hidden('l1'), false);
  });
  await step(':matches-css', async () => {
    assert.equal(await hidden('f1'), true);
    assert.equal(await hidden('f2'), false);
  });
  await step(':min-text-length', async () => {
    assert.equal(await hidden('g1'), true);
    assert.equal(await hidden('g2'), false);
  });
  await step(':matches-attr', async () => {
    assert.equal(await hidden('ad1'), true);
    assert.equal(await hidden('ad2'), false);
  });
  await step('elementos que aparecem depois também são tratados', async () => {
    await page.waitForTimeout(900);
    assert.equal(await hidden('tardio'), true);
    assert.equal(await hidden('tardio2'), true);
  });
  await step('nunca esconde a página inteira; exceções e regras sem efeito não mexem em nada', async () => {
    assert.equal(await hidden('texto'), false);
    assert.equal(await page.evaluate(() => getComputedStyle(document.body).display !== 'none'), true);
    assert.equal(await hidden('liv'), false, 'regra com exceção do site');
    assert.equal(await hidden('nada'), false);
  });
  await step('texto de lista nunca vira código', async () => {
    assert.equal(await page.evaluate(() => window.pwned), undefined);
    assert.equal(await hidden('xss'), true, 'o texto da regra é só texto, e casa com o da página');
  });

  await step('o script não quebra uma página sem nada para esconder, nem rodando duas vezes', async () => {
    await page.evaluate(script => { (0, eval)(script); }, cosmetic.script);
    const empty = await context.newPage();
    await empty.route('https://site.test/**', route => route.fulfill({ status: 200, contentType: 'text/html', body: '<title>vazia</title><p>oi</p>' }));
    await empty.goto('https://site.test/vazia');
    const errors = [];
    empty.on('pageerror', e => errors.push(String(e)));
    await empty.evaluate(script => { (0, eval)(script); }, cosmetic.script);
    await empty.waitForTimeout(400);
    assert.deepEqual(errors, []);
    await empty.close();
  });

  await browser.close();
  sim.kill();
  console.log(failures ? `\n${failures} FALHA(S)` : '\nTUDO CERTO (procedural)');
  process.exit(failures ? 1 : 0);
})().catch(error => { console.error(error); sim.kill(); process.exit(1); });
