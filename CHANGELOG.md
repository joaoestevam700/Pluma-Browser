# Histórico de mudanças do Pluma

## 0.6.0 — 02/01/2027

**Novo**
- **Botão "Página para celular"** na barra do Pluma (ao lado do botão de imagem sobre imagem), sem precisar abrir o Inspecionar. Clique para ligar e clique de novo para desligar; o botão fica destacado enquanto está ligado. Atalho: **Ctrl+Shift+M**. Vale só para a aba em que você ligou: a página recarrega como se estivesse num celular (tela estreita no meio da janela, toque no lugar do mouse e identificação de celular Android), e as outras abas continuam normais. Uma aba com o celular ligado continua assim ao navegar e ao voltar do repouso. Se preferir, esconda o botão em Configurações → "Botões da barra" (o atalho continua funcionando).
- **Início no lugar de "Nova aba"**: a página inicial do Pluma agora se chama **Início** e a aba dela mostra a **casinha**, o mesmo desenho do botão ao lado de atualizar. Aba nova (Ctrl+T, botão +) abre o Início.

**Abas**
- **Fechar a última aba não fecha mais o navegador**: ao fechar todas as abas (Ctrl+W ou o X da aba), o Pluma abre um Início novo e fica com o endereço pronto para digitar. Para fechar o Pluma de verdade, use o X da janela (ou Alt+F4). Se a última aba era anônima, o Início que aparece é normal, nunca anônimo.

**Mudou**
- O atalho **Ctrl+Shift+M** agora liga a página para celular do Pluma. O Inspecionar (F12, Ctrl+Shift+I, Ctrl+Shift+C) continua abrindo as ferramentas do Edge para a página; a barra de aparelhos que elas têm não apareceu no seu Pluma, por isso o botão novo existe.

**Limites**
- Só conferido em um navegador de verdade (Chromium) e nos testes automáticos; o botão funcionando dentro do WebView2 no Windows ainda não foi visto. Se o botão não fizer nada, me conte.
- Se o Windows recusar o pedido, a aba volta ao normal sem mostrar aviso.
- Em tela dividida a página não fica estreita no meio, mas o restante (toque e identificação de celular) vale.

## 0.5.0 — 01/01/2027

**Novo**
- **Inspecionar e simular celular**: **F12**, **Ctrl+Shift+I** (ou Ctrl+Shift+C) e o item **Inspecionar** do botão direito abrem as ferramentas do desenvolvedor do Edge para a página: elementos, console, rede e a **barra de aparelhos** (o ícone de celular e tablet no alto das ferramentas, ou **Ctrl+Shift+M** lá dentro), que mostra o site como num celular ou tablet, igual ao Edge. Vale para as páginas, nunca para a barra do Pluma.

**Abas**
- **Arrastar qualquer aba**: antes só dava para arrastar a aba que já estava aberta; nas outras, o primeiro arrasto só trocava de aba e cancelava. Agora você segura e arrasta qualquer aba direto. Ela já aparece como ativa enquanto anda e vira a aba aberta ao soltar (Esc cancela e nada muda).

**Bloqueador**
- **"Bloquear elemento" com área**: além de clicar num item, agora dá para **segurar e arrastar** o mouse desenhando um retângulo, como a seleção da Área de Trabalho. Todo item que cabe (quase) inteiro na área é marcado e o botão **Bloquear** esconde todos de uma vez, e a caixa que só servia para segurá-los também fecha. A área vira uma regra só, então "Desfazer o último" em Configurações desfaz a área inteira. Itens que só aparecem em parte, ou que passam da borda, ficam de fora: arraste uma área maior para pegá-los. Esc no meio do arrasto só desiste da área.

## 0.4.0 — 30/12/2026

**Novo**
- **Mover as abas arrastando**, como nos outros navegadores: segure uma aba e arraste; uma linha mostra onde ela vai cair (Esc cancela). Funciona nas abas em cima e nas abas na vertical. Os grupos nunca são cortados: soltar uma aba no meio de um grupo a põe nele; soltar fora a tira dele. Arrastar o nome (a etiqueta colorida) de um grupo leva o grupo inteiro. A aba que você arrasta vira a aba ativa.
- **Atalhos de teclado das abas**: **Ctrl+Shift+PgUp / PgDn** levam a aba ativa um passo para o lado; **Ctrl+PgUp / PgDn** trocam de aba (como no Chrome).
- **Ícone novo do programa**: o mesmo logo da página inicial (pena branca no quadrado verde-azulado) na barra de tarefas, na janela e no `pluma.exe`. Se o Windows continuar mostrando o ícone antigo, desafixe e fixe o Pluma de novo na barra de tarefas (o Windows guarda ícones antigos).

**Bloqueador**
- **Some a caixa inteira do anúncio**, não só o anúncio: antes sobravam o rótulo "PUBLICIDADE" e um espaço em branco do tamanho do anúncio (caso da Zunderflix). Agora o Pluma sobe até a caixa que só existe para segurar o anúncio e esconde ela toda, mesmo quando o rótulo é um texto da própria caixa ou é escrito por CSS e a caixa tem altura fixa. Caixas que também têm título, texto, link ou imagem da página nunca somem inteiras.
- **"Bloquear elemento" fecha o espaço**: ao clicar num quadro de anúncio sozinho numa caixa, a escolha já começa na caixa (se ela tiver um nome firme) e, em todo caso, o espaço e o rótulo desaparecem na hora.

**Imagem sobre imagem**
- **Trava do site não vale mais**: a marca "não pode flutuar" é tirada do vídeo o tempo todo, mesmo que o site a recoloque; se o site mentir sobre ela, o Pluma pede ao navegador do mesmo jeito. Se o vídeo ainda não carregou, o Pluma espera um instante e tenta de novo.
- **Quadros liberados**: o Pluma passa a permitir o modo flutuante em todo quadro (player) que a página criar. Sites que proibiam isso no quadro do player (provável caso do Crunchyroll) agora devem deixar flutuar; se o aviso aparecer, recarregue a página (F5) e tente de novo.
- **Vídeos com DRM** (Crunchyroll, etc.): o Pluma tira a trava do site e pede o modo flutuante ao próprio navegador, como faz com qualquer vídeo. Ele não copia a imagem nem quebra a proteção do conteúdo (isso não é possível). Se o Windows recusar um vídeo com proteção por hardware, o aviso diz isso e mostra o código do motivo, para eu poder investigar.

## 0.3.0 — 29/12/2026

**Novo**
- **Botão direito completo**: em qualquer página, **"Traduzir para Português"** (ou o idioma que você escolher em Configurações, ou outro na hora pelo submenu) traduz a página inteira; **"Mostrar o original"** volta. Também: **Pesquisar "texto"** quando há texto selecionado, **Modo leitura**, e **Imagem sobre imagem** em cima de um vídeo. Atalhos: **F8** traduz e **Shift+F8** volta ao original. A tradução é feita pelo Google (ele fica sabendo o endereço da página), só para páginas `https://`.
- **Você escolhe os ícones da barra**: em Configurações, "Botões da barra", marque ou desmarque página inicial, estrela, escudo, bloquear elemento, modo leitura, imagem sobre imagem, tela dividida, histórico, favoritos, extensões e downloads. Os atalhos continuam funcionando.
- **Botões de minimizar, maximizar e fechar na linha das abas**, como nos outros navegadores. Arraste a faixa vazia para mover a janela e dê dois cliques nela para maximizar. Se preferir a barra comum do Windows, ligue "Usar a barra de título do Windows" em Configurações (ou abra o Pluma com `--barra-do-windows`).
- **Página inicial nova**: logo com a pena, nome "pluma.", busca com lupa e favoritos em quadradinhos com a inicial do site.
- O botão direito nas caixas de texto da barra (endereço, busca) agora tem copiar, colar e recortar.

**Bloqueador**
- **Esconde as caixas de "Publicidade"**: acha o espaço do anúncio pelo rótulo ("Publicidade", "Anúncio", "Sponsored"…) ou pelo tamanho de banner (300x250, 728x90, 160x600…) vindo de outro site, mesmo quando o site troca o nome da caixa a cada visita. Pode ser desligado em Configurações.
- **"Bloquear elemento" mais esperto**: ignora nomes sorteados (como `#yfzuum`) que mudam a cada visita e, num quadro de anúncio de outro site, cria a regra pelo endereço de quem o entrega, que não muda.
- Vídeos, formulários, menus e quadros de YouTube, Vimeo, captcha e do próprio site nunca são escondidos por essa busca.

**Imagem sobre imagem**
- Funciona também em sites que marcam o vídeo como "não pode flutuar" (como o Crunchyroll): o Pluma tira a marca na hora do clique. Se o site travou a marca, flutua uma cópia ao vivo do vídeo. Vídeos com proteção (DRM) travados pelo site não dá para forçar, e o Pluma avisa o motivo.

**Memória**
- Com a janela minimizada, todas as páginas passam para o nível de memória baixo.
- Abas paradas passam a dormir em 10 minutos (antes 15; você pode mudar em Configurações).
- Três recursos que gastam memória e rede sem você pedir ficam desligados (carregamento antecipado de páginas, procura por aparelhos de Cast e dicas de otimização).

## 0.2.0 — 26/12/2026

**Novo**
- **Botão de imagem sobre imagem (PiP)** na barra: acha o vídeo que está tocando na página (inclusive os que ficam dentro de quadros de outros sites) e o deixa flutuando numa janelinha. Se houver mais de um vídeo, mostra a lista para você escolher.
- **Modo leitura** (botão do livro ou F9): mostra só o título, o texto e as imagens da página, com letra maior/menor e três temas de cores. **Ctrl+P** abre a impressão (escolha a impressora "Salvar como PDF" para gerar um PDF).
- **Botão de Extensões** na barra, com o painel para instalar, ligar, desligar e abrir as opções de cada extensão.
- **Atualização automática**: o Pluma confere no GitHub se existe uma versão nova, mostra o que mudou e atualiza com um clique (ou ao fechar).
- **Página de novidades**: depois de cada atualização o Pluma mostra este histórico.
- **Endereço limpo**: tira `utm_`, `fbclid`, `gclid` e outros rastreadores dos links.
- **Modo só HTTPS** (opcional): sites que só abrem sem cadeado aparecem com um aviso antes.
- **Apagar dados dos sites ao fechar** (opcional): cookies e armazenamento dos sites, mantendo suas senhas, favoritos e extensões.
- **Listas extras** (opcional) contra avisos de cookies e outros incômodos.

**Bloqueador**
- Bloqueia janelas que abrem sozinhas (pop-ups e "pop-unders"): só abre se você clicou de verdade em algo clicável.
- Filtros avançados das listas: esconde avisos por texto (`:has-text`), sobe até o elemento pai (`:upward`), remove (`:remove`), `:xpath`, `:matches-css`, `:matches-attr`, `:min-text-length` e `:style`.
- Regras com prioridade (`$important`), `denyallow`, `from` e `to`.
- 11 novos "remendos" de página: travar pedidos de rede (`no-fetch-if`, `no-xhr-if`), aceitar avisos de cookies sozinho (`set-cookie`, `set-local-storage-item`, `set-session-storage-item`, `set-attr`), desligar links que abrem abas novas, `noeval`, `href-sanitizer`, acelerar contagens regressivas.

## 0.1.0 — versões anteriores

- Navegador leve com abas, abas verticais, grupos de abas e tela dividida.
- Bloqueador de anúncios com listas EasyList/uBlock (atualizadas sozinhas) e "Bloquear elemento".
- Downloads com painel, pausa e "perguntar onde salvar".
- Modo anônimo, economia de memória, zoom por site, busca na página.
- Instalador dentro do próprio programa e botão para torná-lo o navegador padrão.
- Importação de favoritos do Chrome, Edge e Firefox.
