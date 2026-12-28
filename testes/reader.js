// Teste do modo leitura (core/src/reader.js) em Chromium: páginas falsas com texto principal,
// lixo em volta e conteúdo hostil. O Pluma real só envia este mesmo script à página.
//
//   node testes/reader.js

const { chromium } = require('playwright');
const path = require('path');
const fs = require('fs');
const assert = require('assert/strict');

const script = fs.readFileSync(path.join(__dirname, '../core/src/reader.js'), 'utf8');
const HOST = 'https://blog.exemplo.com';

const LONG = n => `Parágrafo ${n}: este é o texto de verdade da reportagem, longo o bastante para valer como conteúdo principal da página. `.repeat(2);

const ARTICLE = `<!doctype html><meta charset="utf-8"><title>Blog Exemplo | Reportagem</title>
<style>body{margin:0;font:16px system-ui}.escondido{display:none}.share-buttons{background:#0f0}</style>
<header><a href="/">Início</a></header>
<nav><a href="/a">Menu A</a> <a href="/b">Menu B</a></nav>
<div id="topo-ad" class="publicidade">COMPRE JÁ!!! COMPRE JÁ!!! COMPRE JÁ!!! COMPRE JÁ!!! COMPRE JÁ!!!</div>
<main>
<article id="a1" onclick="window.pwned=(window.pwned||0)+1">
  <h1>Reportagem sobre navegadores leves</h1>
  <p>${LONG(1)}Veja <a href="https://fonte.exemplo.org/estudo?id=1">o estudo</a> e <a href="/interno/pagina">outra página</a>, mas não <a href="javascript:window.pwned=99">este link</a>.</p>
  <h3>Um subtítulo</h3>
  <p style="position:fixed;inset:0;z-index:99999;background:red" onmouseover="window.pwned=77">${LONG(2)}</p>
  <img id="foto" src="${HOST}/foto.svg" alt="Uma foto grande">
  <img id="pixel" src="${HOST}/pixel.svg" width="1" height="1" alt="">
  <img id="lazy" data-src="${HOST}/lazy.svg" alt="Imagem carregada depois">
  <p class="escondido">TEXTO ESCONDIDO PELO SITE QUE NÃO DEVE APARECER NA LEITURA, mesmo sendo bem comprido assim.</p>
  <div class="share-buttons"><p>COMPARTILHE NAS REDES SOCIAIS COMPARTILHE NAS REDES SOCIAIS COMPARTILHE NAS REDES</p></div>
  <blockquote>${LONG(3)}</blockquote>
  <ul><li>Primeiro item</li><li>Segundo item</li></ul>
  <pre>let a = 1;\nlet b = 2;</pre>
  <table><tr><th>Nome</th><th>Valor</th></tr><tr><td>Leve</td><td>10</td></tr></table>
  <form><input value="campo"><button>ENVIAR FORMULÁRIO</button></form>
  <p>${LONG(4)}</p>
</article>
<aside id="lateral">${Array.from({ length: 12 }, (_, i) => `<p><a href="/mais/${i}">Mais uma notícia de outro assunto qualquer número ${i}, só link, só link, só link</a></p>`).join('')}</aside>
</main>
<footer>Rodapé do site com direitos reservados e mais um monte de texto de rodapé.</footer>`;

const NO_TEXT = `<!doctype html><meta charset="utf-8"><title>App</title>
<body style="margin:0"><div id="app" style="height:2000px">Painel: 12 itens. <button>Ok</button></div>`;

function fake(url) {
  const html = (body, headers = {}) => ({ contentType: 'text/html; charset=utf-8', body, headers });
  const svg = (w, h) => ({ contentType: 'image/svg+xml', body: `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="#69c"/></svg>` });
  if (url === HOST + '/post') return html(ARTICLE);
  if (url === HOST + '/csp') {
    return html(ARTICLE, { 'Content-Security-Policy': "default-src 'none'; img-src https:; style-src 'none'" });
  }
  if (url === HOST + '/app') return html(NO_TEXT);
  if (url.endsWith('/foto.svg')) return svg(400, 240);
  if (url.endsWith('/lazy.svg')) return svg(300, 200);
  if (url.endsWith('/pixel.svg')) return svg(1, 1);
  return { contentType: 'text/plain', body: '' };
}

const step = text => console.log('ok -', text);

(async () => {
  const browser = await chromium.launch();
  const errors = [];
  const open = async (url, viewport = { width: 1100, height: 700 }) => {
    const page = await browser.newPage({ viewport });
    page.on('pageerror', e => errors.push(e.message));
    await page.route('**/*', route => route.fulfill(fake(route.request().url())));
    await page.goto(url);
    return page;
  };
  // evaluate() usa eval por dentro: sob CSP rígida lê-se o resultado pelo DOM, não pelo retorno
  const run = page => page.evaluate(script);
  const shadow = page => page.locator('#pluma-reader-host');
  const text = (page, selector) => shadow(page).locator(selector).first().textContent();

  let page = await open(HOST + '/post');
  assert.equal(await page.locator('#pluma-reader-host').count(), 0, 'nada aparece sozinho');
  const overflowBefore = await page.evaluate(() => document.documentElement.style.overflow);
  const sheetsBefore = await page.evaluate(() => document.adoptedStyleSheets.length);

  await run(page);
  await shadow(page).locator('article').waitFor();
  assert.equal(await page.locator('#pluma-reader-host').count(), 1);
  step('abre a tela de leitura por cima da página');

  // título e texto principal
  assert.equal(await text(page, 'article h1'), 'Reportagem sobre navegadores leves');
  const body = await shadow(page).locator('article').innerText();
  for (const n of [1, 2, 3, 4]) assert.ok(body.includes(`Parágrafo ${n}:`), `parágrafo ${n}`);
  assert.ok(body.includes('Um subtítulo') && body.includes('Primeiro item') && body.includes('let b = 2;') && body.includes('Leve'));
  assert.equal(await shadow(page).locator('article h2').count(), 0, 'o título repetido dentro do texto foi tirado');
  assert.equal(await shadow(page).locator('article h3').count(), 1);
  assert.equal(await shadow(page).locator('article ul li').count(), 2);
  assert.equal(await shadow(page).locator('article blockquote').count(), 1);
  assert.equal(await shadow(page).locator('article table td').count(), 2);
  step('título, parágrafos, subtítulo, lista, citação, código e tabela chegam à leitura');

  // o lixo fica de fora
  for (const lixo of ['COMPRE JÁ', 'Menu A', 'Início', 'TEXTO ESCONDIDO', 'COMPARTILHE', 'ENVIAR FORMULÁRIO', 'Mais uma notícia', 'Rodapé do site']) {
    assert.ok(!body.includes(lixo), `não deveria ter: ${lixo}`);
  }
  step('anúncio, menu, rodapé, lateral, texto escondido, botões de compartilhar e formulário ficam de fora');

  // links e imagens
  const links = await shadow(page).locator('article a').evaluateAll(list => list.map(a => [a.textContent, a.getAttribute('href'), a.getAttribute('rel')]));
  assert.deepEqual(links.map(l => l[1]), ['https://fonte.exemplo.org/estudo?id=1', HOST + '/interno/pagina']);
  assert.ok(links.every(l => l[2] === 'noopener noreferrer'));
  assert.ok(body.includes('este link'), 'o texto do link perigoso continua, sem o link');
  const images = await shadow(page).locator('article img').evaluateAll(list => list.map(i => [i.getAttribute('src'), i.getAttribute('alt'), i.getAttribute('referrerpolicy')]));
  assert.deepEqual(images.map(i => i[0]), [HOST + '/foto.svg', HOST + '/lazy.svg'], 'foto e imagem preguiçosa entram; o pixel de rastreio não');
  assert.ok(images.every(i => i[2] === 'no-referrer'));
  step('links http/https viram links seguros, javascript: vira texto, imagens grandes entram e o pixel não');

  // nada do site vem junto: atributos de evento, estilos e a posição "fixa" do parágrafo
  const hostile = await shadow(page).locator('article > div *').evaluateAll(list => list.filter(e => [...e.attributes].some(a => /^on|^style$|^id$|^class$/.test(a.name))).length);
  assert.equal(hostile, 0, 'nenhum elemento copiado leva atributo do site');
  await shadow(page).locator('article p').nth(2).click();
  await shadow(page).locator('article p').nth(2).hover();
  assert.equal(await page.evaluate(() => window.pwned), undefined, 'cliques na leitura não disparam o código da página');
  const covers = await shadow(page).locator('article p').nth(2).evaluate(e => getComputedStyle(e).position);
  assert.equal(covers, 'static');
  step('atributos de evento, estilo e id do site não são copiados (nada dispara)');

  // a página de trás não rola nem recebe Tab; os botões funcionam
  assert.equal(await page.evaluate(() => document.documentElement.style.overflow), 'hidden');
  assert.equal(await page.evaluate(() => document.body.inert), true);
  const size = () => shadow(page).locator('.wrap').evaluate(e => e.style.getPropertyValue('--size'));
  assert.equal(await size(), '');
  await shadow(page).getByRole('button', { name: 'Letra maior' }).click();
  assert.equal(await size(), '22px');
  await shadow(page).getByRole('button', { name: 'Letra menor' }).click();
  await shadow(page).getByRole('button', { name: 'Letra menor' }).click();
  assert.equal(await size(), '18px');
  await page.keyboard.press('+');
  assert.equal(await size(), '20px', 'a tecla + também aumenta');
  const wrapClass = () => shadow(page).locator('.wrap').getAttribute('class');
  assert.equal(await wrapClass(), 'wrap claro');
  const theme = shadow(page).getByRole('button', { name: 'Trocar o tema de cores' });
  await theme.click();
  assert.equal(await wrapClass(), 'wrap sepia');
  await theme.click();
  assert.equal(await wrapClass(), 'wrap escuro');
  assert.equal(await theme.textContent(), 'Escuro');
  const bg = await shadow(page).locator('.wrap').evaluate(e => getComputedStyle(e).backgroundColor);
  assert.equal(bg, 'rgb(22, 24, 27)');
  await theme.click();
  assert.equal(await wrapClass(), 'wrap claro');
  step('letra maior/menor (botões e teclas), três temas de cores');

  // imprimir só a leitura: a página some na impressão
  await page.emulateMedia({ media: 'print' });
  assert.equal(await page.evaluate(() => getComputedStyle(document.body).display), 'none', 'a página original não imprime');
  assert.equal(await shadow(page).locator('.bar').evaluate(e => getComputedStyle(e).display), 'none', 'a barra de botões não imprime');
  assert.equal(await shadow(page).locator('.wrap').evaluate(e => getComputedStyle(e).position), 'static');
  await page.emulateMedia({ media: 'screen' });
  step('na impressão só o texto da leitura aparece');

  // rodar de novo fecha e devolve tudo
  await run(page);
  await page.waitForFunction(() => !document.getElementById('pluma-reader-host'));
  assert.equal(await page.evaluate(() => document.documentElement.style.overflow), overflowBefore);
  assert.equal(await page.evaluate(() => document.body.inert), false);
  assert.equal(await page.evaluate(() => document.adoptedStyleSheets.length), sheetsBefore, 'a folha de impressão sai junto');
  step('apertar de novo fecha e devolve a rolagem, o foco e os estilos da página');

  // Esc e botão Fechar
  await run(page);
  await shadow(page).locator('article').waitFor();
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => !document.getElementById('pluma-reader-host'));
  await run(page);
  await shadow(page).locator('article').waitFor();
  await shadow(page).getByRole('button', { name: /Fechar o modo leitura/ }).click();
  await page.waitForFunction(() => !document.getElementById('pluma-reader-host'));
  assert.equal(await page.evaluate(() => document.documentElement.style.overflow), overflowBefore);
  // (a lateral, só de links, nunca virou o "texto principal": o texto dela não apareceu na leitura acima)
  await page.close();
  step('Esc e o botão Fechar também fecham');

  // site com CSP que proíbe estilos: a leitura continua bem formatada
  page = await open(HOST + '/csp');
  await run(page);
  await shadow(page).locator('article').waitFor();
  assert.equal(await shadow(page).locator('article').evaluate(e => getComputedStyle(e).maxWidth), '672px', 'estilo da leitura vale mesmo sob CSP');
  assert.equal(await shadow(page).locator('article img').count(), 2);
  await page.emulateMedia({ media: 'print' });
  assert.equal(await page.evaluate(() => getComputedStyle(document.body).display), 'none', 'folha de impressão também vale sob CSP');
  await page.close();
  step('com a política de segurança (CSP) do site bloqueando estilos, a leitura continua estilizada');

  // página sem texto: aviso que some sozinho (ou ao clicar)
  page = await open(HOST + '/app');
  await run(page);
  await shadow(page).locator('.msg').waitFor();
  assert.match(await text(page, '.msg'), /não parece ter um texto/);
  assert.equal(await page.evaluate(() => document.documentElement.style.overflow), '', 'a página não é travada');
  assert.equal(await page.evaluate(() => document.body.inert), false);
  await shadow(page).locator('.msg').click();
  await page.waitForFunction(() => !document.getElementById('pluma-reader-host'));
  await run(page);
  await shadow(page).locator('.msg').waitFor();
  await page.waitForFunction(() => !document.getElementById('pluma-reader-host'), null, { timeout: 6000 });
  step('página sem texto: avisa, não trava a página e o aviso some sozinho');

  // página em branco e sem corpo não dá erro
  const blank = await browser.newPage();
  blank.on('pageerror', e => errors.push(e.message));
  await blank.setContent('');
  await run(blank);
  await blank.waitForFunction(() => !document.getElementById('pluma-reader-host'), null, { timeout: 6000 });
  step('página vazia não dá erro');

  await browser.close();
  assert.deepEqual(errors, [], 'erros de script na página');
  console.log('\nTUDO CERTO.');
})().catch(error => {
  console.error('FALHOU:', error.message);
  process.exit(1);
});
