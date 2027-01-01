# Pluma

Navegador leve para Windows 11, escrito em Rust, com bloqueador de anúncios próprio.
Sem IA, sem conta, sem coleta de dados: tudo fica na sua pasta `%LOCALAPPDATA%\Pluma`.

## O que ele faz

**Navegação**
- Abas (Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab, Ctrl+PgUp/PgDn, Ctrl+1 a 9), abas anônimas (Ctrl+Shift+N), restauração das abas na próxima abertura
- Barra de endereço que também pesquisa (DuckDuckGo, Google, Bing ou Brave) com sugestões do histórico e dos favoritos
- **Busca na página** (Ctrl+F, F3 e Shift+F3 para próximo e anterior): contador de resultados e opção de diferenciar maiúsculas
- **Zoom por site** (Ctrl + e Ctrl −, Ctrl+0 volta ao normal): cada site lembra o seu zoom; o indicador na barra volta a 100% com um clique
- Tema claro/escuro automático, tela cheia (F11 e vídeos)
- **Modo leitura** (botão do livro na barra ou F9): mostra só o título, o texto e as imagens da página, sem menus nem anúncios, com letra maior/menor e três temas de cores. Apertar de novo (ou Esc) fecha. Em páginas sem texto de leitura (painéis, aplicativos) ele só avisa
- **Imprimir / salvar em PDF** (Ctrl+P): abre a janela de impressão do Windows; escolha a impressora "Microsoft Print to PDF" ou "Salvar como PDF" para gerar o arquivo. Com o modo leitura aberto, imprime só a leitura
- **Imagem sobre imagem (PiP)**: o botão com o retângulo pequeno na barra procura os vídeos da página (inclusive os que ficam dentro de quadros de outros sites) e deixa flutuando o que está tocando. Se houver mais de um e nenhum (ou mais de um) estiver tocando, aparece uma faixa com a lista (título, tamanho, se está tocando) para você escolher. Clicar de novo no botão com o vídeo flutuando devolve o vídeo à página. **Em sites que marcam o vídeo como "não pode flutuar"** (como o Crunchyroll), o Pluma tira a marca o tempo todo (mesmo que o site a recoloque) e pede o modo flutuante ao navegador mesmo que o site diga que não pode; também libera o modo flutuante em todo quadro (player) que a página criar. **Depois de atualizar, recarregue a página (F5)**: a liberação dos quadros vale a partir do carregamento seguinte. Se o vídeo ainda não carregou, o Pluma espera um instante e tenta de novo; se a marca for travada de verdade, flutua uma cópia ao vivo. **Vídeos com proteção (DRM)** flutuam pelo recurso do próprio navegador, que sabe lidar com eles; o Pluma não copia a imagem nem quebra a proteção (isso não é possível), e o Windows pode recusar vídeos com proteção por hardware. Quando algo falha, o aviso diz o motivo e mostra um código (por exemplo "código: NotAllowedError"), para você poder me contar
- **Botão direito completo** na página: **Traduzir para Português** (ou o idioma escolhido em Configurações; o submenu "Traduzir para outro idioma" tem 16), **Mostrar o original**, **Pesquisar "texto selecionado"** numa aba nova, **Modo leitura** e, em cima de um vídeo, **Imagem sobre imagem**. Atalhos: **F8** traduz e **Shift+F8** volta ao original. A tradução abre a página pelo tradutor do Google (`translate.goog`): o Google passa a ver o endereço da página (só funciona em sites https, e também em aba anônima: o Google continua vendo o endereço). Em páginas que se montam sozinhas (aplicativos) a tradução pode falhar
- **Inspecionar e simular celular** (F12, Ctrl+Shift+I, Ctrl+Shift+C ou "Inspecionar" no botão direito): abre as ferramentas do desenvolvedor do Edge para aquela página (elementos, console, rede). Lá dentro, o ícone de celular e tablet no alto (ou **Ctrl+Shift+M**) liga a **barra de aparelhos**, que mostra o site como num celular ou tablet (tamanho de tela, toque e identificação de celular), igual ao Edge. O botão direito sobre um item abre as ferramentas já nele. Só nas páginas, não na barra do Pluma
- **Botões da barra à sua escolha**: em Configurações → "Botões da barra", marque ou desmarque página inicial, estrela, escudo, bloquear elemento, modo leitura, imagem sobre imagem, tela dividida, histórico, favoritos, extensões e downloads. Os atalhos continuam funcionando
- **Botões da janela na linha das abas** (minimizar, maximizar/restaurar e fechar, como nos outros navegadores). Arraste a faixa vazia para mover a janela e dê dois cliques nela para maximizar. Se preferir a barra de título comum do Windows, ligue "Usar a barra de título do Windows" em Configurações (vale na próxima abertura) ou abra o Pluma com `--barra-do-windows`
- **Página inicial nova**: logo com a pena, nome "pluma.", busca com lupa e favoritos em quadradinhos com a inicial de cada site (claro, escuro e anônimo)

**Abas**
- **Mover as abas arrastando**: segure **qualquer** aba (mesmo uma que não está aberta) e arraste (nas abas em cima ou na coluna da vertical); uma linha mostra onde ela vai cair, e **Esc** cancela. A aba que você arrasta já parece ativa enquanto anda e vira a aberta ao soltar (se você cancelar com Esc, nada muda). Os grupos nunca são cortados: soltar no meio de um grupo põe a aba nele, soltar fora a tira dele; arrastar o nome colorido de um grupo leva o grupo todo. Pelo teclado: **Ctrl+Shift+PgUp / PgDn** levam a aba ativa um passo para o lado e **Ctrl+PgUp / PgDn** trocam de aba
- **Grupos de abas**: botão direito numa aba → "Novo grupo". O grupo tem nome, uma de 8 cores, e pode ser recolhido (clique no nome do grupo), desagrupado ou fechado de uma vez. Os grupos são lembrados na próxima abertura
- **Abas na vertical**: em Configurações, ligue "Abas na vertical" para ter a coluna de abas à esquerda
- **Tela dividida** (Ctrl+Shift+S ou o botão ao lado do escudo): duas abas lado a lado. Por padrão divide com a aba seguinte; para escolher, clique com o botão direito na aba desejada → "Tela dividida com a aba ativa". Clicar numa das duas páginas a torna a aba ativa (é dela o endereço mostrado na barra e é nela que valem Ctrl+F, zoom e os outros atalhos)
- **Abas em repouso**: abas paradas há 10 minutos (ajustável) liberam a memória e recarregam quando você volta. Nunca dormem se estiverem tocando áudio. Com a janela minimizada, todas as páginas passam para o nível de memória baixo do WebView2, e três recursos que gastam memória e rede sem você pedir (carregamento antecipado de páginas, procura por aparelhos de Cast, dicas de otimização) ficam desligados. O ganho é modesto e não foi medido no Windows

**Favoritos, histórico e downloads**
- Favoritos (Ctrl+D, painel em Ctrl+Shift+O) e histórico (Ctrl+H) com filtro
- **Importar favoritos** do Chrome, Edge e Brave (o Pluma acha os perfis sozinho) ou de um arquivo HTML exportado por qualquer navegador, sem repetir os que você já tem
- **Downloads** (Ctrl+J): o botão da barra mostra quantos estão em andamento; o painel lista os arquivos com progresso e permite pausar, continuar, cancelar, abrir e mostrar na pasta. O histórico é guardado entre uma abertura e outra
- Por padrão os arquivos vão para a pasta Downloads do Windows (se já existir um com o mesmo nome, o novo recebe `(1)`, `(2)`...). Em Configurações, ligue **"Perguntar onde salvar cada download"** para abrir a janela "Salvar como" a cada arquivo

**Bloqueio de anúncios e rastreadores**
- Lê listas no formato EasyList/uBlock e hosts; esconde os espaços vazios; contador por página; liga e desliga por site
- Já vai com a EasyList, EasyPrivacy, a lista brasileira (EasyList Portuguese) e as listas da uBlock Origin (filtros, correções rápidas, "unbreak" e "badware")
- **Atualização automática**: a cada 3 dias, com o navegador aberto, o Pluma baixa as listas novas sozinho (desligue em Configurações se preferir). O botão "Atualizar agora" faz o mesmo na hora. Se o download falhar, a lista antiga continua valendo
- **Bloqueio mais forte**: entende os "remendos" (scriptlets) das listas, que escondem anúncios dentro do próprio programa da página, e inclui regras para os anúncios do YouTube. Isso é um jogo de gato e rato: o YouTube muda o tempo todo, então nenhum bloqueador garante 100%. As listas se atualizam sozinhas justamente para acompanhar
- **Janelas que abrem sozinhas** (pop-ups e "pop-unders"): só abre uma janela se você clicou de verdade num botão ou link. Barra o "clique em qualquer lugar" e janelas escondidas. Liga/desliga em Configurações; se um site legítimo não abrir uma janela, desligue o escudo só nele. Um clique de verdade num link que abre um anúncio não dá para distinguir de uma janela legítima
- **Filtros avançados das listas**: além do que já havia, entende `:has-text`, `:upward`, `:remove`, `:xpath`, `:matches-css`, `:matches-attr`, `:min-text-length` e `:style`; as opções de rede `$important`, `denyallow=`, `from=` e `to=`; e mais remendos (`no-fetch-if`, `no-xhr-if`, `set-cookie`, `set-local-storage-item`, `set-session-storage-item`, `set-attr`, `disable-newtab-links`, `noeval`, `noeval-if`, `href-sanitizer`, `adjust-setTimeout`, `adjust-setInterval`)
- **Listas extras contra incômodos** (opcional, em Configurações): avisos de cookies, pedidos de notificação, janelas de "assine" e mais rastreadores. Pode deixar a abertura das páginas um pouco mais lenta
- **Limpar rastros dos endereços** (ligado): tira `utm_`, `fbclid`, `gclid` e parecidos dos links digitados, abertos de outros programas e do endereço que a página enxerga. Em cliques dentro da página, o pedido sai como o site montou; só o endereço que a página vê é limpo
- **Só HTTPS** (opcional): abre sempre a versão segura e avisa antes de abrir um site que não tem. Não mexe em endereços da sua rede (localhost, roteador)
- **Apagar cookies e histórico ao abrir de novo** (opcional): senhas salvas e favoritos ficam
- **Notificações de sites bloqueadas** (ligado por padrão, em Configurações): os pedidos "permitir notificações" são recusados sozinhos. É de lá que vêm muitas "notificações falsas" e anúncios que aparecem fora do site
- **Caixas de "Publicidade"**: o Pluma acha o espaço do anúncio pelo rótulo ("Publicidade", "Anúncio", "Sponsored"…) ou por quadros do tamanho de banner (300x250, 728x90, 160x600…) vindos de outro site, e esconde **a caixa inteira que só existe para segurar o anúncio** (rótulo, espaço em branco e moldura), mesmo que o site troque o nome da caixa a cada visita ou que o rótulo seja um texto da própria caixa. Caixas que também têm título, texto, link ou imagem da página nunca somem inteiras. Vídeos, formulários, menus e quadros de YouTube, Vimeo, captcha e do próprio site nunca são escondidos por essa busca. Liga/desliga em Configurações
- **Bloquear elemento**: o botão de seleção na barra (ao lado do escudo) deixa você clicar no que quer esconder (um banner, um aviso, uma camada transparente por cima do site). "Maior" escolhe o bloco que contém o item e "Menor" volta ao anterior ou escolhe o que está por baixo. Ao clicar num anúncio que está sozinho numa caixa, a escolha já começa na caixa, e o espaço e o rótulo somem na hora. **Segure e arraste** para pegar uma **área**, como a seleção da Área de Trabalho: todo item que cabe (quase) inteiro no retângulo é marcado e "Bloquear" esconde todos de uma vez (a área vira uma regra só, e "Desfazer o último" desfaz a área inteira). O que só aparece em parte, ou passa da borda, fica de fora: arraste uma área maior. Esc no meio do arrasto desiste só da área. A regra fica guardada para aquele site em `%LOCALAPPDATA%\Pluma\meus-filtros.txt` e vale nas próximas visitas. Em Configurações dá para "Desfazer o último" ou "Apagar todos". Numa aba anônima o item some só dessa página e nada é guardado

**Extensões do Chrome (experimental)**
- Em Configurações, ligue **"Extensões do Chrome"** (vale na próxima vez que o Pluma abrir; vem desligado). Aparece a lista das extensões instaladas, com o botão de ligar/desligar, **Opções**, **Janelinha** e **Remover**.
- **Instalar da loja**: cole o link da página da extensão na loja do Chrome (ou o número de 32 letras dela) e clique em "Instalar da loja". O Pluma baixa o pacote com o `curl.exe` do Windows, abre com o `tar.exe` do Windows e guarda uma cópia em `%LOCALAPPDATA%\Pluma\extensoes`.
- **Adicionar arquivo…**: escolha o `manifest.json` de uma extensão descompactada, ou um arquivo `.crx` ou `.zip`. **Abrir a pasta** mostra onde as extensões ficam.
- **Botão Extensões na barra** (ícone de quebra-cabeça): abre o painel com a lista, o liga/desliga, **Opções**, **Janelinha** e **Remover** de cada extensão, e o campo para instalar. Se as extensões estiverem desligadas, o painel explica como ligar.
- O que funciona: extensões que agem **dentro das páginas** (tema escuro, utilitários de YouTube, gerenciadores de scripts já configurados, bloqueadores que não precisam de botão). O que não existe: o **ícone próprio de cada extensão** na barra do Pluma. "Opções" e "Janelinha" abrem essas páginas numa aba comum, o que funciona em algumas extensões e em outras não.
- Segurança: uma extensão com "acessa todos os sites" pode ler e mudar tudo o que você vê e digita. Instale só as que você conhece. O WebView2 não guarda uma cópia: por isso o Pluma copia a pasta para os dados dele (apagar a pasta original não faz a extensão sumir).
- Essa parte usa o carregador de extensões do WebView2 e só pôde ser conferida por leitura do código e por testes das partes separadas (abrir pacote, ler manifesto, tela). Se alguma extensão não agir, tente recarregar a página e depois reiniciar o Pluma.

**Atualização do próprio Pluma**
- O Pluma confere no GitHub, a cada 6 horas com o navegador aberto (ligue/desligue em Configurações → "Procurar e baixar versões novas sozinho"), se existe uma versão mais nova do que a sua. Se existir, baixa o `pluma.exe` novo, **confere o tamanho, a cara de programa do Windows e a impressão digital SHA-256** (arquivo `pluma.exe.sha256` publicado junto) e mostra uma faixa embaixo da barra: **Reiniciar agora**, **O que muda** (o texto de novidades daquela versão) e **Depois**
- A troca acontece quando você clica em "Reiniciar agora" ou quando fecha o Pluma: o programa antigo vira `pluma.exe.antigo` (e some na abertura seguinte) e o novo entra no lugar. Seus favoritos, histórico e configurações ficam como estão. Se algo der errado no meio, o programa atual volta ao lugar
- **Changelog em toda atualização**: depois de atualizar, o Pluma abre sozinho uma aba com o histórico de mudanças (e Configurações → "Ver novidades" mostra de novo quando quiser)
- Em Configurações → "Atualizações do Pluma": a versão em uso, "Procurar agora", "Atualizar agora"/"Reiniciar agora" e "Ver novidades"
- **Como lançar uma versão nova** (para você, dono do repositório): aumente o número no arquivo `VERSION` (por exemplo `0.2.1`), escreva uma seção `## 0.2.1 — data` no `CHANGELOG.md` dizendo o que mudou e envie os dois arquivos junto com o código. O workflow compila e **publica sozinho** a versão em *Releases* (com `pluma.exe`, `pluma.exe.sha256` e o texto do changelog) se aquele número ainda não tiver sido publicado. Quem tem o Pluma instalado recebe na próxima conferência
- **Importante: o repositório precisa ser público** para os Pluma instalados conseguirem ver as versões (o GitHub responde "não encontrado" a quem não está logado em repositório privado, e o Pluma não guarda senha nem chave sua). Em Configurações → General → "Change visibility". O código vai ficar visível para qualquer pessoa. Se preferir manter o código privado, mantenha as atualizações manuais (extrair o zip novo e rodar o instalador) e desligue a opção
- O Pluma só aceita baixar de `github.com/<seu repositório>/releases/download/…`. O repositório é o mesmo em que o workflow roda (`PLUMA_REPO`); se não for informado, usa `joaoestevam700/Pluma-Browser`. Quem puder publicar versões nesse repositório pode distribuir programas para quem usa o seu Pluma; por isso proteja a conta do GitHub com verificação em duas etapas
- A troca precisa de permissão para mudar o arquivo na pasta do Pluma. A pasta de instalação (`%LOCALAPPDATA%\Programs\Pluma`) funciona; se o Pluma estiver numa pasta protegida (como `Arquivos de Programas`), o aviso explica e o botão "Instalar" resolve

**Navegador padrão e instalação**
- **Tornar padrão**: em Configurações, o botão "Tornar padrão" registra o Pluma no Windows e abre a tela "Aplicativos padrão". O Windows exige que *você* clique em "Definir como padrão" ao lado do Pluma (nenhum programa pode fazer isso por você). Depois disso, links de outros programas e arquivos `.html` abrem no Pluma, sempre na janela que já está aberta (numa aba nova), sem abrir outra cópia
- **Instalar no computador**: além do `Instalar-Pluma.bat` do zip, o próprio `pluma.exe` tem o botão "Instalar" em Configurações. Ele copia o programa para `%LOCALAPPDATA%\Programs\Pluma`, cria os atalhos, fecha e pergunta se pode abrir de novo
- **Economia de memória (experimental)**, em Configurações: pede ao motor do Windows para usar menos processos. Vale na próxima abertura. O ganho é modesto e não foi medido; se algo se comportar de forma estranha, desligue

O motor das páginas é o WebView2 do Windows (o mesmo do Edge), então sites e vídeos funcionam como no Edge. O Pluma é só a casca leve em volta dele. Por isso a memória que cada site usa é parecida com a de outros navegadores: o que o Pluma economiza é o que fica em volta (abas em repouso, bloqueio de anúncios, nada de serviços extras).

## Como cada versão é lançada

- O número da versão fica no arquivo `VERSION` e o histórico em `CHANGELOG.md`. **A cada versão eu escrevo a seção nova do changelog** (`## 0.4.0 — data`, com Novo, Bloqueador etc.) e subo o número; o Pluma mostra esse texto depois de atualizar.
- Para publicar: troque os arquivos do repositório pelos novos e rode o fluxo "Compilar" (Actions). Se o repositório for **público**, o fluxo cria sozinho o Release com o `pluma.exe` e o Pluma de quem já usa se atualiza.

## Como instalar e usar

1. Baixe `Pluma-windows.zip` (veja abaixo como gerar) e **extraia tudo** numa pasta (botão direito → "Extrair tudo").
2. Dentro da pasta extraída, dê dois cliques em **`Instalar-Pluma.bat`** (se preferir, abra `pluma.exe` e use Configurações → "Instalar"). Ele não pede administrador: copia o Pluma para `%LOCALAPPDATA%\Programs\Pluma`, cria o atalho no menu Iniciar (e, se você quiser, na Área de Trabalho) e registra o programa em "Aplicativos instalados". Para atualizar para uma versão nova, extraia o zip novo e rode o instalador de novo: seus favoritos, histórico e configurações são mantidos.
3. Para desinstalar: Configurações do Windows → Aplicativos → Aplicativos instalados → Pluma, ou `Desinstalar-Pluma.bat`. Ele pergunta se você também quer apagar seus dados.
4. Se preferir não instalar, dá para abrir `pluma.exe` direto da pasta extraída.
5. O Windows pode avisar "O Windows protegeu o computador" (SmartScreen), porque o programa não tem assinatura paga (o certificado de assinatura é pago e não dá para contornar). Clique em **Mais informações → Executar assim mesmo**. O mesmo vale para o instalador.
6. Os arquivos `.txt` da pasta `listas` (ao lado do programa) são carregados na abertura. Para acrescentar outra lista sua, coloque o arquivo `.txt` ali. As listas que o Pluma baixa sozinho ficam em `%LOCALAPPDATA%\Pluma\listas` e valem no lugar das de mesmo nome que vieram no zip.

## Como gerar o programa (sem instalar nada no seu PC)

1. Crie uma conta gratuita em github.com e um repositório **privado** novo chamado `pluma`.
2. Envie para ele o conteúdo desta pasta (botão **Add file → Upload files**; arraste as pastas `app`, `core`, `ui`, `listas`, `testes` e os arquivos soltos, como `LEIA-ME.md`, `CHANGELOG.md`, `VERSION` e `.gitignore`). **Não** dependa de arrastar a pasta `.github`: pastas que começam com ponto costumam ser ignoradas no envio, e sem ela a aba Actions fica vazia.
3. Crie (ou troque o conteúdo de) o arquivo do workflow pelo próprio site: **Add file → Create new file**. No campo do nome, digite exatamente `.github/workflows/compilar.yml` (ao digitar a `/`, o GitHub cria as pastas). Cole dentro o conteúdo do arquivo `compilar.yml` deste pacote e clique em **Commit changes**. Se o arquivo já existe, abra-o, clique no lápis, apague tudo, cole o novo e confirme.
4. Abra a aba **Actions**. Como o workflow roda a cada envio, a primeira execução já começa sozinha. Se não começar, escolha **Compilar o Pluma** na lateral e clique em **Run workflow**.
5. Espere uns 5 a 10 minutos. Quando ficar verde, abra a execução e baixe `Pluma-windows` em **Artifacts** (a mesma compilação também aparece em **Releases**, na página inicial do repositório, quando o número do `VERSION` é novo). O zip traz o `pluma.exe`, as listas de bloqueio completas e o instalador (`Instalar-Pluma.bat`, `Instalar-Pluma.ps1` e `Desinstalar-Pluma.bat`, gerados pelo workflow a partir de `app/src/instalar.ps1`).

Se a aba Actions mostrar "Workflows aren't being run on this repository", vá em **Settings → Actions → General** e marque **Allow all actions and reusable workflows**.

Se a execução ficar vermelha, abra o passo que falhou, copie as últimas linhas de erro e me mande: é quase sempre um ajuste pequeno.

## Para quem quer compilar no próprio PC

Instale o Rust (rustup.rs) e as "Ferramentas de Build do Visual Studio" com o componente "Desenvolvimento para desktop com C++". Depois:

```
cargo test --locked --manifest-path core/Cargo.toml
cargo build --release --locked --manifest-path app/Cargo.toml
```

O programa fica em `app\target\release\pluma.exe`.

## Como o projeto está organizado

| Pasta | Conteúdo |
|---|---|
| `core/` | A lógica (bloqueador, remendos das listas, abas, grupos, tela dividida, histórico, downloads, extensões, imagem sobre imagem, modo leitura, caixas de publicidade (`slots.js`), tradução (`translate.rs`), atualização do Pluma, atalhos). Só usa a biblioteca padrão do Rust e é testada em qualquer sistema |
| `app/` | A parte do Windows: janela, ícone (`icone.svg` é o desenho; `icone.ico` e `icone-32.rgba` saem dele), abas de verdade, downloads, atualização das listas e do próprio Pluma (`selfupdate.rs`), navegador padrão, instalador (`src/instalar.ps1`) e ligação com o WebView2 |
| `ui/` | A barra de abas/endereço e a página "Nova aba" (HTML) |
| `listas/` | Lista básica de anúncios que já vai dentro do programa |
| `VERSION`, `CHANGELOG.md` | O número da versão e o histórico de mudanças (vão dentro do programa e do Release) |
| `testes/` | Testes automáticos da barra, dos remendos, dos filtros avançados, do "Bloquear elemento" (clique e área), das janelas que abrem sozinhas, da imagem sobre imagem, do modo leitura e das caixas de publicidade em um navegador de verdade |

## Limitações

- Uma aba com download em andamento não entra em repouso, e fechar essa aba interrompe o download.
- Não há sincronização entre aparelhos, gerenciador de senhas próprio (o Windows/Edge oferece salvar senhas) nem DRM de streaming garantido.
- **Extensões**: sem o ícone próprio de cada extensão na barra e sem a janelinha embutida (veja acima; o botão Extensões do Pluma abre a lista), sem atualização automática (para atualizar, instale de novo pelo mesmo link) e, nas abas anônimas, é provável que elas não ajam (o Edge também as desliga no modo InPrivate; isso não foi testado). As extensões são feitas em JavaScript, não em Rust.
- **Não dá para trocar o motor das páginas por um escrito em Rust nem rodar os sites "à distância"** com o que existe hoje: o único motor de navegador em Rust (Servo) ainda não abre muitos sites do dia a dia, e rodar as páginas num servidor exigiria servidores pagos, mandaria tudo o que você vê e digita para outro computador e quebraria vídeos protegidos e logins. O que dá para fazer, e o Pluma faz, é carregar menos coisa: bloquear anúncios e rastreadores, deixar abas paradas em repouso e o modo de economia de memória.
- Navegador padrão, "Instalar" e "Bloquear elemento" mexem com o Windows e com as páginas de um jeito que só pôde ser conferido por leitura do código e por testes em partes separadas; se algum deles se comportar mal no seu PC, me diga o que apareceu.
- O "Bloquear elemento" não adivinha nomes que o site troca a cada visita (ele ignora números e nomes que parecem sorteados). Anúncios que mudam toda hora de lugar continuam exigindo as listas.
- Das regras avançadas das listas, o Pluma entende os remendos mais usados (`set-constant`, `json-prune`, `abort-on-property-read`, `no-setTimeout-if` e parentes) e ignora, sem adivinhar, o que não conhece (por exemplo `redirect`).
- Com as abas na vertical, a barra do Pluma ocupa a janela inteira e as páginas aparecem por cima dela, à direita da coluna. Se por algum motivo as páginas não aparecerem, desligue "Abas na vertical" em Configurações (a barra continua visível, então dá para chegar lá).
- Aba anônima apaga cookies ao fechar, mas seu provedor e os sites ainda veem sua navegação.
- **O que só pôde ser conferido por leitura e por testes em partes separadas** (a parte do Windows não roda no ambiente onde o Pluma é feito): a atualização do próprio Pluma (baixar, conferir e trocar o programa; a lógica e o tratamento de erros foram testados com um `curl` de mentira, mas a troca do arquivo e a reabertura não foram vistas no Windows), o clique que faz o vídeo flutuar, o botão Extensões e a limpeza ao fechar. O código das páginas (imagem sobre imagem, modo leitura, janelas que abrem sozinhas, filtros avançados) foi testado no Chromium, não no WebView2 de verdade
- **Imagem sobre imagem**: o Chromium só deixa um vídeo flutuar depois de um clique de verdade; o Pluma faz esse clique pelo motor do Windows. Se por algum motivo ele for recusado, aparece um botão "Flutuar este vídeo" sobre o vídeo para você clicar. Alguns sites proíbem o recurso nos vídeos deles e o Pluma avisa. Vídeos com proteção (DRM) podem não flutuar
- **Modo leitura**: funciona bem em artigos, notícias e blogs; em páginas feitas só de painéis ou botões ele avisa que não há texto. Imagens que só carregam ao rolar podem não aparecer
- **Atualização do Pluma**: depende de o repositório ser público (veja acima), de existir um Release com `pluma.exe` e de a internet deixar o `curl.exe` do Windows falar com o GitHub. Não atualiza as listas de bloqueio (elas têm a atualização própria) nem as extensões
- **Só conferido por leitura do código nas versões 0.3.0, 0.4.0 e 0.5.0** (a parte do Windows não roda no ambiente onde o Pluma é feito; o resto tem testes automáticos): o **menu do botão direito** (usa a interface de menus do WebView2), os **botões da janela na linha das abas** (janela sem a barra do Windows, mover/redimensionar/maximizar) o **nível de memória baixo com a janela minimizada** na 0.4.0, o **ícone novo do programa** (compilado dentro do `pluma.exe` e da janela; o Windows guarda ícones antigos, então desafixe e fixe o Pluma de novo na barra de tarefas se ainda aparecer o antigo). O arrastar de abas, o bloqueio da caixa inteira e a seleção por área do "Bloquear elemento" foram testados num navegador de verdade (Chromium), não no WebView2; na 0.5.0, o **Inspecionar** (F12 abre a janela de ferramentas do WebView2, e a barra de aparelhos que simula celular é a do próprio Edge) só pôde ser conferido por leitura do código, e a correção de arrastar abas inativas foi testada imitando a troca de foco do Windows. Se a janela se comportar mal (não redimensionar, não mover), abra o Pluma com `--barra-do-windows` ou ligue "Usar a barra de título do Windows" em Configurações e me conte o que aconteceu.
- **Tradução**: usa o tradutor do Google por endereço; não traduz sites que não são https, endereços numéricos (IP) nem páginas que já estão traduzidas, e pode falhar em aplicativos que se montam sozinhos no navegador.
- **Imagem sobre imagem forçada**: o Pluma libera o que o site trava por conta própria (marca do vídeo e permissão do quadro). A causa exata da recusa no Crunchyroll não foi confirmada: foram tratadas as causas prováveis e, se ainda recusar, o aviso mostra um código que me ajuda a achar o motivo. Se o site proibir de um jeito que o navegador não deixa mudar, ou se o Windows recusar um vídeo com DRM de hardware, não há como contornar (e o Pluma não tenta copiar vídeo protegido).
- **Caixas de publicidade**: a busca é genérica (rótulo + tamanho de banner de outro site). Um anúncio que não tenha rótulo, não tenha tamanho de banner e venha do mesmo site continua exigindo "Bloquear elemento" ou as listas. O "Bloquear elemento" guarda a regra do item (por exemplo, o endereço do quadro do anúncio); fechar o espaço ao redor nas visitas seguintes depende da busca genérica acima.
- **Painel de permissões por site** (câmera, microfone, localização): não foi feito. O Pluma já recusa notificações sozinho; para o resto, o WebView2 pergunta como de costume
- As listas extras e do YouTube vêm de endereços da internet que podem mudar; se um endereço sair do ar, o Pluma ignora aquela lista e segue com as outras
