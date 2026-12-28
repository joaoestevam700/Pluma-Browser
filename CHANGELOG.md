# Histórico de mudanças do Pluma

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
