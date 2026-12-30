// Teste em Chromium do "Bloquear elemento": o script de core/src/picker.js (o mesmo que o
// Pluma injeta na página) rodando numa página falsa, com um `window.ipc` de mentira.
//
//   node testes/picker.js

const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const assert = require('assert/strict');

const SOURCE = fs.readFileSync(path.join(__dirname, '../core/src/picker.js'), 'utf8');
const script = (token, priv) => SOURCE.replace('__TOKEN__', token).replace('__PRIVATE__', String(priv));

const PAGE = `<!doctype html><html><head><style>
  body{margin:0;font:16px sans-serif;min-height:100vh}
  #site{padding:20px}
  .banner-topo{position:absolute;left:400px;top:0;width:300px;height:60px;background:#fc0}
  .row{height:40px;margin:5px;background:#ddd}
  .modal-ad{position:fixed;left:0;top:0;width:100vw;height:100vh;background:rgba(0,0,0,.01)}
  .xk3jd9s7q{display:inline-block;width:100px;height:30px;background:#9cf}
  .promo{position:absolute;left:300px;top:200px;width:100px;height:40px;background:#f66}
  #sidebar{position:absolute;right:0;top:100px;width:200px;height:200px;background:#cfc}
</style></head><body>
<div id="site"><div class="banner-topo" id="ban">Anúncio</div>
<div class="row" id="a">um</div><div class="row">dois</div><div class="row">tres</div>
<div class="promo" id="div-gpt-ad-1234567">promo</div>
<div id="sidebar"><span class="xk3jd9s7q">aleatório</span><span>texto</span></div>
<iframe id="frame" srcdoc="<p>dentro</p>" style="position:absolute;left:400px;top:400px;width:200px;height:100px;border:0"></iframe>
</div>
<script>window.pageClicks=0;document.addEventListener('click',()=>window.pageClicks++,true);</script>
</body></html>`;

(async () => {
  const browser = await chromium.launch();
  const open = async () => {
    const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    await page.setContent(PAGE);
    await page.evaluate(() => {
      window.sent = [];
      Object.defineProperty(window, 'ipc', { value: { postMessage: m => window.sent.push(m) } });
    });
    return page;
  };
  const click = (page, x, y) => page.mouse.click(x, y);
  const visible = (page, sel) => page.evaluate(s => {
    const el = document.querySelector(s);
    return !!el && getComputedStyle(el).display !== 'none';
  }, sel);

  // 1. escolher um elemento e bloquear
  {
    const page = await open();
    await page.evaluate(script('abc123', false));
    assert.equal(await page.locator('pluma-picker').count(), 1, 'a barra aparece');
    // passar o mouse não clica na página; clicar escolhe e não chega ao site
    await page.mouse.move(100, 45);
    await click(page, 100, 45); // a linha "um"
    assert.equal(await page.evaluate(() => window.pageClicks), 0, 'o clique não chega ao site');
    assert.deepEqual(await page.evaluate(() => window.sent), [], 'nada é enviado antes de confirmar');
    // Enter confirma
    await page.keyboard.press('Enter');
    const sent = await page.evaluate(() => window.sent);
    assert.equal(sent.length, 1);
    const [tag, token, selector] = sent[0].split('\t');
    assert.equal(tag, 'pluma-pick');
    assert.equal(token, 'abc123');
    assert.equal(selector, '#a', 'id estável vira #id: ' + selector);
    assert.equal(await visible(page, '#a'), false, 'o elemento some na hora');
    assert.equal(await visible(page, '#sidebar'), true, 'o resto fica');
    await page.waitForTimeout(2100);
    assert.equal(await page.locator('pluma-picker').count(), 0, 'a barra se retira sozinha');
    await page.close();
  }

  // 2. Esc cancela e avisa o Pluma
  {
    const page = await open();
    await page.evaluate(script('t2', false));
    await page.keyboard.press('Escape');
    assert.deepEqual(await page.evaluate(() => window.sent), ['pluma-pick\tt2\t']);
    assert.equal(await page.locator('pluma-picker').count(), 0);
    assert.equal(await visible(page, '#a'), true);
    await page.close();
  }

  // 3. nomes aleatórios de classe não servem; sem id estável usa o caminho da página
  {
    const page = await open();
    await page.evaluate(script('t3', false));
    await click(page, 620, 110); // o span de classe aleatória, na barra lateral
    await page.keyboard.press('Enter');
    const sel = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.ok(!sel.includes('xk3jd9s7q'), 'classe aleatória ignorada: ' + sel);
    assert.equal(await page.evaluate(x => document.querySelectorAll(x).length, sel), 1, 'seletor único: ' + sel);
    assert.equal(await visible(page, '.xk3jd9s7q'), false);
    await page.close();
  }

  // 3b. ids que mudam a cada carregamento (muitos números) também são ignorados
  {
    const page = await open();
    await page.evaluate(script('t3b', false));
    await click(page, 350, 220);
    await page.keyboard.press('Enter');
    const sel = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.ok(!sel.includes('1234567'), 'id com números ignorado: ' + sel);
    assert.ok(sel.includes('promo'), 'usa a classe estável: ' + sel);
    await page.close();
  }

  // 4. a regra gerada, numa página nova igual, acha exatamente o elemento escolhido
  {
    for (const [x, y, text] of [[100, 90, 'dois'], [100, 135, 'tres']]) {
      const first = await open();
      await first.evaluate(script('t4', false));
      await click(first, x, y);
      await first.keyboard.press('Enter');
      const sel = (await first.evaluate(() => window.sent))[0].split('\t')[2];
      const second = await open();
      const hit = await second.evaluate(s => {
        const list = document.querySelectorAll(s);
        return [list.length, list[0] && list[0].textContent];
      }, sel);
      assert.deepEqual(hit, [1, text], text + ': ' + sel);
      await first.close();
      await second.close();
    }
  }

  // 5. camada transparente por cima de tudo: dá para escolher a de baixo ("Menor")
  {
    const page = await open();
    await page.evaluate(() => {
      const d = document.createElement('div');
      d.className = 'modal-ad';
      d.id = 'cover-ad';
      document.body.appendChild(d);
    });
    await page.evaluate(script('t5', false));
    await click(page, 100, 45);
    // a barra mostra a camada; Enter bloqueia o que está por cima
    await page.keyboard.press('Enter');
    const sel = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.equal(sel, '#cover-ad');
    assert.equal(await visible(page, '#cover-ad'), false);
    // depois que a barra sai, a linha de baixo recebe cliques normalmente
    await page.waitForTimeout(2100);
    assert.equal(await page.evaluate(() => document.elementFromPoint(100, 45).id), 'a');
    await page.close();
  }

  // 6. quadro de anúncio (iframe): o clique escolhe o próprio quadro e não entra nele
  {
    const page = await open();
    await page.evaluate(script('t6', false));
    await click(page, 500, 450);
    await page.keyboard.press('Enter');
    const sel = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.equal(sel, '#frame');
    assert.equal(await visible(page, '#frame'), false);
    await page.close();
  }

  // 7. página inteira não pode ser escolhida
  {
    const page = await open();
    await page.evaluate(script('t7', false));
    await click(page, 40, 560); // espaço em branco: só o corpo da página
    await page.keyboard.press('Enter');
    assert.deepEqual(await page.evaluate(() => window.sent), [], 'nada é enviado para a página inteira');
    await page.keyboard.press('Escape');
    await page.close();
  }

  // 8. rodar de novo troca a barra antiga em vez de empilhar
  {
    const page = await open();
    await page.evaluate(script('um', false));
    await page.evaluate(script('dois', false));
    assert.equal(await page.locator('pluma-picker').count(), 1);
    await click(page, 100, 45);
    await page.keyboard.press('Enter');
    const sent = await page.evaluate(() => window.sent);
    assert.equal(sent.length, 1, 'só a barra nova responde');
    assert.ok(sent[0].startsWith('pluma-pick\tdois\t'));
    await page.close();
  }

  // 9. a barra é inalcançável pelo site (sombra fechada) e o CSS do site não a esconde
  {
    const page = await open();
    await page.addStyleTag({ content: '*{display:none!important}pluma-picker{display:none!important}' });
    await page.evaluate(script('t9', false));
    const shown = await page.evaluate(() => {
      const el = document.querySelector('pluma-picker');
      return el.shadowRoot === null && getComputedStyle(el).display;
    });
    assert.equal(shown, 'block', 'sombra fechada e barra visível mesmo com CSS hostil');
    await page.close();
  }

  // 10. página com Content-Security-Policy: o botão ainda esconde (folha de estilo construída)
  {
    const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    await page.addInitScript(() => {
      window.sent = [];
      Object.defineProperty(window, 'ipc', { value: { postMessage: m => window.sent.push(m) } });
    });
    await page.route('http://csp.test/', route =>
      route.fulfill({
        contentType: 'text/html',
        headers: { 'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'" },
        body: PAGE.replace(/<script>.*<\/script>/s, ''),
      })
    );
    await page.goto('http://csp.test/');
    await page.evaluate(script('t10', true));
    await click(page, 100, 45);
    await page.keyboard.press('Enter');
    assert.equal(await visible(page, '#a'), false, 'esconde mesmo com CSP');
    await page.close();
  }

  // 11. os botões da barra: Maior, Menor, Cancelar (aqui a sombra é aberta só para o teste poder clicar)
  {
    const page = await open();
    await page.evaluate(() => {
      const real = Element.prototype.attachShadow;
      Element.prototype.attachShadow = function (o) {
        return real.call(this, { ...o, mode: 'open' });
      };
    });
    await page.evaluate(script('t11', false));
    const button = name => page.getByRole('button', { name, exact: true });
    assert.equal(await button('Bloquear').isDisabled(), true, 'sem escolha não dá para bloquear');
    assert.equal(await button('Maior').isDisabled(), true);
    await click(page, 100, 90); // linha "dois"
    assert.equal(await button('Bloquear').isDisabled(), false);
    await button('Maior').click();
    await button('Menor').click(); // desfaz o "Maior"
    await button('Maior').click();
    await button('Bloquear').click();
    const sent = await page.evaluate(() => window.sent);
    assert.deepEqual(sent, ['pluma-pick\tt11\t#site'], 'Maior escolheu o bloco que contém a linha');
    await page.waitForTimeout(2100);
    await page.close();

    const second = await open();
    await second.evaluate(() => {
      const real = Element.prototype.attachShadow;
      Element.prototype.attachShadow = function (o) {
        return real.call(this, { ...o, mode: 'open' });
      };
    });
    await second.evaluate(script('t11b', false));
    await second.getByRole('button', { name: 'Cancelar', exact: true }).click();
    assert.deepEqual(await second.evaluate(() => window.sent), ['pluma-pick\tt11b\t']);
    assert.equal(await second.locator('pluma-picker').count(), 0);
    await second.close();
  }

  // 12. página sem nenhuma pista: nunca vira uma regra que vale para a página inteira
  {
    const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    await page.setContent('<style>body{margin:0}h1,p{margin:0;height:40px}</style><main><article><h1>Título</h1><p>um</p><p>dois</p></article></main>');
    await page.evaluate(() => {
      window.sent = [];
      Object.defineProperty(window, 'ipc', { value: { postMessage: m => window.sent.push(m) } });
    });
    await page.evaluate(script('t12', false));
    await click(page, 30, 20); // o título
    await page.keyboard.press('Enter');
    const first = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.ok(first.includes(' > '), 'não é só a tag: ' + first);
    assert.equal(await page.evaluate(s => document.querySelectorAll(s).length, first), 1);
    await page.waitForTimeout(2100);
    await page.evaluate(script('t12b', false));
    await click(page, 30, 60); // o segundo parágrafo (o título sumiu): só a posição o distingue
    await page.keyboard.press('Enter');
    const second = (await page.evaluate(() => window.sent))[1].split('\t')[2];
    assert.ok(second.includes('nth-of-type(2)'), second);
    assert.equal(await page.evaluate(s => document.querySelector(s).textContent, second), 'dois');
    await page.close();
  }

  // 13. nomes sorteados (como o #yfzuum do anúncio do exemplo) e quadros de outro site
  {
    const AD = 'https://ads.redepublicitaria.net';
    const open13 = async html => {
      const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
      await page.route('**/*', route => route.request().url().startsWith(AD)
        ? route.fulfill({ contentType: 'text/html', body: '<p>anuncio</p>' })
        : route.fulfill({ contentType: 'text/html', body: html }));
      await page.goto('https://flix.exemplo.com/p');
      await page.evaluate(() => {
        window.sent = [];
        Object.defineProperty(window, 'ipc', { value: { postMessage: m => window.sent.push(m) } });
      });
      return page;
    };
    const frames = `<style>body{margin:0}.r{height:30px}</style><div class="r">topo</div>
      <div id="yfzuum"><div><iframe id="ad" src="${AD}/slot?x=1" width="300" height="250" style="border:0;display:block"></iframe></div></div>
      <div id="wrapper-anuncio" style="margin-top:10px"><div><span id="miolo" style="display:block;height:30px;width:200px">texto</span></div></div>`;

    // o quadro de outro site vira uma regra pelo endereço de quem o entrega, não pelo id sorteado
    const page = await open13(frames);
    await page.evaluate(script('t13', false));
    await click(page, 100, 150); // dentro do quadro de 300x250
    await page.keyboard.press('Enter');
    const frame = (await page.evaluate(() => window.sent))[0].split('\t')[2];
    assert.equal(frame, 'iframe[src*="redepublicitaria.net"]', frame);
    assert.equal(await page.evaluate(() => getComputedStyle(document.querySelector('#ad')).display), 'none');
    await page.close();

    // um nome de verdade ("wrapper-anuncio") continua valendo
    const second = await open13(frames);
    await second.evaluate(script('t13b', false));
    await click(second, 40, 305); // o texto de dentro de #wrapper-anuncio
    await second.keyboard.press('Enter');
    const inner = (await second.evaluate(() => window.sent))[0].split('\t')[2];
    assert.equal(inner, '#miolo', inner);
    await second.close();

    const named = await open13(frames.replace('id="miolo"', ''));
    await named.evaluate(script('t13n', false));
    await click(named, 40, 305);
    await named.keyboard.press('Enter');
    const viaName = (await named.evaluate(() => window.sent))[0].split('\t')[2];
    assert.ok(viaName.startsWith('#wrapper-anuncio'), viaName);
    await named.close();

    const third = await open13(frames);
    await third.evaluate(script('t13c', false));
    await third.evaluate(() => { document.querySelector('#ad').remove(); });
    await third.evaluate(() => {
      const d = document.querySelector('#yfzuum');
      d.innerHTML = '<span style="display:block;height:40px;width:200px">oi</span>';
    });
    await click(third, 50, 50);
    await third.keyboard.press('Enter');
    const nameless = (await third.evaluate(() => window.sent))[0].split('\t')[2];
    assert.ok(!nameless.includes('yfzuum'), 'id sorteado não entra na regra: ' + nameless);
    await third.close();
  }

  await browser.close();
  console.log('TUDO CERTO (picker)');
})().catch(e => {
  console.error(e);
  process.exit(1);
});
