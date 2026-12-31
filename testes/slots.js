// Teste das caixas de publicidade (core/src/slots.js) em Chromium: uma página parecida com a
// do exemplo do usuário (rótulo "PUBLICIDADE" sobre um quadro 300x250 com id sorteado) e várias
// armadilhas que NÃO podem sumir.
//
//   node testes/slots.js

const { chromium } = require('playwright');
const path = require('path');
const fs = require('fs');
const assert = require('assert/strict');

const code = fs.readFileSync(path.join(__dirname, '../core/src/slots.js'), 'utf8').trimEnd();
const script = `${code}({"labels":true,"frames":true});`;
const HOST = 'https://flix.exemplo.com';
const ADS = 'https://ads.redepublicitaria.net';

const AD_FRAME = (id, w = 300, h = 250) => `<iframe id="${id}" src="${ADS}/slot?id=${id}" width="${w}" height="${h}" style="border:0"></iframe>`;
const PARAGRAPH = 'Este é um parágrafo comum da página, com bastante texto para valer como conteúdo de verdade e não como rótulo de nada. ';

const PAGE = `<!doctype html><meta charset="utf-8"><title>Flix</title>
<style>body{margin:0;font:16px system-ui;background:#111;color:#eee} .rotulo{font-size:10px;color:#999;text-align:center;letter-spacing:1px}
 .caixa{width:300px;margin:0 auto} #hero{height:200px;background:#333}</style>
<nav><a href="/">Início</a> <a href="/p">Publicidade</a> <a href="/s">Sponsored</a></nav>
<main id="conteudo">
  <h1>Os homicídios de Åre</h1>
  <!-- o exemplo da captura: rótulo + caixa com id sorteado + quadro 300x250 de outro site -->
  <div id="envoltorio-1">
    <div class="rotulo">PUBLICIDADE</div>
    <div id="yfzuum"><div>${AD_FRAME('ad1')}</div></div>
  </div>
  <div id="hero">herói</div>
  <p id="p1">${PARAGRAPH.repeat(3)}Falamos de publicidade neste parágrafo inteiro sem ser um rótulo.</p>
  <!-- rótulo dentro de um bloco cheio de texto: só o rótulo e o irmão com a imagem somem -->
  <section id="mistura">
    <p id="p2">${PARAGRAPH.repeat(3)}</p>
    <span class="rotulo" id="rot2">Anúncio</span>
    <div id="slot2"><img id="banner2" alt="" width="300" height="100" src="${HOST}/b.svg"></div>
    <p id="p3">${PARAGRAPH.repeat(2)}</p>
  </section>
  <!-- quadros sem rótulo: só o tamanho e o dono do quadro -->
  <div id="caixa3" class="caixa">${AD_FRAME('ad3', 728, 90)}</div>
  <div id="caixa-borda" class="caixa"><iframe id="ad-borda" src="${ADS}/borda" width="300" height="250"></iframe></div>
  <div id="seguro-youtube" class="caixa"><iframe id="yt" src="https://www.youtube.com/embed/abc" width="300" height="250"></iframe></div>
  <div id="mesmo-site" class="caixa"><iframe id="proprio" src="${HOST}/widget" width="300" height="250"></iframe></div>
  <div id="subdominio" class="caixa"><iframe id="sub" src="https://widgets.exemplo.com/caixa" width="300" height="250"></iframe></div>
  <div id="vimeo" class="caixa"><iframe id="vim" src="https://player.vimeo.com/video/123" width="300" height="250"></iframe></div>
  <div id="incorporado" class="caixa"><iframe id="inc" src="https://site-desconhecido.org/embed/abc" width="300" height="250"></iframe></div>
  <div id="captcha" class="caixa"><iframe id="cap" src="https://www.google.com/recaptcha/api2/anchor" width="300" height="250"></iframe></div>
  <div id="fora-do-tamanho" class="caixa"><iframe id="grande" src="${ADS}/widget" width="640" height="360"></iframe></div>
  <div id="tela-cheia" class="caixa"><iframe id="player" src="${ADS}/player" width="300" height="250" allowfullscreen></iframe></div>
  <!-- player de vídeo com rótulo ao lado: o vídeo nunca some -->
  <div id="video-wrap"><div class="rotulo" id="rot4">Publicidade</div><video id="v" width="300" height="150"></video></div>
  <!-- rótulo ao lado de um bloco com formulário e imagem: não é caixa de anúncio -->
  <div id="com-form"><span class="rotulo" id="rot7">Publicidade</span><div id="bloco-form"><form id="f2"><input name="q"><img id="img-form" alt="" width="40" height="40" src="${HOST}/b.svg"></form></div></div>
  <!-- rótulo dentro de um link (cartão de matéria patrocinada que o usuário abre de propósito) -->
  <a id="cartao" href="/materia"><span class="rotulo" id="rot6">Publicidade</span><img id="img-cartao" alt="" width="300" height="100" src="${HOST}/b.svg"></a>
  <!-- o que sobrava na Zunderflix: o rótulo é TEXTO DO PRÓPRIO contêiner (que tem altura fixa) e o quadro está dentro -->
  <div id="zz-a" style="height:330px;text-align:center">PUBLICIDADE<div id="zz-a-in"><div>${AD_FRAME('ad-zz-a')}</div></div></div>
  <!-- rótulo escrito por CSS (::before), contêiner com altura mínima -->
  <style>#zz-b::before{content:"PUBLICIDADE";display:block;font-size:10px;text-align:center}</style>
  <div id="zz-b" style="min-height:300px"><div>${AD_FRAME('ad-zz-b')}</div></div>
  <!-- rótulo irmão, quadro numa caixa de altura fixa, tudo dentro de outra caixa -->
  <div id="zz-c"><span class="rotulo">Publicidade</span><div id="zz-c-box" style="height:280px"><div>${AD_FRAME('ad-zz-c')}</div></div></div>
  <!-- só o quadro, mas a caixa que o segura tem altura fixa maior que ele -->
  <div id="zz-d" style="height:320px;padding-top:20px"><div>${AD_FRAME('ad-zz-d')}</div></div>
  <!-- rótulo + imagem de banner que não tem tamanho de anúncio, numa caixa de altura fixa dentro de outra -->
  <div id="zz-i-fora" style="height:300px"><div id="zz-i" style="height:200px"><div class="rotulo">Publicidade</div><div><img id="zz-i-img" alt="" width="300" height="100" src="${HOST}/b.svg"></div></div></div>
  <!-- caixa enorme que só tem o anúncio: some o anúncio, a caixa grande fica (não é "caixa de anúncio") -->
  <div id="zz-j" style="min-height:720px"><div>${AD_FRAME('ad-zz-j')}</div></div>
  <!-- rótulo separado do quadro por uma caixa com texto: o rótulo vai junto, o texto fica -->
  <div id="zz-k"><div class="rotulo" id="zz-k-rot">Publicidade</div><section id="zz-k-sec"><div>${AD_FRAME('ad-zz-k')}</div><p id="zz-k-texto">${PARAGRAPH}</p></section></div>
  <!-- ARMADILHAS: a caixa que tem o quadro MAIS outra coisa não pode sumir inteira -->
  <div id="zz-e"><h3 id="zz-e-titulo">Veja também</h3><div>${AD_FRAME('ad-zz-e')}</div></div>
  <div id="zz-f"><p id="zz-f-texto">${PARAGRAPH}</p><div>${AD_FRAME('ad-zz-f')}</div></div>
  <div id="zz-g"><a id="zz-g-link" href="/assine" style="display:block;height:40px">Assine agora</a><div>${AD_FRAME('ad-zz-g')}</div></div>
  <div id="zz-h"><div>${AD_FRAME('ad-zz-h')}</div><img id="zz-h-img" alt="" width="200" height="60" src="${HOST}/b.svg"></div>
  <!-- o texto do rótulo dentro de formulário/botão não conta -->
  <form><label id="rot5">Anúncio</label><input></form>
</main>
<footer><a href="/anuncie">Anuncie</a> <span id="rodape-pub">Publicidade e Marketing</span></footer>`;

const step = text => console.log('ok -', text);

(async () => {
  const browser = await chromium.launch();
  const errors = [];
  const open = async (html, run = true) => {
    const page = await browser.newPage({ viewport: { width: 1100, height: 800 } });
    page.on('pageerror', e => errors.push(e.message));
    await page.route('**/*', route => {
      const url = route.request().url();
      if (url.endsWith('/b.svg')) return route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100"/>' });
      if (url.startsWith(HOST + '/page')) return route.fulfill({ contentType: 'text/html; charset=utf-8', body: html });
      return route.fulfill({ contentType: 'text/html', body: '<p>quadro</p>' });
    });
    await page.goto(HOST + '/page');
    if (run) await page.evaluate(script);
    return page;
  };
  const gone = (page, selector) => page.locator(selector).evaluate(e => e.getClientRects().length === 0).catch(() => true);
  const shown = async (page, selector) => !(await gone(page, selector));

  const page = await open(PAGE);
  await page.waitForTimeout(700);

  // o exemplo da captura
  assert.equal(await gone(page, '#envoltorio-1'), true, 'rótulo + caixa com id sorteado somem juntos');
  assert.equal(await gone(page, '#ad1'), true);
  assert.equal(await shown(page, '#hero'), true, 'o resto da página fica');
  step('"PUBLICIDADE" + caixa de id sorteado + quadro 300x250 de outro site: tudo some');

  // rótulo no meio de um bloco com texto
  assert.equal(await gone(page, '#rot2'), true);
  assert.equal(await gone(page, '#slot2'), true);
  assert.equal(await shown(page, '#mistura'), true);
  assert.equal(await shown(page, '#p2'), true);
  assert.equal(await shown(page, '#p3'), true);
  step('rótulo num bloco com texto: some só o rótulo e a imagem dele, o texto fica');

  // quadro sem rótulo, tamanho de anúncio
  assert.equal(await gone(page, '#caixa3'), true, 'quadro 728x90 de rede de anúncios');
  assert.equal(await gone(page, '#caixa-borda'), true, 'quadro com a borda padrão (304x254 por fora) também é reconhecido');
  step('quadro com tamanho de banner e dono de fora some, e a caixa vazia em volta também');

  // o caso da Zunderflix: sobravam o rótulo e o espaço em branco do tamanho do anúncio
  for (const [id, why] of [
    ['#zz-a', 'o texto "PUBLICIDADE" é do próprio contêiner de altura fixa'],
    ['#zz-b', 'rótulo escrito por CSS (::before) e altura mínima'],
    ['#zz-c', 'rótulo irmão + caixa de altura fixa'],
    ['#zz-d', 'caixa de altura fixa só com o quadro'],
  ]) assert.equal(await gone(page, id), true, `a caixa inteira some, sem deixar espaço: ${why}`);
  // não sobra espaço: nada com altura onde estavam
  const leftover = await page.evaluate(() => ['zz-a', 'zz-b', 'zz-c', 'zz-d'].map(id => document.getElementById(id).getBoundingClientRect().height));
  assert.deepEqual(leftover, [0, 0, 0, 0]);
  step('caixa do anúncio com rótulo (texto ou CSS) e altura fixa: some inteira, sem rótulo nem espaço sobrando');

  assert.equal(await gone(page, '#zz-i-fora'), true, 'rótulo + imagem: sobe até a caixa que só tem isso');
  assert.equal(await gone(page, '#ad-zz-j'), true);
  assert.equal(await shown(page, '#zz-j'), true, 'caixa enorme (mais da metade da tela) não é escondida inteira');
  assert.equal(await gone(page, '#ad-zz-k'), true);
  assert.equal(await gone(page, '#zz-k-rot'), true, 'rótulo que ficou sozinho ao lado do quadro escondido também some');
  assert.equal(await shown(page, '#zz-k-texto'), true);
  assert.equal(await shown(page, '#zz-k-sec'), true);
  step('rótulo com imagem sobe até a caixa certa; caixa enorme fica; rótulo sozinho some; o texto fica');

  // armadilhas: o quadro some, mas o que não é anúncio na mesma caixa fica
  for (const [id, frame, keep, why] of [
    ['#zz-e', '#ad-zz-e', '#zz-e-titulo', 'título ao lado'],
    ['#zz-f', '#ad-zz-f', '#zz-f-texto', 'parágrafo ao lado'],
    ['#zz-g', '#ad-zz-g', '#zz-g-link', 'link ao lado'],
    ['#zz-h', '#ad-zz-h', '#zz-h-img', 'imagem ao lado'],
  ]) {
    assert.equal(await gone(page, frame), true, `o quadro de anúncio some (${why})`);
    assert.equal(await shown(page, keep), true, `não podia sumir: ${why}`);
    assert.equal(await shown(page, id), true, `a caixa com outro conteúdo não some inteira: ${why}`);
  }
  step('a caixa que tem o anúncio e também título, texto, link ou imagem não some inteira');

  // o que não pode sumir
  for (const [selector, why] of [
    ['#seguro-youtube', 'YouTube'], ['#mesmo-site', 'quadro do próprio site'], ['#captcha', 'captcha'],
    ['#subdominio', 'quadro de subdomínio do próprio site'], ['#vimeo', 'Vimeo (domínio seguro)'], ['#incorporado', 'caminho /embed/ de domínio desconhecido'],
    ['#fora-do-tamanho', 'tamanho que não é de anúncio'], ['#tela-cheia', 'quadro com tela cheia (player)'],
    ['#v', 'vídeo'], ['#video-wrap', 'caixa do vídeo'], ['#p1', 'parágrafo que cita publicidade'],
    ['#rot5', 'rótulo em formulário'], ['#rot7', 'rótulo ao lado de formulário'], ['#bloco-form', 'bloco com formulário'], ['#rot6', 'rótulo dentro de link'], ['#cartao', 'cartão que é link'], ['#rodape-pub', 'frase do rodapé'], ['#conteudo', 'o conteúdo principal'],
    ['nav', 'menu com links Publicidade/Sponsored'],
  ]) assert.equal(await shown(page, selector), true, `não podia sumir: ${why}`);
  const links = await page.locator('nav a').count();
  assert.equal(links, 3);
  step('YouTube, captcha, quadro do próprio site, tamanho comum, vídeo, formulário, menus e frases ficam');

  // anúncio que chega depois (como os de verdade)
  await page.evaluate(({ ad }) => {
    const wrap = document.createElement('div');
    wrap.id = 'tardio';
    wrap.innerHTML = '<span class="rotulo">Publicidade</span><div id="qwxrtp"><div></div></div>';
    document.getElementById('conteudo').appendChild(wrap);
    wrap.querySelector('#qwxrtp > div').innerHTML = ad;
  }, { ad: AD_FRAME('ad9', 300, 250) });
  await page.waitForFunction(() => getComputedStyle(document.getElementById('tardio')).display === 'none', null, { timeout: 4000 });
  step('anúncio que aparece depois também some');

  // dois nomes sorteados diferentes na "próxima visita": mesma coisa
  const second = await open(PAGE.replace(/yfzuum/g, 'kqpvdd').replace(/envoltorio-1/g, 'wrap-zz').replace(/ad1/g, 'a9f3'));
  await second.waitForTimeout(500);
  assert.equal(await gone(second, '#wrap-zz'), true);
  await second.close();
  step('com outros nomes sorteados na visita seguinte, continua sumindo');

  // desligado: nada acontece
  const off = await open(PAGE, false);
  await off.waitForTimeout(500);
  assert.equal(await shown(off, '#envoltorio-1'), true, 'o script só age quando é enviado');
  await off.close();

  // página vazia, página sem corpo e quadros muito numerosos não dão erro
  const empty = await open('');
  await empty.waitForTimeout(300);
  await empty.close();
  const many = await open(`<body>${Array.from({ length: 400 }, (_, i) => `<div><iframe src="${ADS}/x${i}" width="300" height="250"></iframe></div>`).join('')}</body>`);
  await many.waitForTimeout(800);
  await many.close();
  step('página vazia e página com centenas de quadros não dão erro');

  // quadros em páginas dentro de outros quadros não são tocados (o Pluma só roda no quadro de cima)
  const nested = await browser.newPage();
  await nested.route('**/*', route => route.fulfill({ contentType: 'text/html', body: route.request().url().includes('inner') ? `<div class="rotulo">Publicidade</div><img width="300" height="250" src="${HOST}/b.svg">` : `<iframe id="f" src="${HOST}/inner" width="400" height="400"></iframe>` }));
  await nested.goto(HOST + '/outer');
  await nested.evaluate(script);
  await nested.waitForTimeout(400);
  assert.equal(await nested.frames()[1].evaluate(() => getComputedStyle(document.querySelector('.rotulo')).display), 'block');
  await nested.close();
  step('o que está dentro de quadros de outros sites não é tocado');

  await browser.close();
  assert.deepEqual(errors, [], 'erros de script na página');
  console.log('\nTUDO CERTO (caixas de publicidade).');
})().catch(error => {
  console.error('FALHOU:', error.message);
  process.exit(1);
});
