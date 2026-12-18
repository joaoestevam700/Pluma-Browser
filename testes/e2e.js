// Teste de ponta a ponta em Chromium: a barra de verdade (ui/toolbar.html) conversando
// com o núcleo de verdade em Rust (binário "sim"), com páginas falsas servidas localmente.
// Ele faz o papel da parte do Windows, que não dá para rodar em Linux.
//
//   cargo build --release --manifest-path core/Cargo.toml
//   node testes/e2e.js [pasta-das-capturas]

const { chromium } = require('playwright');
const { spawn } = require('child_process');
const readline = require('readline');
const path = require('path');
const assert = require('assert/strict');

const root = path.join(__dirname, '..');
const shots = process.argv[2];

const sim = spawn(path.join(root, 'core/target/release/sim'), [], { stdio: ['pipe', 'pipe', 'inherit'] });
const waiting = [];
readline.createInterface({ input: sim.stdout }).on('line', line => waiting.shift()(JSON.parse(line)));
const ask = (...parts) => new Promise(resolve => {
  waiting.push(resolve);
  sim.stdin.write(parts.join('\t') + '\n');
});

const WIDTH = 1180, BAR = 84, PAGE = 596;
let browser, ui, state, visible;
const tabs = new Map();
const log = { allowed: [], blocked: [] };
const errors = [];

const NEWS = `<!doctype html><meta charset="utf-8"><title>Jornal Exemplo</title>
<style>body{margin:0;font:16px/1.6 system-ui;background:#fff;color:#222}
header{padding:18px 48px;border-bottom:3px solid #222;font:700 28px Georgia}
main{display:grid;grid-template-columns:1fr 280px;gap:32px;padding:24px 48px}
h1{font:700 30px/1.2 Georgia;margin:0 0 12px}
.adsbygoogle,.publicidade{display:block;background:#ffd400;border:3px dashed #c00;color:#c00;font-weight:700;text-align:center;padding:28px;margin:12px 0}</style>
<header>Jornal Exemplo <small style="font:13px system-ui;color:#777">(página de teste)</small></header>
<main><article><h1>Navegador leve abre página sem anúncios</h1>
<ins class="adsbygoogle">ANÚNCIO NO MEIO DO TEXTO</ins>
<p>Este texto é o conteúdo de verdade da página e precisa continuar visível.</p>
<p>Os blocos amarelos são anúncios falsos: com o bloqueador ligado eles somem.</p></article>
<aside><div class="publicidade">PROPAGANDA LATERAL</div></aside></main>
<script src="https://cdn.exemplo.com/app.js"></script>
<script src="https://googleads.g.doubleclick.net/tag.js"></script>
<img src="https://www.google-analytics.com/pixel.gif" alt="">`;

const HOSTILE = '<img src=x onerror="window.ipc.postMessage(\'new\')">';

function fake(url) {
  const html = (body, headers = {}) => ({ contentType: 'text/html; charset=utf-8', body, headers });
  if (url === 'https://noticias.exemplo.com/') return html(NEWS);
  if (url === 'https://csp.exemplo.com/') {
    return html('<title>CSP</title><ins class="adsbygoogle">anúncio</ins><p>ok</p>',
      { 'Content-Security-Policy': "default-src 'none'; style-src 'none'" });
  }
  if (url === 'https://titulo.exemplo.com/') {
    return html(`<title>${HOSTILE}</title><a id="link" target="_blank" href="https://noticias.exemplo.com/">abrir</a>`);
  }
  if (url.endsWith('.js')) {
    return { contentType: 'text/javascript', body: `(window.ran ||= []).push(${JSON.stringify(url)})` };
  }
  return { contentType: 'image/gif', body: Buffer.from('R0lGODlhAQABAAAAACw=', 'base64') };
}

async function send(...parts) {
  await apply(await ask(...parts));
}

async function createPage(id) {
  const page = await browser.newPage({ viewport: { width: WIDTH, height: PAGE }, deviceScaleFactor: 2 });
  const tab = { page, url: '' };
  tabs.set(id, tab);
  page.on('pageerror', e => errors.push(e.message));
  // Janelas abertas pela página (pop-ups) também são respondidas localmente.
  await page.context().route('**/*', route => route.fulfill(fake(route.request().url())));
  await page.route('**/*', async route => {
    const request = route.request();
    const url = request.url();
    if (request.isNavigationRequest() && request.frame() === page.mainFrame()) {
      tab.url = url;
      await send('navigating', url, id);
    } else {
      let kind = request.resourceType();
      if (kind === 'document') kind = 'subdocument';
      const { block } = await ask('block', tab.url, url, kind);
      if (block) {
        log.blocked.push(url);
        await send('blocked', '', id);
        return route.abort('blockedbyclient');
      }
    }
    log.allowed.push(url);
    return route.fulfill(fake(url));
  });
  const event = async (...parts) => { if (!page.isClosed()) await send(...parts).catch(() => {}); };
  page.on('domcontentloaded', () => event('started', '', id));
  page.on('load', async () => {
    const title = await page.title().catch(() => '');
    if (title) await event('title', title.replace(/\s+/g, ' '), id);
    await event('loaded', '', id);
  });
  page.on('popup', async popup => {
    await popup.waitForLoadState('domcontentloaded');
    const url = popup.url();
    await popup.close();
    await event('window', url, id);
  });
}

async function run(effect) {
  const tab = tabs.get(effect.id);
  switch (effect.t) {
    case 'create': return createPage(effect.id);
    case 'load':
      if (effect.url) tab.page.goto(effect.url).catch(() => {});
      else { tab.url = ''; await tab.page.setContent(effect.html); }
      return;
    case 'destroy': tabs.delete(effect.id); return tab.page.close();
    case 'show': visible = effect.id; return;
    case 'reload': tab.page.reload().catch(() => {}); return;
    case 'cosmetic': if (effect.script && tab) await tab.page.evaluate(effect.script).catch(() => {}); return;
    case 'ui': return ui.evaluate(effect.script);
    case 'focus-address': return ui.evaluate(() => window.Pluma.focusAddress());
    case 'layout': return ui.setViewportSize({ width: WIDTH, height: state.panel ? BAR + PAGE : BAR });
  }
}

async function apply(reply) {
  state = reply.state;
  for (const effect of reply.effects) await run(effect);
  await ui.evaluate(s => window.Pluma?.render(s), state);
}

async function until(what, check) {
  for (let i = 0; i < 200; i++) {
    if (await Promise.resolve(check()).catch(() => false)) return;
    await new Promise(r => setTimeout(r, 25));
  }
  throw new Error('tempo esgotado: ' + what);
}

const page = () => tabs.get(visible).page;
const hidden = selector => page().$eval(selector, e => getComputedStyle(e).display === 'none');

async function screenshot(name) {
  if (!shots) return;
  await new Promise(r => setTimeout(r, 200));
  const top = path.join(shots, name + '-barra.png');
  if (state.panel) return ui.screenshot({ path: path.join(shots, name + '.png') });
  await ui.screenshot({ path: top });
  const bottom = path.join(shots, name + '-pagina.png');
  await page().screenshot({ path: bottom });
  require('child_process').execFileSync('python3', ['-I', '-c',
    'import sys\nfrom PIL import Image\na,b=[Image.open(p) for p in sys.argv[1:3]]\n' +
    'c=Image.new("RGB",(a.width,a.height+b.height))\nc.paste(a,(0,0));c.paste(b,(0,a.height));c.save(sys.argv[3])',
    top, bottom, path.join(shots, name + '.png')]);
  require('fs').unlinkSync(top);
  require('fs').unlinkSync(bottom);
}

const step = text => console.log('ok -', text);

(async () => {
  browser = await chromium.launch();
  ui = await browser.newPage({ viewport: { width: WIDTH, height: BAR }, deviceScaleFactor: 2 });
  ui.on('pageerror', e => errors.push(e.message));
  await ui.exposeFunction('__ipc', message => send('cmd', message));
  await ui.addInitScript(() => { window.ipc = { postMessage: m => window.__ipc(m) }; });
  await ui.goto('file://' + path.join(root, 'ui/toolbar.html'));
  await send('start');
  await until('aba inicial', () => ui.locator('.tab').count().then(n => n === 1));
  step('abre com uma aba nova');

  const go = async text => {
    await ui.fill('#address', text);
    await ui.press('#address', 'Enter');
  };
  await go('noticias.exemplo.com');
  await until('anúncio escondido', () => hidden('.adsbygoogle'));
  await until('contador 2', async () => (await ui.textContent('#count')) === '2');
  assert.ok(await hidden('.publicidade'));
  assert.deepEqual(await page().evaluate(() => window.ran), ['https://cdn.exemplo.com/app.js']);
  assert.ok(log.blocked.some(u => u.includes('doubleclick')) && log.blocked.some(u => u.includes('google-analytics')));
  assert.equal(await ui.textContent('.tab.active .name'), 'Jornal Exemplo');
  step('bloqueia script de anúncio e rastreador, esconde os espaços e mostra o contador');
  await screenshot('1-bloqueando');

  await ui.click('#star');
  await until('estrela', () => ui.locator('#star.on').count().then(n => n === 1));
  step('favoritar');

  await ui.click('#shield');
  await until('escudo desligado', async () => (await ui.textContent('#count')) === 'off');
  await until('anúncio visível', async () => (await page().evaluate(() => window.ran?.length)) === 2 && !(await hidden('.adsbygoogle')));
  step('desligar o bloqueador só neste site recarrega com os anúncios');
  await screenshot('2-desligado');
  await ui.click('#shield');
  await until('escudo ligado', () => hidden('.adsbygoogle'));

  await go('csp.exemplo.com');
  await until('anúncio escondido com CSP', async () => page().url().includes('csp') && (await hidden('.adsbygoogle')));
  step('esconde anúncios mesmo em site com política de segurança (CSP) rígida');

  await ui.click('#new');
  await until('segunda aba', () => ui.locator('.tab').count().then(n => n === 2));
  await until('favorito na nova aba', async () => (await page().locator('nav a').count()) === 1);
  step('nova aba mostra os favoritos');
  await screenshot('3-nova-aba');

  await go('titulo.exemplo.com');
  await until('título hostil', async () => (await ui.textContent('.tab.active .name')) === HOSTILE);
  assert.equal(await ui.locator('.tab img').count(), 0);
  assert.equal(await ui.locator('.tab').count(), 2);
  step('título malicioso aparece como texto e não controla o navegador');

  await page().click('#link');
  await until('link em nova aba', () => ui.locator('.tab').count().then(n => n === 3));
  await until('terceira aba carregada', () => hidden('.adsbygoogle'));
  step('link que pede janela nova abre em aba');

  await ui.click('.tab.active .x');
  await until('fechou', () => ui.locator('.tab').count().then(n => n === 2));
  await ui.click('#history');
  await until('histórico', () => ui.locator('.row').count().then(n => n === 3));
  await ui.fill('.search', 'jornal');
  assert.equal(await ui.locator('.row').count(), 1);
  step('histórico com filtro');
  await screenshot('4-historico');

  await ui.click('#settings');
  await until('configurações', () => ui.locator('#adblock').count().then(n => n === 1));
  await screenshot('5-configuracoes');
  await ui.click('#adblock');
  await until('bloqueador geral desligado', () => state.adblock === false);
  await ui.click('#adblock');
  await ui.selectOption('#engine', 'google');
  await until('buscador', () => state.search === 'google');
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  step('configurações e tecla Esc');

  assert.deepEqual(errors, []);
  console.log(`\nTUDO CERTO. Pedidos bloqueados: ${log.blocked.length}; liberados: ${log.allowed.length}.`);
})()
  .catch(error => { console.error('FALHOU:', error.message, errors); process.exitCode = 1; })
  .finally(async () => { await browser?.close(); sim.kill(); });
