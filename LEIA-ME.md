# Pluma

Navegador leve para Windows 11, escrito em Rust, com bloqueador de anúncios próprio.
Sem IA, sem conta, sem coleta de dados: tudo fica na sua pasta `%LOCALAPPDATA%\Pluma`.

## O que ele faz

- Abas (Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab, Ctrl+1 a 9), abas anônimas (Ctrl+Shift+N)
- Barra de endereço que também pesquisa (DuckDuckGo, Google, Bing ou Brave) com sugestões do histórico e dos favoritos
- Favoritos (Ctrl+D), histórico (Ctrl+H) com filtro, restauração das abas na próxima abertura
- **Downloads** (Ctrl+J): o botão da barra mostra quantos estão em andamento; o painel lista os arquivos com progresso e permite pausar, continuar, cancelar, abrir e mostrar na pasta. Os arquivos vão para a pasta Downloads do Windows; se já existir um com o mesmo nome, o novo recebe `(1)`, `(2)`... A lista vale só até fechar o navegador
- **Bloqueador de anúncios e rastreadores**: lê listas no formato EasyList e hosts; esconde os espaços vazios; contador por página; liga e desliga por site
- **Abas em repouso**: abas paradas há 15 minutos (ajustável) liberam a memória e recarregam quando você volta. Nunca dormem se estiverem tocando áudio
- Pop-ups de anúncio bloqueados; links que pedem janela nova abrem em aba
- Tema claro/escuro automático, tela cheia (F11 e vídeos)

O motor das páginas é o WebView2 do Windows (o mesmo do Edge), então sites e vídeos funcionam como no Edge. O Pluma é só a casca leve em volta dele.

## Como usar

1. Baixe `Pluma-windows.zip` (veja abaixo como gerar), extraia numa pasta e abra `pluma.exe`.
2. O Windows pode avisar "O Windows protegeu o computador" (SmartScreen), porque o programa não tem assinatura paga. Clique em **Mais informações → Executar assim mesmo**.
3. Os arquivos `.txt` da pasta `listas` são carregados na abertura. Para acrescentar outra lista, coloque o arquivo `.txt` ali.

## Como gerar o programa (sem instalar nada no seu PC)

1. Crie uma conta gratuita em github.com e um repositório **privado** novo chamado `pluma`.
2. Envie para ele o conteúdo desta pasta (botão **Add file → Upload files**; arraste as pastas `app`, `core`, `ui`, `listas`, `testes` e os arquivos soltos, como `LEIA-ME.md` e `.gitignore`). **Não** dependa de arrastar a pasta `.github`: pastas que começam com ponto costumam ser ignoradas no envio, e sem ela a aba Actions fica vazia.
3. Crie o arquivo do workflow pelo próprio site: **Add file → Create new file**. No campo do nome, digite exatamente `.github/workflows/compilar.yml` (ao digitar a `/`, o GitHub cria as pastas). Cole dentro o conteúdo do arquivo `compilar.yml` deste pacote e clique em **Commit changes**.
4. Abra a aba **Actions**. Como o workflow roda a cada envio, a primeira execução já começa sozinha. Se não começar, escolha **Compilar o Pluma** na lateral e clique em **Run workflow**.
5. Espere uns 5 a 10 minutos. Quando ficar verde, abra a execução e baixe `Pluma-windows` em **Artifacts**.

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
| `core/` | A lógica (bloqueador, abas, histórico, atalhos). Só usa a biblioteca padrão do Rust e é testada em qualquer sistema |
| `app/` | A parte do Windows: janela, abas de verdade e ligação com o WebView2 |
| `ui/` | A barra de abas/endereço e a página "Nova aba" (HTML) |
| `listas/` | Lista básica de anúncios que já vai dentro do programa |
| `testes/` | Teste automático da barra em um navegador de verdade |

## Limitações desta primeira versão

- Uma aba com download em andamento não entra em repouso, e fechar essa aba interrompe o download.
- Não há extensões, sincronização entre aparelhos, gerenciador de senhas próprio (o Windows/Edge oferece salvar senhas) nem DRM de streaming garantido.
- O bloqueador não entende regras avançadas das listas (expressões regulares, `redirect`, `scriptlet`). Elas são ignoradas, nunca adivinhadas, então anúncios em vídeo dentro do YouTube não são tratados.
- Aba anônima apaga cookies ao fechar, mas seu provedor e os sites ainda veem sua navegação.
