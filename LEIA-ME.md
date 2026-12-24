# Pluma

Navegador leve para Windows 11, escrito em Rust, com bloqueador de anúncios próprio.
Sem IA, sem conta, sem coleta de dados: tudo fica na sua pasta `%LOCALAPPDATA%\Pluma`.

## O que ele faz

**Navegação**
- Abas (Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab, Ctrl+1 a 9), abas anônimas (Ctrl+Shift+N), restauração das abas na próxima abertura
- Barra de endereço que também pesquisa (DuckDuckGo, Google, Bing ou Brave) com sugestões do histórico e dos favoritos
- **Busca na página** (Ctrl+F, F3 e Shift+F3 para próximo e anterior): contador de resultados e opção de diferenciar maiúsculas
- **Zoom por site** (Ctrl + e Ctrl −, Ctrl+0 volta ao normal): cada site lembra o seu zoom; o indicador na barra volta a 100% com um clique
- Tema claro/escuro automático, tela cheia (F11 e vídeos)

**Abas**
- **Grupos de abas**: botão direito numa aba → "Novo grupo". O grupo tem nome, uma de 8 cores, e pode ser recolhido (clique no nome do grupo), desagrupado ou fechado de uma vez. Os grupos são lembrados na próxima abertura
- **Abas na vertical**: em Configurações, ligue "Abas na vertical" para ter a coluna de abas à esquerda
- **Tela dividida** (Ctrl+Shift+S ou o botão ao lado do escudo): duas abas lado a lado. Por padrão divide com a aba seguinte; para escolher, clique com o botão direito na aba desejada → "Tela dividida com a aba ativa". Clicar numa das duas páginas a torna a aba ativa (é dela o endereço mostrado na barra e é nela que valem Ctrl+F, zoom e os outros atalhos)
- **Abas em repouso**: abas paradas há 15 minutos (ajustável) liberam a memória e recarregam quando você volta. Nunca dormem se estiverem tocando áudio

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
- Pop-ups de anúncio bloqueados; links que pedem janela nova abrem em aba
- **Notificações de sites bloqueadas** (ligado por padrão, em Configurações): os pedidos "permitir notificações" são recusados sozinhos. É de lá que vêm muitas "notificações falsas" e anúncios que aparecem fora do site
- **Bloquear elemento**: o botão de seleção na barra (ao lado do escudo) deixa você clicar no que quer esconder (um banner, um aviso, uma camada transparente por cima do site). "Maior" escolhe o bloco que contém o item e "Menor" volta ao anterior ou escolhe o que está por baixo. A regra fica guardada para aquele site em `%LOCALAPPDATA%\Pluma\meus-filtros.txt` e vale nas próximas visitas. Em Configurações dá para "Desfazer o último" ou "Apagar todos". Numa aba anônima o item some só dessa página e nada é guardado

**Extensões do Chrome (experimental)**
- Em Configurações, ligue **"Extensões do Chrome"** (vale na próxima vez que o Pluma abrir; vem desligado). Aparece a lista das extensões instaladas, com o botão de ligar/desligar, **Opções**, **Janelinha** e **Remover**.
- **Instalar da loja**: cole o link da página da extensão na loja do Chrome (ou o número de 32 letras dela) e clique em "Instalar da loja". O Pluma baixa o pacote com o `curl.exe` do Windows, abre com o `tar.exe` do Windows e guarda uma cópia em `%LOCALAPPDATA%\Pluma\extensoes`.
- **Adicionar arquivo…**: escolha o `manifest.json` de uma extensão descompactada, ou um arquivo `.crx` ou `.zip`. **Abrir a pasta** mostra onde as extensões ficam.
- O que funciona: extensões que agem **dentro das páginas** (tema escuro, utilitários de YouTube, gerenciadores de scripts já configurados, bloqueadores que não precisam de botão). O que não existe: o **botão da extensão na barra** e a janelinha dele. "Opções" e "Janelinha" abrem essas páginas numa aba comum, o que funciona em algumas extensões e em outras não.
- Segurança: uma extensão com "acessa todos os sites" pode ler e mudar tudo o que você vê e digita. Instale só as que você conhece. O WebView2 não guarda uma cópia: por isso o Pluma copia a pasta para os dados dele (apagar a pasta original não faz a extensão sumir).
- Essa parte usa o carregador de extensões do WebView2 e só pôde ser conferida por leitura do código e por testes das partes separadas (abrir pacote, ler manifesto, tela). Se alguma extensão não agir, tente recarregar a página e depois reiniciar o Pluma.

**Navegador padrão e instalação**
- **Tornar padrão**: em Configurações, o botão "Tornar padrão" registra o Pluma no Windows e abre a tela "Aplicativos padrão". O Windows exige que *você* clique em "Definir como padrão" ao lado do Pluma (nenhum programa pode fazer isso por você). Depois disso, links de outros programas e arquivos `.html` abrem no Pluma, sempre na janela que já está aberta (numa aba nova), sem abrir outra cópia
- **Instalar no computador**: além do `Instalar-Pluma.bat` do zip, o próprio `pluma.exe` tem o botão "Instalar" em Configurações. Ele copia o programa para `%LOCALAPPDATA%\Programs\Pluma`, cria os atalhos, fecha e pergunta se pode abrir de novo
- **Economia de memória (experimental)**, em Configurações: pede ao motor do Windows para usar menos processos. Vale na próxima abertura. O ganho é modesto e não foi medido; se algo se comportar de forma estranha, desligue

O motor das páginas é o WebView2 do Windows (o mesmo do Edge), então sites e vídeos funcionam como no Edge. O Pluma é só a casca leve em volta dele. Por isso a memória que cada site usa é parecida com a de outros navegadores: o que o Pluma economiza é o que fica em volta (abas em repouso, bloqueio de anúncios, nada de serviços extras).

## Como instalar e usar

1. Baixe `Pluma-windows.zip` (veja abaixo como gerar) e **extraia tudo** numa pasta (botão direito → "Extrair tudo").
2. Dentro da pasta extraída, dê dois cliques em **`Instalar-Pluma.bat`** (se preferir, abra `pluma.exe` e use Configurações → "Instalar"). Ele não pede administrador: copia o Pluma para `%LOCALAPPDATA%\Programs\Pluma`, cria o atalho no menu Iniciar (e, se você quiser, na Área de Trabalho) e registra o programa em "Aplicativos instalados". Para atualizar para uma versão nova, extraia o zip novo e rode o instalador de novo: seus favoritos, histórico e configurações são mantidos.
3. Para desinstalar: Configurações do Windows → Aplicativos → Aplicativos instalados → Pluma, ou `Desinstalar-Pluma.bat`. Ele pergunta se você também quer apagar seus dados.
4. Se preferir não instalar, dá para abrir `pluma.exe` direto da pasta extraída.
5. O Windows pode avisar "O Windows protegeu o computador" (SmartScreen), porque o programa não tem assinatura paga (o certificado de assinatura é pago e não dá para contornar). Clique em **Mais informações → Executar assim mesmo**. O mesmo vale para o instalador.
6. Os arquivos `.txt` da pasta `listas` (ao lado do programa) são carregados na abertura. Para acrescentar outra lista sua, coloque o arquivo `.txt` ali. As listas que o Pluma baixa sozinho ficam em `%LOCALAPPDATA%\Pluma\listas` e valem no lugar das de mesmo nome que vieram no zip.

## Como gerar o programa (sem instalar nada no seu PC)

1. Crie uma conta gratuita em github.com e um repositório **privado** novo chamado `pluma`.
2. Envie para ele o conteúdo desta pasta (botão **Add file → Upload files**; arraste as pastas `app`, `core`, `ui`, `listas`, `testes` e os arquivos soltos, como `LEIA-ME.md` e `.gitignore`). **Não** dependa de arrastar a pasta `.github`: pastas que começam com ponto costumam ser ignoradas no envio, e sem ela a aba Actions fica vazia.
3. Crie (ou troque o conteúdo de) o arquivo do workflow pelo próprio site: **Add file → Create new file**. No campo do nome, digite exatamente `.github/workflows/compilar.yml` (ao digitar a `/`, o GitHub cria as pastas). Cole dentro o conteúdo do arquivo `compilar.yml` deste pacote e clique em **Commit changes**. Se o arquivo já existe, abra-o, clique no lápis, apague tudo, cole o novo e confirme.
4. Abra a aba **Actions**. Como o workflow roda a cada envio, a primeira execução já começa sozinha. Se não começar, escolha **Compilar o Pluma** na lateral e clique em **Run workflow**.
5. Espere uns 5 a 10 minutos. Quando ficar verde, abra a execução e baixe `Pluma-windows` em **Artifacts**. O zip traz o `pluma.exe`, as listas de bloqueio completas e o instalador (`Instalar-Pluma.bat`, `Instalar-Pluma.ps1` e `Desinstalar-Pluma.bat`, gerados pelo workflow a partir de `app/src/instalar.ps1`).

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
| `core/` | A lógica (bloqueador, remendos das listas, abas, grupos, tela dividida, histórico, downloads, extensões, atalhos). Só usa a biblioteca padrão do Rust e é testada em qualquer sistema |
| `app/` | A parte do Windows: janela, abas de verdade, downloads, atualização das listas, navegador padrão, instalador (`src/instalar.ps1`) e ligação com o WebView2 |
| `ui/` | A barra de abas/endereço e a página "Nova aba" (HTML) |
| `listas/` | Lista básica de anúncios que já vai dentro do programa |
| `testes/` | Testes automáticos da barra, dos remendos e do "Bloquear elemento" em um navegador de verdade |

## Limitações

- Uma aba com download em andamento não entra em repouso, e fechar essa aba interrompe o download.
- Não há sincronização entre aparelhos, gerenciador de senhas próprio (o Windows/Edge oferece salvar senhas) nem DRM de streaming garantido.
- **Extensões**: sem o botão na barra e sem a janelinha (veja acima), sem atualização automática (para atualizar, instale de novo pelo mesmo link) e, nas abas anônimas, é provável que elas não ajam (o Edge também as desliga no modo InPrivate; isso não foi testado). As extensões são feitas em JavaScript, não em Rust.
- **Não dá para trocar o motor das páginas por um escrito em Rust nem rodar os sites "à distância"** com o que existe hoje: o único motor de navegador em Rust (Servo) ainda não abre muitos sites do dia a dia, e rodar as páginas num servidor exigiria servidores pagos, mandaria tudo o que você vê e digita para outro computador e quebraria vídeos protegidos e logins. O que dá para fazer, e o Pluma faz, é carregar menos coisa: bloquear anúncios e rastreadores, deixar abas paradas em repouso e o modo de economia de memória.
- Navegador padrão, "Instalar" e "Bloquear elemento" mexem com o Windows e com as páginas de um jeito que só pôde ser conferido por leitura do código e por testes em partes separadas; se algum deles se comportar mal no seu PC, me diga o que apareceu.
- O "Bloquear elemento" não adivinha nomes que o site troca a cada visita (ele ignora números e nomes que parecem sorteados). Anúncios que mudam toda hora de lugar continuam exigindo as listas.
- Das regras avançadas das listas, o Pluma entende os remendos mais usados (`set-constant`, `json-prune`, `abort-on-property-read`, `no-setTimeout-if` e parentes) e ignora, sem adivinhar, o que não conhece (por exemplo `redirect`).
- Com as abas na vertical, a barra do Pluma ocupa a janela inteira e as páginas aparecem por cima dela, à direita da coluna. Se por algum motivo as páginas não aparecerem, desligue "Abas na vertical" em Configurações (a barra continua visível, então dá para chegar lá).
- Aba anônima apaga cookies ao fechar, mas seu provedor e os sites ainda veem sua navegação.
