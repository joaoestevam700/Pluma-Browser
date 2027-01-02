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
const fs = require('fs');
const os = require('os');
const assert = require('assert/strict');

const root = path.join(__dirname, '..');
const shots = process.argv[2];

// pasta de dados de mentira: o núcleo grava e lê arquivos de verdade nela (extensões, por exemplo)
const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'pluma-e2e-'));
const sim = spawn(path.join(root, 'core/target/release/sim'), [], {
  stdio: ['pipe', 'pipe', 'inherit'],
  env: { ...process.env, PLUMA_SIM_DIR: dataDir },
});
const waiting = [];
readline.createInterface({ input: sim.stdout }).on('line', line => waiting.shift()(JSON.parse(line)));
const ask = (...parts) => new Promise(resolve => {
  waiting.push(resolve);
  sim.stdin.write(parts.join('\t') + '\n');
});

const WIDTH = 1180, BAR = 84, PAGE = 596;
let browser, ui, state, visible, focusFind = false;
const uiIpc = [];   // tudo o que a barra mandou ao núcleo
const tabs = new Map();
const log = { allowed: [], blocked: [], actions: [] };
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
  // o canal que a parte do Windows dá às páginas (só o "Bloquear elemento" usa)
  await page.exposeFunction('__plumaPageIpc', body => send('page-message', id, body));
  await page.addInitScript(() => {
    Object.defineProperty(window, 'ipc', { value: { postMessage: m => window.__plumaPageIpc(m) } });
  });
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
    // o modo leitura roda de verdade na página de teste; a impressão só é anotada
    case 'page-script':
      log.actions.push(effect);
      if (!/^window\.print/.test(effect.script)) await tab.page.evaluate(effect.script).catch(() => {});
      return;
    case 'show-page': tab.url = ''; return tab.page.setContent(effect.html);
    case 'destroy': tabs.delete(effect.id); return tab.page.close();
    case 'show': visible = effect.id; return;
    case 'reload': tab.page.reload().catch(() => {}); return;
    case 'pick-element': return tab?.page.evaluate(effect.script).catch(() => {});
    case 'reload-engine': log.actions.push(effect); return;
    case 'cosmetic': if (effect.script && tab) await tab.page.evaluate(effect.script).catch(() => {}); return;
    // a parte do Windows é que abre arquivos e controla o download; aqui só se anota o pedido
    case 'open-file': case 'show-file': case 'cancel-download': case 'pause-download': case 'resume-download':
    case 'extension-pick-file': case 'extension-archive': case 'extension-download': case 'extension-add': case 'extension-remove': case 'extension-enable': case 'extension-open': case 'extensions-folder':
    case 'devtools': case 'mobile': case 'pip-script': case 'pip-click': case 'update-check': case 'update-download': case 'update-restart':
    case 'find-start': case 'find-step': case 'find-stop': case 'set-zoom': case 'import-bookmarks': case 'refresh-scriptlets': case 'update-lists': case 'make-default': case 'install-self': case 'window': case 'quit':
      log.actions.push(effect); return;
    // o campo de busca só existe depois do redesenho da barra (a parte do Windows faz igual)
    case 'focus-find': focusFind = true; return;
    case 'ui': return ui.evaluate(effect.script);
    case 'focus-address': return ui.evaluate(() => window.Pluma.focusAddress());
    // no Windows, dar o foco à página tira o foco da barra: a janela da barra recebe "blur"
    case 'focus-page': return ui.evaluate(() => window.dispatchEvent(new Event('blur')));
    // sem painel a barra ocupa só o topo; com painel (ou com as abas na vertical) ela cobre a janela toda
    case 'layout': return ui.setViewportSize({ width: WIDTH, height: state.panel || state.vertical || state.phone ? BAR + PAGE
      : BAR + (state.find.open ? 40 : 0) + (state.context.kind ? 40 : 0) });
  }
}

async function apply(reply) {
  state = reply.state;
  for (const effect of reply.effects) await run(effect);
  await ui.evaluate(s => window.Pluma?.render(s), state);
  if (focusFind) {
    focusFind = false;
    await ui.evaluate(() => window.Pluma.focusFind());
  }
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
  if (state.panel || state.vertical) return ui.screenshot({ path: path.join(shots, name + '.png') });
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
  await ui.exposeFunction('__ipc', message => { uiIpc.push(message); return send('cmd', message); });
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

  // ----- "Bloquear elemento": clicar no que se quer esconder -----
  assert.equal(await ui.locator('#pick').isDisabled(), false);
  await page().evaluate(() => window.ipc.postMessage('pluma-pick\tadivinhado\th1'));
  await page().evaluate(() => window.ipc.postMessage('pluma-pick\t\th1'));
  assert.equal(state.myFilters, 0, 'uma página sem a senha não cria regras');
  await ui.click('#pick');
  await until('seletor ligado', async () => state.picking === true && (await page().locator('pluma-picker').count()) === 1);
  // a barra se redesenha logo depois da resposta do núcleo: espera em vez de olhar no mesmo instante
  await until('botão aceso', () => ui.locator('#pick.on').count().then(n => n === 1));
  const title = await page().locator('h1').boundingBox();
  await page().mouse.click(title.x + 20, title.y + title.height / 2);
  assert.equal(await page().evaluate(() => window.ran?.length), 1, 'o clique no seletor não chega à página');
  await page().keyboard.press('Enter');
  await until('regra guardada', () => state.myFilters === 1 && state.picking === false);
  assert.equal(await hidden('h1'), true, 'o título some na hora');
  await page().evaluate(() => { window.antiga = true; });
  await ui.click('#reload');
  await until('regra vale ao recarregar', async () => !(await page().evaluate(() => window.antiga)) && (await hidden('h1')));
  assert.equal(await hidden('main p'), false, 'o resto da página continua');
  await ui.click('#settings');
  await until('regras nas configurações', () => ui.locator('.setting small', { hasText: '1 regra guardada' }).count().then(n => n === 1));
  await ui.click('#my-filters-clear');
  assert.equal(state.myFilters, 1, 'apagar tudo pede um segundo clique');
  await ui.click('#my-filters-undo');
  await until('regra desfeita', () => state.myFilters === 0 && log.actions.some(a => a.t === 'reload-engine'));
  await until('configurações sem regras', () => ui.locator('.setting small', { hasText: 'Nenhum ainda' }).count().then(n => n === 1));
  assert.equal(await ui.locator('#my-filters-undo').isDisabled(), true);
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  step('bloquear elemento: escolher, guardar, valer ao recarregar e desfazer');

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
  assert.equal(state.askDownload, false);
  await ui.click('#ask-download');
  await until('perguntar onde salvar ligado', () => state.askDownload === true);
  await ui.click('#ask-download');
  await until('perguntar onde salvar desligado', () => state.askDownload === false);
  // listas de bloqueio: chave de atualização automática e botão "Atualizar agora"
  assert.equal(state.autoLists, true);
  await ui.click('#auto-lists');
  await until('atualização automática desligada', () => state.autoLists === false);
  await ui.click('#auto-lists');
  await until('atualização automática ligada', () => state.autoLists === true);
  const listCalls = log.actions.filter(a => a.t === 'update-lists').length;
  await ui.click('#update-lists');
  await until('botão de atualizar em andamento', () => ui.locator('#update-lists').isDisabled());
  assert.equal(log.actions.filter(a => a.t === 'update-lists').length, listCalls + 1, 'pede ao Windows para baixar');
  assert.match(await ui.textContent('#update-lists'), /Baixando/);
  await send('lists-done', 2, 1, 98765, 1);
  await until('resultado das listas', () => ui.locator('.setting small', { hasText: '2 listas atualizadas. 98.765 regras ativas.' }).count().then(n => n === 1));
  assert.equal(await ui.locator('#update-lists').isDisabled(), false);
  await ui.click('#update-lists');
  await send('lists-done', 0, 2, 98765, 1);
  await until('falha ao baixar', () => ui.locator('.setting small', { hasText: 'Não consegui baixar as listas agora' }).count().then(n => n === 1));
  // notificações de sites, economia de memória, navegador padrão e instalação
  assert.equal(await ui.locator('#block-notifications').isChecked(), true, 'começa bloqueando notificações');
  await ui.click('#block-notifications');
  await until('notificações liberadas', () => state.blockNotifications === false);
  await ui.click('#block-notifications');
  await until('notificações bloqueadas', () => state.blockNotifications === true);
  assert.equal(state.lowMemory, false);
  await ui.click('#low-memory');
  await until('economia ligada', () => state.lowMemory === true);
  await ui.click('#low-memory');
  await until('economia desligada', () => state.lowMemory === false);
  assert.equal(await ui.locator('#make-default').textContent(), 'Tornar padrão');
  const defaultCalls = log.actions.filter(a => a.t === 'make-default').length;
  await ui.click('#make-default');
  await until('registrando', async () => (await ui.locator('#make-default').isDisabled()) && /Registrando/.test(await ui.textContent('#make-default')));
  assert.equal(log.actions.filter(a => a.t === 'make-default').length, defaultCalls + 1, 'pede ao Windows para registrar');
  await send('default-registered', 1);
  await until('orientação para confirmar', () => ui.locator('.setting small', { hasText: 'Definir como padrão' }).count().then(n => n === 1));
  assert.equal(await ui.locator('#make-default').isDisabled(), false);
  await send('default-status', 1);
  await until('virou o padrão', async () => (await ui.textContent('#make-default')) === 'É o padrão' && (await ui.locator('#make-default').isDisabled()));
  assert.equal(await ui.locator('.setting small', { hasText: 'Definir como padrão' }).count(), 0);
  // botões da barra: esconder e mostrar de novo (voltar, recarregar, endereço e configurações não têm caixa)
  assert.deepEqual(state.hiddenButtons, []);
  assert.equal(await ui.locator('#pip').isVisible(), true);
  assert.equal(await ui.locator('#tb-pip').isChecked(), true);
  assert.equal(await ui.locator('#tb-settings, #tb-back, #tb-reload, #tb-address').count(), 0, 'o essencial não pode ser escondido');
  await ui.click('#tb-pip');
  await ui.click('#tb-extensions');
  await ui.click('#tb-shield');
  await until('botões escondidos', async () => state.hiddenButtons.join() === 'extensions,pip,shield'
    && !(await ui.locator('#pip').isVisible()) && !(await ui.locator('#ext-button').isVisible()) && !(await ui.locator('#shield').isVisible()));
  assert.equal(await ui.locator('#reader').isVisible(), true, 'os outros continuam');
  assert.equal(await ui.locator('#settings').isVisible(), true);
  await screenshot('botoes-escondidos');
  await ui.click('#tb-pip');
  await ui.click('#tb-extensions');
  await ui.click('#tb-shield');
  await until('botões de volta', async () => state.hiddenButtons.length === 0
    && (await ui.locator('#pip').isVisible()) && (await ui.locator('#ext-button').isVisible()) && (await ui.locator('#shield').isVisible()));
  // botão direito: só caixas de texto têm o menu do sistema (copiar/colar); o resto da barra não
  const menuAllowed = selector => ui.evaluate(sel => {
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    document.querySelector(sel).dispatchEvent(event);
    return !event.defaultPrevented;
  }, selector);
  assert.equal(await menuAllowed('#address'), true, 'endereço: menu de copiar e colar');
  assert.equal(await menuAllowed('#find-text'), true, 'busca: menu de copiar e colar');
  assert.equal(await menuAllowed('#reader'), false, 'botão: sem menu');
  assert.equal(await menuAllowed('#tb-pip'), false, 'caixa de marcar: sem menu');
  assert.equal(await menuAllowed('.setting'), false, 'configurações: sem menu fora das caixas de texto');
  step('botão direito na barra: menu do sistema só nas caixas de texto');
  step('botões da barra: esconder, mostrar de novo, e o essencial nunca some');

  await ui.click('#install-self');
  assert.equal(log.actions.at(-1).t, 'install-self');
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  step('configurações, listas de bloqueio, notificações, navegador padrão, instalar e tecla Esc');

  // barra de título do Pluma: só aparece quando o app criou a janela sem a barra do Windows
  assert.equal(await ui.locator('#winctl').isVisible(), false, 'com a barra do Windows não há botões de janela na linha das abas');
  assert.equal(await ui.locator('.edge.n').isVisible(), false);
  await ui.evaluate(() => window.Pluma.frameless(true));
  assert.equal(await ui.locator('#winctl').isVisible(), true);
  const tbStrip = await ui.locator('#strip').boundingBox();
  const tbControls = await ui.locator('#winctl').boundingBox();
  assert.ok(Math.abs(tbControls.y - tbStrip.y) < 1 && Math.abs(tbControls.height - tbStrip.height) < 1, 'os botões ocupam a altura da linha das abas');
  assert.ok(tbControls.x + tbControls.width >= tbStrip.x + tbStrip.width - 1, 'no canto direito');
  const tbTabs = await ui.locator('#tabs').boundingBox();
  assert.ok(tbTabs.x + tbTabs.width <= tbControls.x + 1, 'as abas não passam por baixo dos botões');
  const actionsBefore = log.actions.length;
  await ui.click('#win-min');
  await ui.click('#win-max');
  await ui.click('#strip', { position: { x: Math.round(tbControls.x - 14), y: 20 }, clickCount: 2 });
  await ui.click('#win-close');
  await until('pedidos à janela', () => log.actions.slice(actionsBefore).filter(a => a.t === 'window').length >= 4 && log.actions.some(a => a.t === 'quit'));
  // botões: minimizar e maximizar; faixa vazia: o primeiro aperto arrasta, o segundo (duplo clique) maximiza
  assert.deepEqual(log.actions.slice(actionsBefore).filter(a => a.t === 'window').map(a => a.action).slice(0, 4),
    ['Minimize', 'ToggleMaximize', 'Drag', 'ToggleMaximize']);
  // arrastar a faixa vazia pede o arrasto; clicar numa aba, não
  await new Promise(r => setTimeout(r, 1000)); // para o próximo aperto não contar como duplo clique
  const dragsBefore = log.actions.filter(a => a.t === 'window' && a.action === 'Drag').length;
  const freeX = tbControls.x - 14;
  assert.equal(await ui.evaluate(([x, y]) => document.elementFromPoint(x, y).id, [freeX, 20]), 'strip', 'ponto livre da faixa');
  await ui.mouse.move(freeX, tbStrip.y + 20);
  await ui.mouse.down();
  await ui.mouse.up();
  await until('arrasto pedido', () => log.actions.filter(a => a.t === 'window' && a.action === 'Drag').length === dragsBefore + 1);
  await ui.click('.tab.active .name');
  await new Promise(r => setTimeout(r, 150));
  assert.equal(log.actions.filter(a => a.t === 'window' && a.action === 'Drag').length, dragsBefore + 1, 'clicar na aba não arrasta a janela');
  // bordas de cima: redimensionar; com a janela maximizada elas somem
  await ui.click('.edge.n', { force: true });
  await until('redimensionar pedido', () => log.actions.some(a => a.t === 'window' && a.action === 'Resize("n")'));
  await ui.evaluate(() => window.Pluma.maximized(true));
  assert.equal(await ui.locator('.edge.n').isVisible(), false, 'maximizada: sem bordas de redimensionar');
  assert.equal(await ui.getAttribute('#win-max', 'title'), 'Restaurar');
  await ui.evaluate(() => window.Pluma.maximized(false));
  assert.equal(await ui.getAttribute('#win-max', 'title'), 'Maximizar');
  // a mesma faixa com as abas na vertical: os botões ficam no canto da janela
  await send('cmd', 'vertical\t1');
  await until('abas na vertical', () => state.vertical === true);
  const vertical = await ui.locator('#winctl').boundingBox();
  assert.ok(vertical.y < 1 && vertical.x + vertical.width >= WIDTH - 1, 'canto de cima à direita');
  assert.equal(await ui.locator('#new').isVisible(), true);
  await send('cmd', 'vertical\t0');
  await until('abas em cima de novo', () => state.vertical === false);
  await ui.evaluate(() => window.Pluma.frameless(false));
  step('barra de título do Pluma: botões na linha das abas, arrastar, bordas e abas na vertical');

  // link vindo de outro programa (o Pluma é o navegador padrão)
  const tabsBefore = (await ui.locator('.tab').count());
  await send('external', 'https://externo.exemplo.com/');
  await until('aba do link externo', async () => (await ui.locator('.tab').count()) === tabsBefore + 1 || state.url === 'https://externo.exemplo.com/');
  await until('link externo é a aba ativa', () => state.url === 'https://externo.exemplo.com/');
  const before2 = await ui.locator('.tab').count();
  await send('external', 'javascript:alert(1)');
  assert.equal(await ui.locator('.tab').count(), before2, 'endereço perigoso é ignorado');
  step('link de outro programa abre em aba; endereço perigoso é ignorado');

  // ----- extensões do Chrome -----
  const SRC = path.join(dataDir, 'origem', 'meu-tema');
  fs.mkdirSync(SRC, { recursive: true });
  fs.writeFileSync(path.join(SRC, 'manifest.json'), JSON.stringify({
    manifest_version: 3, name: 'Tema <b>escuro</b>', version: '1.2', description: '<img src=x onerror=alert(1)> escurece',
    options_page: 'opcoes.html', action: { default_popup: 'janela.html' },
    content_scripts: [{ matches: ['<all_urls>'], js: ['c.js'] }],
  }));
  fs.writeFileSync(path.join(SRC, 'c.js'), '1');
  // o nome da pasta vem do nome da extensão: só letras e números, separados por hífen
  const DIR = 'tema-b-escuro-b';
  const extActions = name => log.actions.filter(a => a.t === name);
  await ui.click('#settings');
  await until('configurações abertas', () => ui.locator('#extensions').count().then(n => n === 1));
  assert.equal(await ui.locator('#extensions-panel').count(), 0, 'desligado: sem a lista');
  assert.equal(await ui.locator('#extensions').isChecked(), false);
  await ui.click('#extensions');
  await until('extensões ligadas', () => state.extensions === true && ui.locator('#extensions-panel').count().then(n => n === 1));
  assert.equal(await ui.locator('#ext-empty').count(), 1);
  // adicionar um arquivo: o pedido vai para a parte do Windows, que mostra a janela
  await ui.click('#ext-add-file');
  assert.equal(extActions('extension-pick-file').length, 1);
  await send('ext-file', path.join(SRC, 'manifest.json'));
  await until('extensão na lista', () => ui.locator(`[data-dir="${DIR}"]`).count().then(n => n === 1));
  assert.equal(extActions('extension-add').at(-1).dir, DIR);
  // nome e descrição hostis aparecem como texto
  assert.equal(await ui.locator('[data-dir] img, [data-dir] b').count(), 0);
  assert.match(await ui.textContent(`[data-dir="${DIR}"]`), /Tema <b>escuro<\/b>/);
  assert.match(await ui.textContent(`[data-dir="${DIR}"]`), /acessa todos os sites/);
  assert.match(await ui.textContent('#ext-note'), /Extensão instalada/);
  assert.ok(fs.existsSync(path.join(dataDir, 'extensoes', DIR, 'c.js')), 'a cópia mora nos dados do Pluma');
  // ligar e desligar
  await ui.locator(`[data-dir="${DIR}"] input[type=checkbox]`).uncheck();
  await until('desligada', () => state.extList[0].on === false);
  assert.deepEqual(extActions('extension-enable').at(-1), { t: 'extension-enable', dir: DIR, on: false });
  await ui.locator(`[data-dir="${DIR}"] input[type=checkbox]`).check();
  await until('ligada', () => state.extList[0].on === true);
  // opções e janelinha viram um pedido; a parte do Windows devolve o endereço da página
  await ui.click(`[data-dir="${DIR}"] >> text=Opções`);
  assert.deepEqual(extActions('extension-open').at(-1), { t: 'extension-open', dir: DIR, page: 'opcoes.html' });
  await ui.click(`[data-dir="${DIR}"] >> text=Janelinha`);
  assert.equal(extActions('extension-open').at(-1).page, 'janela.html');
  const EXT_ID = 'eimadpbcbfnmbkopoojfekhnkhdbieeh';
  const tabsBeforeExt = await ui.locator('.tab').count();
  await send('ext-page', 'https://exemplo.com/');
  assert.equal(await ui.locator('.tab').count(), tabsBeforeExt, 'só páginas de extensão abrem');
  await send('ext-page', `chrome-extension://${EXT_ID}/opcoes.html`);
  await until('aba da extensão', () => ui.locator('.tab').count().then(n => n === tabsBeforeExt + 1));
  await ui.click('#settings');
  await until('configurações de novo', () => ui.locator('#extensions').count().then(n => n === 1));
  // loja do Chrome: só link da loja ou o número
  await ui.fill('#ext-store', 'um site qualquer');
  await ui.click('#ext-add-store');
  await until('aviso de link inválido', () => ui.locator('#ext-note', { hasText: 'Não entendi' }).count().then(n => n === 1));
  assert.equal(extActions('extension-download').length, 0);
  await ui.fill('#ext-store', `https://chromewebstore.google.com/detail/dark-reader/${EXT_ID}?hl=pt-BR`);
  await ui.press('#ext-store', 'Enter');
  await until('baixando', async () => state.extBusy && (await ui.locator('#ext-add-store').isDisabled()) && (await ui.locator('#ext-add-file').isDisabled()));
  assert.deepEqual(extActions('extension-download').at(-1), { t: 'extension-download', id: EXT_ID });
  await send('ext-failed', 'A loja do Chrome não entregou essa extensão.');
  await until('falha mostrada', async () => !state.extBusy && /não entregou/.test(await ui.textContent('#ext-note')) && !(await ui.locator('#ext-add-store').isDisabled()));
  await ui.click('#ext-folder');
  assert.equal(extActions('extensions-folder').length, 1);
  // remover pede um segundo clique
  await ui.click(`[data-remove="${DIR}"]`);
  assert.equal(state.extList.length, 1, 'o primeiro clique só pede confirmação');
  await ui.click(`[data-remove="${DIR}"]`);
  await until('removida', () => state.extList.length === 0 && ui.locator('#ext-empty').count().then(n => n === 1));
  assert.deepEqual(extActions('extension-remove').at(-1), { t: 'extension-remove', dir: DIR });
  assert.ok(!fs.existsSync(path.join(dataDir, 'extensoes', DIR)), 'a pasta foi apagada');
  // desligar de novo esconde a lista
  await ui.click('#extensions');
  await until('extensões desligadas', () => state.extensions === false && ui.locator('#extensions-panel').count().then(n => n === 0));
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  step('extensões: ligar, adicionar, nomes hostis como texto, ligar/desligar, opções, loja do Chrome, remover');

  // ----- botão Extensões na barra -----
  await ui.click('#ext-button');
  await until('painel de extensões pelo botão', async () => state.panel === 'extensions' && (await ui.locator('#ext-off').count()) === 1);
  assert.equal(await ui.locator('#ext-button.on').count(), 1, 'o botão fica marcado enquanto o painel está aberto');
  assert.match(await ui.textContent('#ext-off'), /botão Extensões/, 'o texto manda procurar o botão da barra');
  await ui.click('#extensions');
  await until('ligadas pelo painel do botão', async () => state.extensions === true && (await ui.locator('#extensions-panel').count()) === 1);
  assert.equal(await ui.locator('#ext-restart').count(), 1, 'avisa que precisa reabrir o Pluma');
  await ui.click('#ext-button');
  await until('painel fechado pelo mesmo botão', () => state.panel === '');
  await until('botão desmarcado', async () => (await ui.locator('#ext-button.on').count()) === 0);
  await ui.click('#ext-button');
  await until('painel aberto de novo', () => state.panel === 'extensions');
  await ui.click('#extensions');
  await until('desligadas de novo', () => state.extensions === false);
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  step('botão Extensões na barra: abre e fecha o painel, liga a partir dele');

  // ----- imagem sobre imagem (PiP) -----
  await go('noticias.exemplo.com');
  await until('página de notícias aberta', async () => state.url === 'https://noticias.exemplo.com/' && (await hidden('.adsbygoogle')));
  const pipScripts = () => log.actions.filter(a => a.t === 'pip-script');
  const pipToken = () => /\("([0-9a-f]{32})"\);$/.exec(pipScripts().at(-1).script)[1];
  const pipBody = (token, kind, data) => `pluma-pip\t${token}\t${kind}\t${JSON.stringify(data)}`;
  const video = (i, on, title) => ({ p: [], i, w: 640, h: 360, on, mu: false, pip: false, t: title, f: 'video.exemplo.com' });
  assert.equal(await ui.locator('#pip').isDisabled(), false, 'o botão vale em páginas da internet');
  await ui.click('#pip');
  await until('procurando vídeos', async () => state.context.kind === 'pip' && /Procurando vídeos/.test(await ui.textContent('#ctx')));
  assert.equal(pipScripts().length, 1);
  assert.equal(await ui.locator('#pip.on').count(), 1);
  const pipFirst = pipToken();
  // um site qualquer não adivinha a senha: nada acontece
  await page().evaluate(t => window.ipc.postMessage(t), pipBody('0'.repeat(32), 'scan', { items: [video(0, true, 'x')], off: 0 }));
  await page().evaluate(t => window.ipc.postMessage(t), pipBody('', 'scan', { items: [video(0, true, 'x')], off: 0 }));
  assert.equal(state.pip.phase, 'scan', 'resposta sem a senha certa é ignorada');
  // dois vídeos, nenhum tocando, um com título hostil: a pessoa escolhe
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipFirst, 'scan', { items: [video(0, false, 'Aula 1'), video(1, false, HOSTILE)], off: 0 }));
  await until('opções de vídeo', () => ui.locator('.chip-video').count().then(n => n === 2));
  assert.equal(await ui.locator('#ctx img').count(), 0, 'título de vídeo hostil é só texto');
  assert.match(await ui.locator('.chip-video').nth(1).textContent(), /<img src=x/);
  assert.match(await ui.locator('.chip-video').first().textContent(), /Aula 1 · 640×360/);
  await screenshot('pip-escolha');
  await ui.locator('.chip-video').nth(1).click();
  await until('armando o vídeo escolhido', () => pipScripts().length === 2);
  assert.match(pipScripts().at(-1).script, /arm\(t,\[\],1\)/, 'pede o segundo vídeo');
  const pipSecond = pipToken();
  // a página avisa onde o vídeo está: o clique de verdade (confiável) é pedido ao navegador
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipSecond, 'ready', { x: 100, y: 200, w: 640, h: 360 }));
  await until('clique pedido', () => log.actions.some(a => a.t === 'pip-click'));
  const pipClick = log.actions.find(a => a.t === 'pip-click');
  assert.deepEqual([pipClick.x, pipClick.y], [420, 380], 'o clique vai no centro do vídeo');
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipSecond, 'done', { ok: true }));
  await until('faixa fechada ao flutuar', () => state.context.kind === '');
  assert.equal(await ui.locator('#pip.on').count(), 0);
  // um vídeo tocando e um parado: o que toca é escolhido sozinho
  await ui.click('#pip');
  await until('nova procura', () => pipScripts().length === 3);
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipToken(), 'scan', { items: [video(0, false, 'Parado'), video(1, true, 'Tocando')], off: 0 }));
  await until('vídeo que toca já escolhido', () => pipScripts().length === 4);
  assert.match(pipScripts().at(-1).script, /arm\(t,\[\],1\)/);
  assert.equal(await ui.locator('.chip-video').count(), 0, 'sem pergunta quando só um toca');
  // falha explicada, sem travar
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipToken(), 'done', { ok: false, why: 'nopip' }));
  await until('aviso de falha', async () => state.pip.phase === 'idle' && state.pip.note.length > 0 && (await ui.textContent('#ctx')).includes(state.pip.note));
  await ui.keyboard.press('Escape');
  await until('faixa fechada', () => state.context.kind === '');
  // sem vídeo
  await ui.click('#pip');
  await until('procura sem vídeo', () => pipScripts().length === 5);
  await page().evaluate(t => window.ipc.postMessage(t), pipBody(pipToken(), 'scan', { items: [], off: 0 }));
  await until('nenhum vídeo', async () => /Não achei nenhum vídeo/.test(await ui.textContent('#ctx')));
  await ui.click('#pip');
  await until('botão fecha a faixa', () => state.context.kind === '');
  // ----- modo leitura (F9) e impressão (Ctrl+P) -----
  assert.equal(await ui.locator('#reader').isDisabled(), false);
  await ui.click('#reader');
  await until('leitura pedida', () => log.actions.some(a => a.t === 'page-script' && a.script.includes('pluma-reader-host')));
  // esta página tem pouco texto: o aviso aparece e some sozinho
  await until('aviso de página sem texto', async () => (await page().locator('#pluma-reader-host .msg').textContent()).includes('não parece ter um texto'));
  await ui.click('#settings');
  await until('configurações abertas', () => state.panel === 'settings');
  await send('cmd', 'print');
  await until('painel fechado para imprimir', () => state.panel === '');
  assert.equal(log.actions.filter(a => a.t === 'page-script').at(-1).script, 'window.print()');
  step('modo leitura (aviso numa página sem texto) e impressão pedem o script certo à página ativa');

  // abas sem página da internet não têm o botão
  await ui.click('#new');
  await until('aba nova', () => ui.locator('.tab').count().then(n => n >= 3));
  await until('botão desligado em aba nova', () => ui.locator('#pip').isDisabled());
  assert.equal(await ui.locator('#reader').isDisabled(), true);
  await ui.click('.tab.active .x');
  await until('aba nova fechada', async () => state.url === 'https://noticias.exemplo.com/');
  step('imagem sobre imagem: procurar, escolher entre vários, tocando vai direto, clique no centro, falha explicada');

  // traduzir a página inteira (botão direito ou F8): troca pelo endereço do tradutor e volta ao original
  const originalPage = state.url;
  assert.equal(originalPage, 'https://noticias.exemplo.com/');
  await send('cmd', 'translate');
  await until('tradução pedida', () => state.translated === true
    && /^https:\/\/noticias-exemplo-com\.translate\.goog\/\?.*_x_tr_tl=pt&/.test(state.url));
  await send('cmd', 'translate-undo');
  await until('original de volta', () => state.translated === false && state.url === originalPage);
  await ui.click('#settings');
  await until('configurações (idioma)', () => ui.locator('#translate-lang').count().then(n => n === 1));
  assert.equal(await ui.locator('#translate-lang').inputValue(), 'pt');
  assert.ok((await ui.locator('#translate-lang option').count()) >= 10, 'lista de idiomas');
  await ui.selectOption('#translate-lang', 'ja');
  await until('idioma trocado', () => state.translateLang === 'ja');
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  await send('cmd', 'translate');
  await until('traduz para o idioma escolhido', () => /_x_tr_tl=ja&/.test(state.url));
  await send('cmd', 'translate-undo');
  await until('original de novo', () => state.url === originalPage);
  step('traduzir a página inteira: vai para o tradutor no idioma escolhido e volta ao original');

  // ----- atualização do próprio Pluma -----
  await ui.click('#settings');
  await until('configurações (atualização)', () => ui.locator('#update-main').count().then(n => n === 1));
  assert.equal(state.autoUpdate, true, 'atualização automática começa ligada');
  assert.equal(await ui.textContent('#update-main'), 'Procurar agora');
  const VERSAO = fs.readFileSync(path.join(root, 'VERSION'), 'utf8').trim();
  assert.ok((await ui.textContent('.setting:has(#update-main)')).includes(`Você está na versão ${VERSAO}.`));
  assert.equal(await ui.locator('#auto-update').isChecked(), true);
  await ui.click('#auto-update');
  await until('automática desligada', () => state.autoUpdate === false);
  await ui.click('#auto-update');
  await until('automática ligada', () => state.autoUpdate === true);
  const updChecks = () => log.actions.filter(a => a.t === 'update-check');
  await ui.click('#update-main');
  await until('procurando', async () => (await ui.textContent('#update-main')) === 'Procurando…' && (await ui.locator('#update-main').isDisabled()));
  assert.deepEqual(updChecks().at(-1), { t: 'update-check', manual: true });
  // sem versão nova
  await send('update-checked', 1, VERSAO, 100);
  await until('já é a mais recente', () => ui.locator('.setting small', { hasText: 'já está na versão mais recente' }).count().then(n => n === 1));
  assert.equal(state.context.kind, '', 'sem versão nova a faixa não aparece');
  // erro (repositório privado)
  await ui.click('#update-main');
  await send('update-checked', 1, 'erro: O GitHub não achou versões publicadas (o repositório é privado ou ainda não tem nenhuma).', 101);
  await until('erro explicado', () => ui.locator('.setting small', { hasText: 'repositório é privado' }).count().then(n => n === 1));
  // versão nova: com a automática ligada já baixa
  await ui.click('#update-main');
  await send('update-checked', 1, '9.9.9', 102);
  await until('baixando sozinho', () => log.actions.some(a => a.t === 'update-download'));
  assert.equal(log.actions.find(a => a.t === 'update-download').version, '9.9.9');
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  await until('faixa de atualização', async () => state.context.kind === 'update' && /Baixando o Pluma 9\.9\.9/.test(await ui.textContent('#ctx')));
  await send('update-downloaded', 'ok');
  await until('pronto para reiniciar', async () => /pronto/.test(await ui.textContent('#ctx')) && (await ui.getByRole('button', { name: 'Reiniciar agora', exact: true }).count()) === 1);
  await screenshot('atualizacao-faixa');
  // "O que muda" abre as novidades da versão numa aba
  const tabsBeforeNews = await ui.locator('.tab').count();
  await ui.getByRole('button', { name: 'O que muda', exact: true }).click();
  await until('aba com as novidades', () => ui.locator('.tab').count().then(n => n === tabsBeforeNews + 1));
  await until('novidades mostradas', async () => (await page().textContent('body')).includes('novidade de teste'));
  await screenshot('atualizacao-novidades');
  // a faixa continua ao trocar de aba; "Depois" a esconde até sair outra versão
  assert.equal(state.context.kind, 'update');
  await ui.getByRole('button', { name: 'Depois', exact: true }).click();
  await until('faixa escondida', () => state.context.kind === '');
  await ui.click('#settings');
  await until('configurações com versão pronta', async () => (await ui.textContent('#update-main')) === 'Reiniciar agora');
  const updRestarts = () => log.actions.filter(a => a.t === 'update-restart').length;
  await ui.click('#update-main');
  assert.equal(updRestarts(), 1, 'pede ao Windows para trocar o programa e reabrir');
  // a troca não deu certo: volta ao estado de "disponível" com o motivo
  await send('update-install-failed', 'sem permissão para mudar o arquivo do Pluma.');
  await screenshot('atualizacao-configuracoes');
  await until('falha na troca explicada', async () => (await ui.textContent('#update-main')) === 'Atualizar agora' && (await ui.locator('.setting small', { hasText: 'Não consegui trocar o programa' }).count()) === 1);
  await ui.click('#update-news');
  await until('histórico de mudanças aberto', async () => (await page().textContent('body')).includes(VERSAO));
  await ui.keyboard.press('Escape');
  await until('painel fechado de novo', () => state.panel === '');
  // procura automática: só quando a opção está ligada e já passou o tempo
  const autoBefore = updChecks().length;
  await ask('update-poll', 100 + 60);
  assert.equal(updChecks().length, autoBefore, 'versão nova já conhecida: não procura de novo agora');
  step('atualização do Pluma: procurar, erro explicado, baixar sozinho, faixa, O que muda, Depois, reiniciar, falha na troca, novidades');

  // ----- downloads: a parte do Windows avisa o núcleo, aqui o teste faz esse papel -----
  const FILE = 'C:\\Users\\ana\\Downloads\\relatório.pdf';
  const row = text => ui.locator('.download').filter({ hasText: text });
  const button = (name, scope = ui) => scope.getByRole('button', { name, exact: true });
  const status = () => ui.textContent('.download .address');
  await send('dl-start', 1, visible, 'https://site.exemplo.com/a.pdf', FILE, 1000);
  await until('contador de downloads', async () => (await ui.textContent('#dlcount')) === '1');
  assert.equal(await ui.locator('#downloads.busy').count(), 1);
  await ui.click('#downloads');
  await until('painel de downloads', () => ui.locator('.download').count().then(n => n === 1));
  assert.equal(await ui.textContent('.download .title'), 'relatório.pdf');
  assert.match(await status(), /^Baixando… 0%/);
  step('download aparece no botão (contador) e no painel');

  // o progresso chega várias vezes por segundo: os botões não podem ser recriados
  const pause = await button('Pausar').elementHandle();
  await send('dl-progress', 1, 500, 1000);
  await until('50%', async () => /50%/.test(await status()));
  assert.equal(await ui.locator('.download progress').evaluate(p => p.value), 50);
  assert.equal(await pause.evaluate(b => b.isConnected), true);
  step('progresso atualiza no lugar, sem recriar os botões');
  await screenshot('6-downloads');

  await button('Pausar').click();
  await until('pausado', async () => /^Pausado/.test(await status()));
  assert.deepEqual(log.actions.at(-1), { t: 'pause-download', id: 1 });
  assert.equal(await button('Pausar').isVisible(), false);
  await button('Continuar').click();
  await until('continuando', async () => /^Baixando/.test(await status()));
  assert.deepEqual(log.actions.at(-1), { t: 'resume-download', id: 1 });
  step('pausar e continuar');

  await send('dl-progress', 1, 1000, 1000);
  await send('dl-state', 1, 'done');
  await until('concluído', async () => /^Concluído/.test(await status()));
  assert.equal(await ui.locator('.download progress').isVisible(), false);
  assert.equal(await button('Cancelar').isVisible(), false);
  assert.equal(await ui.textContent('#dlcount'), '');
  await button('Abrir').click();
  assert.deepEqual(log.actions.at(-1), { t: 'open-file', path: FILE });
  await button('Mostrar na pasta').click();
  assert.deepEqual(log.actions.at(-1), { t: 'show-file', path: FILE });
  step('concluído: abrir e mostrar na pasta pedem o caminho guardado pelo núcleo');

  // nome de arquivo vem da internet: é texto, nunca HTML
  const tabs0 = await ui.locator('.tab').count();
  await send('dl-start', 2, visible, 'https://x.exemplo.com/', 'C:\\D\\' + HOSTILE + '.zip', 0);
  await until('segundo download', () => ui.locator('.download').count().then(n => n === 2));
  assert.equal(await ui.locator('.download img').count(), 0);
  assert.equal(await ui.locator('.download .title').first().textContent(), HOSTILE + '.zip');
  assert.equal(await ui.locator('.tab').count(), tabs0);
  assert.match(await ui.locator('.download .address').first().textContent(), /^Baixando… 0 B$/);
  step('nome de arquivo malicioso aparece como texto; tamanho desconhecido é aceito');

  // falha mostra o motivo (texto vindo de fora também é só texto)
  await send('dl-start', 3, visible, 'https://x.exemplo.com/c', 'C:\\D\\grande.iso', 0);
  await send('dl-fail', 3, 'sem espaço no disco');
  await until('falha com motivo', async () =>
    (await row('grande.iso').locator('.address').textContent()) === 'Interrompido: sem espaço no disco');
  assert.equal(await row('grande.iso').getByRole('button', { name: 'Cancelar' }).isVisible(), false);
  assert.equal(await row('grande.iso').getByRole('button', { name: 'Remover' }).isVisible(), true);
  step('download que falha mostra o motivo e oferece remover');

  // "Limpar concluídos" não mexe no que ainda está baixando
  await button('Limpar concluídos').click();
  await until('limpou o concluído', () => ui.locator('.download').count().then(n => n === 1));
  assert.equal(await ui.locator('.download .title').textContent(), HOSTILE + '.zip');
  await button('Cancelar').click();
  assert.deepEqual(log.actions.at(-1), { t: 'cancel-download', id: 2 });
  await until('cancelado', async () => (await status()) === 'Cancelado');
  await button('Remover').click();
  await until('lista vazia', () => ui.locator('.download').count().then(n => n === 0));
  assert.equal(await ui.locator('.empty').isVisible(), true);
  step('limpar, cancelar e remover');

  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');

  // ----- importar favoritos: a parte do Windows lê os arquivos; aqui o teste faz esse papel -----
  await ui.click('#bookmarks');
  await until('painel de favoritos', () => ui.locator('#import-chrome').count().then(n => n === 1));
  const before = await ui.locator('.row').count();
  await ui.click('#import-chrome');
  assert.deepEqual(log.actions.at(-1), { t: 'import-bookmarks', kind: 'chrome' });
  const chromeFile = JSON.stringify({ roots: { bookmark_bar: { children: [
    { type: 'url', name: HOSTILE, url: 'https://importado.exemplo.com/' },
    { type: 'folder', children: [{ type: 'url', name: 'Dentro da pasta', url: 'https://pasta.exemplo.com/' }] },
    { type: 'url', name: 'Perigo', url: 'javascript:alert(1)' }] } } });
  await send('import-files', 'chrome', chromeFile);
  await until('aviso de importação', async () => (await ui.textContent('.notice')) === '2 favoritos importados do Chrome.');
  await until('favoritos novos na lista', () => ui.locator('.row').count().then(n => n === before + 2));
  assert.equal(await ui.locator('.row img').count(), 0);
  assert.ok((await ui.locator('.row .title').allTextContents()).includes(HOSTILE));
  await send('import-files', 'edge');
  await until('aviso de navegador ausente', async () => (await ui.textContent('.notice')) === 'Não encontrei favoritos do Edge neste computador.');
  await ui.click('#import-html');
  assert.deepEqual(log.actions.at(-1), { t: 'import-bookmarks', kind: 'html' });
  await ui.click('button:has-text("Fechar")');
  await until('painel fechado', () => state.panel === '');
  assert.equal(state.notice, '');
  step('importar favoritos: lê, mistura sem repetir, avisa e trata nomes hostis como texto');

  // ----- busca na página (o atalho Ctrl+F chega como o comando "find") -----
  await go('noticias.exemplo.com');
  await until('página aberta', async () => (await ui.textContent('.tab.active .name')) === 'Jornal Exemplo');
  await send('cmd', 'find');
  await until('barra de busca', async () => (await ui.locator('#find').isVisible()) && ui.viewportSize().height === BAR + 40);
  await until('foco no campo de busca', async () => (await ui.evaluate(() => document.activeElement.id)) === 'find-text');
  await ui.fill('#find-text', 'Anúncio');
  await until('busca pedida', () => log.actions.some(a => a.t === 'find-start' && a.text === 'Anúncio' && a.case === false));
  assert.equal(await ui.textContent('#find-count'), '');
  await send('find-result', visible, 1, 3);
  await until('contador 1 de 3', async () => (await ui.textContent('#find-count')) === '1 de 3');
  await ui.press('#find-text', 'Enter');
  assert.deepEqual(log.actions.at(-1), { t: 'find-step', id: visible, forward: true });
  await ui.press('#find-text', 'Shift+Enter');
  assert.deepEqual(log.actions.at(-1), { t: 'find-step', id: visible, forward: false });
  await ui.click('#find-next');
  assert.deepEqual(log.actions.at(-1), { t: 'find-step', id: visible, forward: true });
  await ui.click('#find-case');
  await until('diferenciar maiúsculas', async () => state.find.case === true && (await ui.getAttribute('#find-case', 'aria-pressed')) === 'true');
  assert.deepEqual(log.actions.at(-1), { t: 'find-start', id: visible, text: 'Anúncio', case: true });
  await send('find-result', visible, -1, 0);
  assert.equal(await ui.textContent('#find-count'), '');
  await until('sem resultados', async () => (await ui.textContent('#find-count')) === 'Sem resultados');
  step('busca na página: abre, procura, avança, volta, diferencia maiúsculas e avisa quando não acha');

  // texto digitado na busca é só texto
  await ui.fill('#find-text', HOSTILE);
  await until('texto hostil enviado', () => state.find.text === HOSTILE);
  assert.equal(await ui.locator('img').count(), 0);
  await ui.press('#find-text', 'Escape');
  await until('busca fechada', () => state.find.open === false);
  await until('barra de busca some', async () => !(await ui.locator('#find').isVisible()) && ui.viewportSize().height === BAR);
  assert.equal(log.actions.at(-1).t, 'find-stop');
  step('Esc fecha a busca, tira os destaques e devolve a altura à página');

  // trocar de aba fecha a busca; abrir de novo lembra o texto
  const newsTab = visible;
  await send('cmd', 'find');
  await until('busca reaberta', () => ui.locator('#find').isVisible());
  assert.equal(await ui.inputValue('#find-text'), HOSTILE);
  await ui.click('#new');
  await until('busca fechou ao trocar de aba', () => state.find.open === false);
  // a página da aba nova é criada aos poucos: espera ela aparecer antes de voltar
  await until('aba nova pronta', () => visible === state.active && state.active !== newsTab);
  await send('cmd', 'select', newsTab);
  await until('aba de volta', () => state.active === newsTab && visible === newsTab);
  step('trocar de aba fecha a busca');

  // ----- zoom por site -----
  await until('página', async () => (await ui.textContent('.tab.active .name')) === 'Jornal Exemplo');
  assert.equal(await ui.locator('#zoom').isVisible(), false);
  await send('cmd', 'zoom', 'in');
  assert.deepEqual(log.actions.at(-1), { t: 'set-zoom', id: visible, percent: 110 });
  await until('indicador de zoom', async () => (await ui.textContent('#zoom')) === '110%');
  await ui.click('#zoom');
  assert.deepEqual(log.actions.at(-1), { t: 'set-zoom', id: visible, percent: 100 });
  await until('indicador some', async () => (await ui.locator('#zoom').isVisible()) === false);
  step('zoom: aparece o indicador e clicar volta a 100%');


  // ----- grupos de abas, tela dividida e abas na vertical -----
  // (o botão direito numa aba chega como o comando "tab-menu"; a faixa de opções fica sob a barra)
  const GROUP_NAME = '<img src=x onerror=ipc.postMessage(1)>';
  const groupTabs = () => ui.locator('.tab');
  while (state.tabs.length > 1) await send('cmd', 'close', state.tabs.at(-1).id);
  await until('uma aba só', () => groupTabs().count().then(n => n === 1));
  await send('cmd', 'new');
  await send('cmd', 'new');
  await until('três abas', () => groupTabs().count().then(n => n === 3));
  await until('abas prontas', () => visible === state.active);
  const [t1, t2, t3] = state.tabs.map(t => t.id);
  assert.deepEqual(state.groups, []);
  assert.equal(await ui.locator('.chip').count(), 0);

  // botão direito na primeira aba: abre a faixa de opções e a barra cresce 40 px
  await groupTabs().nth(0).click({ button: 'right' });
  await until('faixa da aba', async () => (await ui.locator('#ctx').isVisible()) && state.context.kind === 'tab' && ui.viewportSize().height === BAR + 40);
  await ui.getByRole('button', { name: 'Novo grupo', exact: true }).click();
  await until('grupo criado', () => state.groups.length === 1 && state.context.kind === 'group');
  await until('chip do grupo', () => ui.locator('.chip').count().then(n => n === 1));
  await until('cursor no nome do grupo', async () => (await ui.evaluate(() => document.activeElement.id)) === 'group-name');
  assert.equal(await ui.locator('.tab.grouped').count(), 1);
  assert.equal(await ui.locator('.chip .gname').textContent(), 'Grupo 1');

  // renomear com texto hostil: vira só texto
  await ui.fill('#group-name', GROUP_NAME);
  await ui.press('#group-name', 'Enter');
  await until('grupo renomeado', () => state.groups[0].name === GROUP_NAME);
  await until('nome no chip', async () => (await ui.locator('.chip .gname').textContent()) === GROUP_NAME);
  assert.equal(await ui.locator('img').count(), 0);
  assert.equal(await groupTabs().count(), 3);
  // trocar a cor
  await ui.click('.dot[title="azul"]');
  await until('cor azul', () => state.groups[0].color === 'azul');
  await until('chip azul', () => ui.locator('.chip.g-azul').count().then(n => n === 1));
  await screenshot('7-grupo');
  step('grupo de abas: cria pelo botão direito, nome hostil vira texto, troca a cor');

  // Esc fecha a faixa e devolve a altura à página
  await ui.keyboard.press('Escape');
  await until('faixa fechada', async () => state.context.kind === '' && !(await ui.locator('#ctx').isVisible()) && ui.viewportSize().height === BAR);

  // outra aba entra no grupo pelo botão do nome do grupo
  await groupTabs().nth(2).click({ button: 'right' });
  await until('faixa da terceira aba', () => state.context.kind === 'tab' && state.context.id === t3);
  await ui.locator('#ctx .btn', { hasText: GROUP_NAME }).click();
  await until('aba entrou no grupo', () => state.tabs.find(t => t.id === t3).group === state.groups[0].id);
  assert.deepEqual(state.tabs.map(t => t.id), [t1, t3, t2], 'o grupo fica junto');
  await until('duas abas marcadas', () => ui.locator('.tab.grouped').count().then(n => n === 2));
  await until('faixa fechou ao agrupar', async () => !(await ui.locator('#ctx').isVisible()));

  // clicar no chip recolhe: as abas do grupo somem e o número aparece
  await ui.click('.chip');
  await until('grupo recolhido', async () => state.groups[0].collapsed && (await groupTabs().count()) === 1);
  assert.equal(await ui.textContent('.chip .gcount'), '(2)');
  assert.equal(await ui.getAttribute('.chip', 'aria-expanded'), 'false');
  assert.equal(state.active, t2, 'a aba ativa sai do grupo recolhido');
  await ui.click('.chip');
  await until('grupo aberto', async () => !state.groups[0].collapsed && (await groupTabs().count()) === 3);
  step('grupo de abas: outra aba entra, as abas ficam juntas e o chip recolhe e abre');

  // botão direito no chip abre as opções do grupo; "Tirar do grupo" na aba
  await ui.click('.chip', { button: 'right' });
  await until('faixa do grupo', async () => state.context.kind === 'group' && (await ui.locator('#group-name').inputValue()) === GROUP_NAME);
  await ui.getByRole('button', { name: 'Desagrupar', exact: true }).click();
  await until('grupo desfeito', async () => state.groups.length === 0 && (await ui.locator('.chip').count()) === 0);
  assert.equal(await groupTabs().count(), 3);
  assert.equal(await ui.locator('.tab.grouped').count(), 0);
  step('desagrupar devolve as abas soltas');

  // tela dividida: botão da barra
  await send('cmd', 'select', t1);
  await until('primeira aba ativa', () => state.active === t1 && visible === t1);
  assert.equal(await ui.getAttribute('#split', 'aria-pressed'), 'false');
  await ui.click('#split');
  await until('tela dividida', async () => state.split.length === 2 && (await ui.getAttribute('#split', 'aria-pressed')) === 'true');
  assert.ok(state.split.includes(t1));
  assert.equal(await ui.locator('.tab.paired').count(), 2);
  assert.equal(await ui.locator('#split.on').count(), 1);
  await ui.click('#split');
  await until('tela dividida desfeita', async () => state.split.length === 0 && (await ui.locator('.tab.paired').count()) === 0);
  // escolher a aba do lado pelo botão direito
  await groupTabs().nth(2).click({ button: 'right' });
  await until('faixa da aba do lado', () => state.context.kind === 'tab' && state.context.id === t2);
  await ui.getByRole('button', { name: 'Tela dividida com a aba ativa', exact: true }).click();
  await until('dividida com a escolhida', () => state.split.length === 2 && state.split.includes(t1) && state.split.includes(t2));
  // com a divisão ligada, a faixa oferece desfazer
  await groupTabs().nth(1).click({ button: 'right' });
  await until('faixa com desfazer', () => state.context.kind === 'tab');
  await until('botão de desfazer', () => ui.getByRole('button', { name: 'Desfazer tela dividida', exact: true }).count().then(n => n === 1));
  await ui.getByRole('button', { name: 'Desfazer tela dividida', exact: true }).click();
  await until('divisão desfeita', () => state.split.length === 0);
  await ui.keyboard.press('Escape');
  await until('faixa fechada', () => state.context.kind === '');
  step('tela dividida: botão da barra, escolher a aba do lado e desfazer');

  // o atalho Ctrl+Shift+S chega como o comando "split"; fechar uma metade termina a divisão
  await send('cmd', 'split');
  await until('dividida pelo atalho', () => state.split.length === 2);
  const other = state.split.find(id => id !== state.active);
  await send('cmd', 'close', other);
  await until('metade fechada', () => state.split.length === 0);
  await until('abas restantes', () => groupTabs().count().then(n => n === 2));
  step('fechar uma das metades desfaz a tela dividida');

  // ----- arrastar abas para mudar a ordem -----
  {
  while (state.tabs.length < 5) await send('cmd', 'new');
  await until('cinco abas', () => groupTabs().count().then(n => n === 5));
  const ordered = () => state.tabs.map(t => t.id);
  const [a, b, c, d, e] = ordered();
  // espera a barra desenhar o mesmo que o núcleo disse (ela redesenha depois de cada resposta)
  const synced = () => until('barra em dia', async () => {
    const shown = await ui.evaluate(() => ({
      ids: [...document.querySelectorAll('#tabs > .tab')].map(x => Number(x.dataset.id)),
      active: Number((document.querySelector('#tabs > .tab.active') || {}).dataset?.id),
      groups: [...document.querySelectorAll('#tabs > .chip')].length,
      busy: document.body.classList.contains('dragging-tab'),
    }));
    const hiddenByGroup = new Set(state.tabs.filter(t => (state.groups.find(g => g.id === t.group) || {}).collapsed).map(t => t.id));
    return !shown.busy && shown.groups === state.groups.length && shown.active === state.active &&
      shown.ids.join() === state.tabs.map(t => t.id).filter(id => !hiddenByGroup.has(id)).join();
  });
  const tabBox = async i => { await synced(); return groupTabs().nth(i).boundingBox(); };
  // segura a aba `from`, leva até `x` (ou ao meio da aba `to`) e solta; `hold` deixa soltar depois
  const drag = async (from, target, { release = true, vertical = false } = {}) => {
    const f = await tabBox(from);
    const sx = f.x + f.width / 2 - 10, sy = f.y + f.height / 2;
    await ui.mouse.move(sx, sy);
    await ui.mouse.down();
    await ui.mouse.move(sx + (vertical ? 0 : 12), sy + (vertical ? 12 : 0), { steps: 3 });
    await ui.mouse.move(target.x, target.y, { steps: 10 });
    if (release) await ui.mouse.up();
  };
  const before = async i => { const t = await tabBox(i); return { x: t.x + 6, y: t.y + t.height / 2 }; };
  const after = async i => { const t = await tabBox(i); return { x: t.x + t.width - 6, y: t.y + t.height / 2 }; };

  // a primeira aba vai para antes da quarta (a ativa é a última: a aba arrastada está inativa)
  await synced();
  uiIpc.length = 0;
  await drag(0, await before(3), { release: false });
  assert.equal(await ui.locator('#dropline').isVisible(), true, 'a linha mostra onde a aba vai cair');
  await new Promise(r => setTimeout(r, 200));
  // arrastar uma aba que não estava ativa NÃO troca de aba no meio do arrasto (trocar passa o foco do
  // Windows para a página, a barra perde o foco e o arrasto se desfazia)
  assert.equal(uiIpc.some(m => m.startsWith('select\t')), false, 'nada de trocar de aba durante o arrasto');
  assert.notEqual(state.active, a, 'a aba ainda não é a ativa antes de soltar');
  assert.equal(await ui.locator('.tab.dragging').count(), 1, 'a aba arrastada não é trocada no meio do arrasto');
  assert.equal(await ui.locator('.tab.dragging').evaluate(n => getComputedStyle(n).backgroundColor === getComputedStyle(document.querySelector('.tab.active')).backgroundColor), true, 'mas ela já parece ativa');
  assert.match(await ui.locator('.tab.dragging').getAttribute('style'), /translateX/, 'e acompanha o mouse');
  if (shots) await ui.screenshot({ path: path.join(shots, '9-arrastando.png') });
  assert.equal(await ui.evaluate(() => document.body.classList.contains('dragging-tab')), true);
  await ui.mouse.up();
  await until('ordem 1', () => ordered().join() === [b, c, a, d, e].join());
  assert.equal(await ui.locator('#dropline').isVisible(), false);
  assert.equal(state.active, a, 'a aba arrastada vira a ativa');
  await until('barra na nova ordem', async () => (await ui.locator('.tab').evaluateAll(n => n.map(x => Number(x.dataset.id)))).join() === [b, c, a, d, e].join());
  assert.equal(await ui.locator('.tab').count(), 5);

  // a última vai para o começo; a primeira vai para o fim (soltando à direita da última aba)
  await drag(4, await before(0));
  await until('ordem 2', () => ordered().join() === [e, b, c, a, d].join());
  await drag(0, await after(4));
  await until('ordem 3', () => ordered().join() === [b, c, a, d, e].join());

  // um clique sem arrastar só seleciona; arrastar menos de 6 px também
  await groupTabs().nth(1).click();
  await until('clique seleciona', () => state.active === c);
  const small = await tabBox(2);
  await ui.mouse.move(small.x + 60, small.y + 16);
  await ui.mouse.down();
  await ui.mouse.move(small.x + 63, small.y + 16, { steps: 2 });
  await ui.mouse.up();
  await until('clique curto seleciona', () => state.active === a);
  assert.equal(ordered().join(), [b, c, a, d, e].join(), 'movimento curto não troca de lugar');

  // Esc no meio do arrasto cancela
  await drag(0, await after(3), { release: false });
  await ui.keyboard.press('Escape');
  await ui.mouse.up();
  await new Promise(r => setTimeout(r, 150));
  assert.equal(ordered().join(), [b, c, a, d, e].join(), 'Esc cancela');
  assert.equal(await ui.locator('#dropline').isVisible(), false);
  assert.equal(await ui.locator('.dragging').count(), 0);
  // soltar na mesma posição não muda nada
  await drag(1, await before(1));
  await new Promise(r => setTimeout(r, 150));
  assert.equal(ordered().join(), [b, c, a, d, e].join());
  // o botão fechar da aba não começa arrasto
  await synced();
  const x = await groupTabs().nth(4).locator('.x').boundingBox();
  await ui.mouse.move(x.x + 5, x.y + 5);
  await ui.mouse.down();
  await ui.mouse.move(x.x - 150, x.y + 5, { steps: 6 });
  await ui.mouse.up();
  await new Promise(r => setTimeout(r, 150));
  assert.equal(ordered().join(), [b, c, a, d, e].join(), 'arrastar pelo X não move');
  step('arrastar abas: muda a ordem, a aba vira ativa, clique curto seleciona, Esc cancela, o X não arrasta');

  // grupos: entrar no meio, sair pelo fim, arrastar o grupo inteiro
  await send('cmd', 'group-new', b);
  await send('cmd', 'group-add', c, state.groups[0].id);
  await until('grupo com duas abas', () => state.groups.length === 1 && ui.locator('.tab.grouped').count().then(n => n === 2));
  await send('cmd', 'context-close');
  const gid = state.groups[0].id;
  assert.equal(ordered().join(), [b, c, a, d, e].join());
  // a aba `e` solta entre as duas abas do grupo: entra nele
  const nodesNow = () => ui.locator('#tabs > *').evaluateAll(n => n.map(x => x.dataset.group ? 'chip' + x.dataset.group : x.dataset.id));
  assert.deepEqual(await nodesNow(), ['chip' + gid, String(b), String(c), String(a), String(d), String(e)]);
  const gbox = async i => { await synced(); return ui.locator('#tabs > *').nth(i).boundingBox(); };
  const cTab = await gbox(2);   // aba c, segunda do grupo
  await drag(4, { x: cTab.x + 6, y: cTab.y + cTab.height / 2 });
  await until('e entrou no grupo', () => state.tabs.find(t => t.id === e).group === gid);
  assert.deepEqual(ordered(), [b, e, c, a, d]);
  // a aba `e` arrastada para depois da última aba solta: sai do grupo
  let last = await gbox(5);
  await drag(1, { x: last.x + last.width - 4, y: last.y + last.height / 2 });
  await until('e saiu do grupo', () => state.tabs.find(t => t.id === e).group === 0);
  assert.deepEqual(ordered(), [b, c, a, d, e]);
  // a aba `a` solta logo depois do chip entra no grupo pelo começo
  const bTab = await gbox(1);
  await drag(2, { x: bTab.x + 4, y: bTab.y + bTab.height / 2 });
  await until('a entrou no começo do grupo', () => state.tabs.find(t => t.id === a).group === gid);
  assert.deepEqual(ordered(), [a, b, c, d, e]);
  // soltar antes do chip deixa a aba fora do grupo
  await synced();
  const chipNow = await ui.locator('.chip').boundingBox();
  await drag(0, { x: chipNow.x + 3, y: chipNow.y + chipNow.height / 2 });
  await until('a saiu pelo começo', () => state.tabs.find(t => t.id === a).group === 0);
  assert.deepEqual(ordered(), [a, b, c, d, e]);
  assert.equal(state.tabs.find(t => t.id === b).group, gid);
  // arrastar o grupo inteiro (pelo chip) para o fim
  await synced();
  const chipDrag = await ui.locator('.chip').boundingBox();
  const lastTab = await gbox(5);
  await ui.mouse.move(chipDrag.x + chipDrag.width / 2, chipDrag.y + chipDrag.height / 2);
  await ui.mouse.down();
  await ui.mouse.move(chipDrag.x + chipDrag.width / 2 + 14, chipDrag.y + chipDrag.height / 2, { steps: 3 });
  await ui.mouse.move(lastTab.x + lastTab.width - 4, lastTab.y + lastTab.height / 2, { steps: 10 });
  await ui.mouse.up();
  await until('grupo foi para o fim', () => ordered().join() === [a, d, e, b, c].join());
  assert.equal(state.groups.length, 1);
  await new Promise(r => setTimeout(r, 100));
  assert.equal(state.groups[0].collapsed, false, 'arrastar o chip não recolhe o grupo');
  // clique no chip continua recolhendo
  await ui.click('.chip');
  await until('chip recolhe de novo', () => state.groups[0].collapsed === true);
  await ui.click('.chip');
  await until('chip abre de novo', () => state.groups[0].collapsed === false);
  // atalhos de teclado: levar a aba ativa um passo para o lado
  await send('cmd', 'select', d);
  await send('cmd', 'tab-shift', '-1');
  assert.deepEqual(ordered(), [d, a, e, b, c]);
  await send('cmd', 'tab-shift', '1');
  assert.deepEqual(ordered(), [a, d, e, b, c]);
  await send('cmd', 'group-ungroup', gid);
  await until('sem grupos', () => state.groups.length === 0);
  step('arrastar abas e grupos: entrar, sair, começo do grupo, grupo inteiro, chip ainda recolhe, atalho de teclado');
  }

  // abas na vertical: ligar nas configurações
  await ui.click('#settings');
  await until('configurações para abas', () => ui.locator('#vertical').count().then(n => n === 1));
  assert.equal(await ui.locator('#vertical').isChecked(), false);
  await ui.click('#vertical');
  await until('abas na vertical', async () => state.vertical === true && (await ui.evaluate(() => document.body.classList.contains('vertical'))));
  await until('barra cobre a janela', () => ui.viewportSize().height === BAR + PAGE);
  await screenshot('8-vertical');
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  // a coluna fica à esquerda (220 px) e as abas uma sob a outra; a barra de endereço fica à direita
  const box = async selector => ui.locator(selector).first().boundingBox();
  const strip = await box('#strip'), header = await box('header'), first = await box('.tab'), second = await ui.locator('.tab').nth(1).boundingBox();
  assert.equal(Math.round(strip.x), 0);
  assert.equal(Math.round(strip.width), 220);
  assert.equal(Math.round(header.x), 220);
  assert.equal(Math.round(header.y), 0);
  assert.equal(Math.round(first.x), Math.round(second.x));
  assert.ok(second.y > first.y + first.height - 1, 'abas empilhadas');
  assert.equal(Math.round(header.height), 46, 'barra de 46 px: é o que o núcleo reserva para a página');
  assert.match(await ui.textContent('#new'), /\+/);
  step('abas na vertical: coluna de 220 px à esquerda, abas empilhadas e barra de 46 px');

  // dentro da coluna: grupo e faixa de opções funcionam igual (a página começa 40 px mais abaixo)
  await groupTabs().nth(0).click({ button: 'right' });
  await until('faixa na vertical', async () => state.context.kind === 'tab' && (await ui.locator('#ctx').isVisible()));
  assert.equal(Math.round((await box('header')).height), 46 + 40);
  await ui.getByRole('button', { name: 'Novo grupo', exact: true }).click();
  await until('grupo na vertical', async () => state.groups.length === 1 && (await ui.locator('.chip').count()) === 1);
  const chip = await box('.chip'), grouped = await box('.tab.grouped');
  assert.ok(chip.y < grouped.y, 'o chip fica acima das abas do grupo');
  await ui.keyboard.press('Escape');
  await until('faixa fechada na vertical', () => state.context.kind === '');
  await send('cmd', 'group-ungroup', state.groups[0].id);
  await until('sem grupo', () => state.groups.length === 0);

  // arrastar na coluna vertical (a posição que importa é a altura)
  {
  const vOrder = () => state.tabs.map(t => t.id);
  const [v1, v2, v3] = vOrder();
  {
    const f = await ui.locator('.tab').nth(0).boundingBox();
    const t = await ui.locator('.tab').nth(2).boundingBox();
    await ui.mouse.move(f.x + 90, f.y + f.height / 2);
    await ui.mouse.down();
    await ui.mouse.move(f.x + 90, f.y + f.height / 2 + 12, { steps: 3 });
    await ui.mouse.move(t.x + 90, t.y + t.height - 4, { steps: 10 });
    const line = await ui.locator('#dropline').boundingBox();
    assert.ok(line.width > 100 && line.height <= 4, 'na coluna a linha é horizontal');
    await ui.mouse.up();
  }
  await until('arrastar na vertical', () => vOrder().slice(0, 3).join() === [v2, v3, v1].join());
  await send('cmd', 'tab-move', v1, v2);
  await until('volta ao começo', () => vOrder().slice(0, 3).join() === [v1, v2, v3].join());
  step('arrastar abas na coluna vertical');
  }

  // desligar volta ao jeito de antes
  await ui.click('#settings');
  await until('configurações de novo', () => ui.locator('#vertical').count().then(n => n === 1));
  assert.equal(await ui.locator('#vertical').isChecked(), true);
  await ui.click('#vertical');
  await until('abas em cima', async () => state.vertical === false && !(await ui.evaluate(() => document.body.classList.contains('vertical'))));
  await ui.keyboard.press('Escape');
  await until('painel fechado', () => state.panel === '');
  await until('barra volta ao topo', () => ui.viewportSize().height === BAR);
  assert.equal(Math.round((await box('#strip')).height), 38);
  step('abas na vertical: grupos e faixa funcionam e dá para voltar às abas em cima');

  // F12 / Ctrl+Shift+I: o núcleo pede as ferramentas do desenvolvedor da aba ativa
  {
    const before = log.actions.filter(a => a.t === 'devtools').length;
    await send('cmd', 'devtools');
    const opened = log.actions.filter(a => a.t === 'devtools');
    assert.equal(opened.length, before + 1, 'pede as ferramentas do desenvolvedor');
    assert.equal(opened.at(-1).id, state.active, 'da aba que está na tela');
    step('inspecionar: F12 pede as ferramentas do desenvolvedor da aba ativa');
  }

  // "Página para celular": botão da barra que liga e desliga na aba ativa
  {
    const button = ui.locator('#mobile');
    const phoneCalls = () => log.actions.filter(a => a.t === 'mobile');
    assert.equal(await button.getAttribute('title'), 'Página para celular');
    assert.equal(await button.getAttribute('aria-label'), 'Página para celular');
    assert.equal(await button.isVisible(), true);
    assert.equal(await ui.evaluate(() => document.body.classList.contains('phone')), false);
    const first = phoneCalls().length;
    const active = state.active;
    await button.click();
    await until('celular ligado', () => state.phone === true);
    // os pedidos saem depois da resposta do núcleo (o estado chega antes): espera
    await until('pedido ao motor', () => phoneCalls().length === first + 1);
    assert.deepEqual(phoneCalls().at(-1), { t: 'mobile', id: active, on: true, reload: true }, 'pede ao motor, com recarga no fim');
    await until('botão aceso', () => button.evaluate(n => n.classList.contains('on') && n.getAttribute('aria-pressed') === 'true'));
    await until('fundo dos lados', () => ui.evaluate(() => document.body.classList.contains('phone')));
    await until('a barra cobre a janela', () => ui.viewportSize().height === BAR + PAGE);
    if (shots) await ui.screenshot({ path: path.join(shots, '10-celular.png') });
    // outra aba começa normal; voltar à primeira mostra o celular de novo
    await send('cmd', 'new');
    await until('aba nova sem celular', async () => state.phone === false && !(await ui.evaluate(() => document.body.classList.contains('phone'))) && (await ui.locator('#mobile.on').count()) === 0);
    await until('barra só em cima', () => ui.viewportSize().height === BAR);
    await send('cmd', 'select', active);
    await until('celular de volta', async () => state.phone === true && (await ui.locator('#mobile.on').count()) === 1);
    // desligar pelo atalho Ctrl+Shift+M (o núcleo recebe o comando "mobile")
    await send('cmd', 'mobile');
    await until('celular desligado', () => state.phone === false);
    assert.deepEqual(phoneCalls().at(-1), { t: 'mobile', id: active, on: false, reload: true });
    await until('botão apagado', async () => (await ui.locator('#mobile.on').count()) === 0 && (await button.getAttribute('aria-pressed')) === 'false');
    await until('barra só em cima de novo', () => ui.viewportSize().height === BAR);
    // o botão pode ser escondido em Configurações e o atalho continua valendo
    await send('cmd', 'toolbar-button\tmobile\t0');
    await until('botão escondido', async () => (await button.isVisible()) === false);
    await send('cmd', 'mobile');
    await until('atalho com o botão escondido', () => state.phone === true);
    await send('cmd', 'mobile');
    await send('cmd', 'toolbar-button\tmobile\t1');
    await until('botão de volta', () => button.isVisible());
    step('página para celular: botão, fundo dos lados, uma aba de cada vez, atalho e botão escondível');
  }

  // Início: fechar a última aba não fecha o navegador
  {
    const quits = () => log.actions.filter(a => a.t === 'quit').length;
    const quitsBefore = quits();
    while (state.tabs.length > 1) await send('cmd', 'close');
    await send('cmd', 'go\texemplo.com');
    await send('cmd', 'close');
    await until('o Início aparece', async () => state.tabs.length === 1 && state.tabs[0].home === true);
    assert.equal(quits(), quitsBefore, 'fechar a última aba não fecha o navegador');
    assert.equal(state.tabs[0].title, 'Início');
    assert.equal(state.tabs[0].private, false);
    assert.equal(await ui.locator('.tab').count(), 1);
    await until('aba com a casinha', async () => (await ui.locator('.tab.home .hico').count()) === 1 && (await ui.textContent('.tab .name')) === 'Início');
    if (shots) await ui.screenshot({ path: path.join(shots, '11-inicio.png') });
    // fechar esse Início também devolve outro Início
    await ui.click('.tab .x');
    await until('outro Início', async () => state.tabs.length === 1 && state.tabs[0].home === true && (await ui.locator('.tab.home').count()) === 1);
    assert.equal(quits(), quitsBefore);
    // fechar a janela continua fechando
    await send('cmd', 'win-close');
    assert.equal(quits(), quitsBefore + 1);
    step('Início: fechar a última aba volta para o Início (com a casinha) e a janela continua fechando pelo X');
  }

  assert.deepEqual(errors, []);
  console.log(`\nTUDO CERTO. Pedidos bloqueados: ${log.blocked.length}; liberados: ${log.allowed.length}.`);
})()
  .catch(error => { console.error('FALHOU:', process.env.PLUMA_DEBUG ? error.stack : error.message, errors); process.exitCode = 1; })
  .finally(async () => { await browser?.close(); sim.kill(); fs.rmSync(dataDir, { recursive: true, force: true }); });
