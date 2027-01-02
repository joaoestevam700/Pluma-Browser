//! A janela do Windows: executa os "efeitos" pedidos pelo núcleo.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pluma_core::adblock::Engine;
use pluma_core::browser::{Area, Browser, Effect, Id, WindowAction};
use pluma_core::downloads::DownloadState;
use pluma_core::browser::Panel;
use pluma_core::import;
use pluma_core::instance::{self, Role};
use pluma_core::lists;
use pluma_core::picker;
use pluma_core::shield::Shield;
use pluma_core::text::json;
use pluma_core::store::Store;
use pluma_core::update::{self, Release};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Fullscreen, Icon, ResizeDirection, Window, WindowBuilder};
use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, MessageBoxW, ASFW_ANY, MB_ICONERROR, MB_OK,
};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::http::Request;
use wry::{
    MemoryUsageLevel, NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::{dialogs, extensions, importer, selfupdate, system, updater, webview2};

/// Todas as páginas precisam usar os mesmos argumentos. A lista padrão do `wry` também
/// desliga o SmartScreen (proteção contra golpes); aqui ele fica ligado. Além dos dois recursos
/// que o `wry` já desliga, ficam de fora três que gastam memória e rede sem a pessoa pedir:
/// o carregamento antecipado de páginas (`Prerender2`), a procura por aparelhos de Cast
/// (`MediaRouter`) e as dicas de otimização baixadas em segundo plano (`OptimizationHints`).
const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,Prerender2,MediaRouter,OptimizationHints";
/// Com a opção "Economia de memória": páginas do mesmo site dividem um processo e as páginas
/// já vistas não ficam guardadas na memória para o botão Voltar.
const LOW_MEMORY_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,Prerender2,MediaRouter,OptimizationHints,BackForwardCache --process-per-site";

fn browser_args(low_memory: bool) -> String {
    (if low_memory { LOW_MEMORY_ARGS } else { BROWSER_ARGS }).to_string()
}
const TICK: Duration = Duration::from_secs(10);

pub enum UserEvent {
    Command(String),
    Navigating(Id, String),
    Started(Id),
    Loaded(Id),
    Title(Id, String),
    History(Id, String, bool, bool),
    Blocked(Id),
    NewWindow(Id, String),
    VideoFullscreen(Id, bool),
    /// aba, número do download, endereço de origem, caminho do arquivo, tamanho (0 = não informado)
    DownloadStarted(Id, u32, String, String, u64),
    DownloadProgress(u32, u64, u64),
    /// número do download, novo estado e, se falhou, o motivo ("" quando não se sabe)
    DownloadChanged(u32, DownloadState, &'static str),
    /// A janela "Salvar como" foi fechada sem escolher: o download não começa.
    DownloadDeclined(Id),
    /// aba, posição do resultado atual (começa em 1) e total de resultados da busca
    FindResult(Id, i32, i32),
    /// aba e zoom da página em porcentagem
    Zoom(Id, u32),
    /// O usuário clicou nesta página (ela ganhou o foco do teclado).
    PageFocused(Id),
    /// tipo de origem e o texto de cada arquivo de favoritos encontrado (vazio: nenhum)
    ImportFiles(String, Vec<String>),
    /// Terminou uma rodada de atualização das listas de bloqueio. O motor novo vem montado
    /// (só se algo foi baixado) para a janela apenas trocar o antigo por ele.
    Lists {
        engine: Option<Box<Engine>>,
        downloaded: usize,
        failed: usize,
        manual: bool,
    },
    /// Outro programa pediu um link ou uma página (o Pluma é o navegador padrão). Vazio: só
    /// trazer a janela para a frente.
    External(String),
    /// O Windows diz se o Pluma é o navegador escolhido para links.
    DefaultStatus(bool),
    /// Terminou o registro do Pluma no Windows (`true` = deu certo).
    DefaultRegistered(bool),
    /// Mensagem do "Bloquear elemento" vinda de uma página (já filtrada: só as que começam
    /// com o prefixo do seletor chegam até aqui).
    PagePick(Id, String),
    /// O clique que faz o vídeo flutuar não pôde ser feito nesta aba.
    PipClickFailed(Id),
    /// O motor terminou de trocar a "Página para celular" desta aba: agora ela recarrega.
    MobileApplied(Id),
    /// O motor não conseguiu trocar a "Página para celular" desta aba.
    MobileFailed(Id),
    /// O bloqueador foi remontado do zero em outro fio (depois de apagar regras do usuário).
    Engine(Box<Engine>),
    /// O usuário escolheu um arquivo na janela "Adicionar extensão".
    ExtensionFile(String),
    /// Terminou de instalar uma extensão: o nome da pasta nova ou o motivo da falha.
    ExtensionInstalled(std::result::Result<String, String>),
    /// Endereço de uma página de extensão para abrir numa aba.
    ExtensionPage(String),
    /// Modo "só HTTPS": a página tentou ir para um `http://` e a janela cancelou o pedido; o
    /// endereço é o `https://` equivalente.
    Retarget(Id, String),
    /// A página principal terminou de carregar (`true`) ou falhou (`false`, sem contar os pedidos
    /// cancelados pelo próprio usuário).
    NavDone(Id, bool),
    /// Terminou a procura por uma versão nova do Pluma no GitHub.
    UpdateChecked {
        result: std::result::Result<Release, String>,
        manual: bool,
    },
    /// Terminou o download (e a conferência) da versão nova do Pluma.
    UpdateDownloaded(std::result::Result<(), String>),
    /// A troca do programa não deu certo (o motivo, em português).
    UpdateInstallFailed(String),
}

struct Page {
    view: WebView,
    /// Endereço atual, usado pelo bloqueador.
    url: Rc<RefCell<String>>,
    /// Número do script dos "remendos" registrado nesta página (vazio = nenhum).
    scriptlets: String,
}

struct App {
    // A ordem importa: as extensões, os downloads e as páginas são destruídos antes da janela.
    installed: webview2::Installed,
    operations: webview2::Operations,
    finders: webview2::Finders,
    pages: HashMap<Id, Page>,
    ui: WebView,
    context: WebContext,
    window: Window,
    browser: Browser,
    proxy: EventLoopProxy<UserEvent>,
    download_ids: Rc<Cell<u32>>,
    ask: webview2::Ask,
    /// Recusar pedidos de notificação dos sites (cópia da configuração, lida pelas páginas).
    block_notifications: Rc<Cell<bool>>,
    /// Idioma de "Traduzir esta página" no botão direito (cópia da configuração).
    translate_language: Rc<RefCell<String>>,
    /// A janela está minimizada (as páginas passam para o nível de memória baixo).
    minimized: Cell<bool>,
    /// O Pluma desenha a própria barra de título (a janela foi criada sem a do Windows).
    frameless: bool,
    /// Último estado "maximizada" que a barra foi avisada (para não avisar a cada pixel).
    told_maximized: Cell<Option<bool>>,
    /// Janelas que o site abre sem clique do usuário são recusadas (cópia da configuração).
    popup_guard: Rc<Cell<bool>>,
    /// Modo "só HTTPS" (cópia da configuração, lida pela página a cada navegação).
    https_only: Rc<Cell<bool>>,
    /// Argumentos do WebView2: iguais para a barra e para todas as páginas.
    args: String,
    /// As extensões estavam ligadas quando o Pluma abriu (o ambiente do WebView2 nasce assim e
    /// todas as páginas precisam usar o mesmo valor; mudar na configuração vale na próxima abertura).
    extensions_on: bool,
    /// Última vez que se perguntou ao Windows se o Pluma é o navegador padrão.
    default_checked: Instant,
    /// Atende os links de outras cópias; some da lista ao fechar.
    server: Option<instance::Server>,
    clock: Instant,
    redraw: bool,
    /// Depois do próximo redesenho da barra, o cursor vai para o campo de busca.
    focus_find: bool,
    unsaved: bool,
    quit: bool,
    /// Não trocar o programa ao fechar (o instalador está copiando-o neste momento).
    keep_exe: bool,
}

/// Segundos desde 1970 (o relógio de parede), para marcar a última procura de atualização.
fn wall_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn explorer() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("explorer.exe")
}

/// Abre o arquivo baixado com o programa padrão (o mesmo que um duplo clique).
/// O caminho vem do registro do núcleo, nunca da barra.
fn open_file(path: &str) {
    let path = Path::new(path);
    if path.is_absolute() && path.is_file() {
        let _ = Command::new(explorer()).arg(path).spawn();
    }
}

/// Abre a pasta do arquivo com ele selecionado.
fn show_file(path: &str) {
    if Path::new(path).is_absolute() && Path::new(path).exists() {
        // `raw_arg`: o Explorer exige exatamente /select,"caminho"
        let _ = Command::new(explorer())
            .raw_arg(format!("/select,\"{path}\""))
            .spawn();
    }
}

fn error_box(text: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from("Pluma"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn rect(area: Area) -> Rect {
    Rect {
        position: PhysicalPosition::new(area.x, area.y).into(),
        size: PhysicalSize::new(area.width, area.height).into(),
    }
}

fn place(view: &WebView, area: Option<Area>) {
    match area {
        Some(area) => {
            let _ = view.set_bounds(rect(area));
            let _ = view.set_visible(true);
        }
        None => {
            let _ = view.set_visible(false);
        }
    }
}

/// O ícone pequeno da janela: o mesmo logo da página inicial (pena branca num quadrado verde-azulado),
/// já desenhado em 32x32 e guardado em `icone-32.rgba` (4 bytes por ponto: vermelho, verde, azul,
/// transparência). O ícone grande (barra de tarefas) vem do `icone.ico` dentro do `pluma.exe`.
fn icon() -> Option<Icon> {
    const SIZE: u32 = 32;
    let pixels = include_bytes!("../icone-32.rgba");
    if pixels.len() != (SIZE * SIZE * 4) as usize {
        return None;
    }
    Icon::from_rgba(pixels.to_vec(), SIZE, SIZE).ok()
}

fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Pluma")
}

/// Lista embutida mais os arquivos .txt das pastas "listas". Os que o próprio Pluma baixou
/// (na pasta de dados) valem no lugar dos de mesmo nome que vieram junto do programa.
fn load_engine(data: &Path, extras: bool) -> Engine {
    let mut engine = Engine::new();
    engine.add_list(include_str!("../../listas/basico.txt"), true);
    let downloaded = data.join("listas");
    let newer: HashSet<OsString> = std::fs::read_dir(&downloaded)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.file_name())
        .collect();
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("listas")));
    let folders = beside_exe
        .into_iter()
        .map(|dir| (dir, true))
        .chain([(downloaded, false)]);
    for (dir, shipped) in folders {
        let Ok(files) = std::fs::read_dir(dir) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if shipped && newer.contains(&file.file_name()) {
                continue;
            }
            let extra = lists::is_extra(&file.file_name().to_string_lossy());
            if extra && !extras {
                continue;
            }
            if path.extension().is_some_and(|e| e == "txt") {
                if let Ok(bytes) = std::fs::read(path) {
                    // As listas de incômodos existem justamente para esconder coisas "em qualquer
                    // site" (avisos de cookies); nas outras listas isso fica de fora, por peso.
                    engine.add_list(&String::from_utf8_lossy(&bytes), extra);
                }
            }
        }
    }
    engine
}

impl App {
    fn new(event_loop: &EventLoop<UserEvent>) -> Result<App, Box<dyn std::error::Error>> {
        let data = data_dir();
        std::fs::create_dir_all(data.join("listas"))?;
        let store = Store::load(data.clone());
        // "Apagar ao fechar": antes de o motor das páginas abrir, os arquivos ainda não estão em uso.
        if store.config.clear_on_exit {
            let _ = pluma_core::privacy::clear_site_data(&data.join("perfil"));
        }
        let extras = store.config.extra_lists;
        let browser = Browser::new(store, Shield::new(load_engine(&data, extras)));

        // Botões de minimizar, maximizar e fechar na linha das abas: o Pluma tira a barra do
        // Windows (mantendo sombra e bordas para redimensionar) e desenha a dele. Quem preferir a
        // do Windows liga a opção nas configurações ou abre o Pluma com `--barra-do-windows`.
        let frameless = !browser.store.config.native_titlebar
            && !std::env::args().any(|arg| arg == "--barra-do-windows");
        let mut window_builder = WindowBuilder::new()
            .with_title("Pluma")
            .with_inner_size(LogicalSize::new(1200.0, 800.0))
            .with_min_inner_size(LogicalSize::new(520.0, 360.0))
            .with_window_icon(icon());
        if frameless {
            window_builder = window_builder
                .with_decorations(false)
                .with_undecorated_shadow(true);
        }
        let window = window_builder.build(event_loop)?;
        let proxy = event_loop.create_proxy();
        let mut context = WebContext::new(Some(data.join("perfil")));

        let size = window.inner_size();
        let (ui_area, _) = browser.layout(size.width, size.height, window.scale_factor());
        let ipc = proxy.clone();
        let args = browser_args(browser.store.config.low_memory);
        let extensions_on = browser.store.config.extensions;
        let mut builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(args.clone())
            .with_browser_extensions_enabled(extensions_on)
            .with_browser_accelerator_keys(false)
            // o menu do sistema só aparece em caixas de texto (a barra filtra o resto no `contextmenu`)
            .with_default_context_menus(true)
            // a barra nunca pode sair dela mesma: só ela manda comandos ao navegador
            .with_navigation_handler(|url| url.starts_with("about:") || url.starts_with("data:"))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request: Request<String>| {
                let _ = ipc.send_event(UserEvent::Command(request.into_body()));
            })
            .with_html(include_str!("../../ui/toolbar.html"));
        if let Some(area) = ui_area {
            builder = builder.with_bounds(rect(area));
        }
        // a barra só desenha os botões da janela quando o Pluma tirou a barra do Windows
        if frameless {
            builder = builder.with_initialization_script("window.__frameless = true;");
        }
        let ui = builder.build_as_child(&window)?;
        webview2::attach_shortcuts(&ui, proxy.clone())?;
        // Opcional: se falhar, as extensões só deixam de agir. O perfil é o mesmo das páginas.
        let installed: webview2::Installed = Rc::new(RefCell::new(HashMap::new()));
        if extensions_on {
            for (dir, path, on) in browser.extension_dirs() {
                let _ = webview2::add_extension(&ui, &installed, &dir, Path::new(&path), on);
            }
        }
        let owner = window.hwnd();
        let ask_download = browser.store.config.ask_download;
        let block_notifications = Rc::new(Cell::new(browser.store.config.block_notifications));
        let popup_guard = Rc::new(Cell::new(browser.store.config.popup_guard));
        let translate_language = Rc::new(RefCell::new(browser.store.config.translate_lang.clone()));
        let https_only = Rc::new(Cell::new(browser.store.config.https_only));
        // downloads guardados da última vez já usam os primeiros números
        let first_download = browser.download_id_floor();

        Ok(App {
            installed,
            operations: Rc::new(RefCell::new(HashMap::new())),
            finders: Rc::new(RefCell::new(HashMap::new())),
            pages: HashMap::new(),
            ui,
            context,
            window,
            browser,
            proxy,
            download_ids: Rc::new(Cell::new(first_download)),
            ask: webview2::Ask {
                enabled: Rc::new(Cell::new(ask_download)),
                open: Rc::new(Cell::new(false)),
                folder: Rc::new(RefCell::new(String::new())),
                owner,
            },
            block_notifications,
            translate_language,
            minimized: Cell::new(false),
            frameless,
            told_maximized: Cell::new(None),
            popup_guard,
            https_only,
            args,
            extensions_on,
            default_checked: Instant::now(),
            server: None,
            clock: Instant::now(),
            redraw: false,
            focus_find: false,
            unsaved: false,
            quit: false,
            keep_exe: false,
        })
    }

    /// Baixa as listas de bloqueio em outro fio e depois monta o motor novo lá mesmo, para o
    /// navegador não travar. A rodada automática espera um pouco, para não competir com a
    /// abertura das abas.
    fn update_lists(&self, manual: bool) {
        let proxy = self.proxy.clone();
        let data = data_dir();
        let extras = self.browser.store.config.extra_lists;
        std::thread::spawn(move || {
            if !manual {
                std::thread::sleep(Duration::from_secs(20));
            }
            let curl = updater::curl_path();
            let sources = lists::active_sources(extras);
            let outcome = updater::run(&data, manual, curl.as_deref(), &sources);
            let engine = (outcome.downloaded > 0).then(|| Box::new(load_engine(&data, extras)));
            let _ = proxy.send_event(UserEvent::Lists {
                engine,
                downloaded: outcome.downloaded,
                failed: outcome.failed,
                manual,
            });
        });
    }

    fn now(&self) -> u64 {
        self.clock.elapsed().as_secs()
    }

    fn create_page(&mut self, id: Id, private: bool) -> Result<Page, Box<dyn std::error::Error>> {
        let url = Rc::new(RefCell::new(String::new()));
        let shield = Rc::clone(&self.browser.shield);

        let (nav_url, popup_url) = (Rc::clone(&url), Rc::clone(&url));
        let popup_shield = Rc::clone(&shield);
        let initiated = Rc::new(Cell::new(true));
        let popup_initiated = Rc::clone(&initiated);
        let popup_guard = Rc::clone(&self.popup_guard);
        let https_only = Rc::clone(&self.https_only);
        let on_secure = self.proxy.clone();
        let on_navigate = self.proxy.clone();
        let on_load = self.proxy.clone();
        let on_title = self.proxy.clone();
        let on_popup = self.proxy.clone();
        let on_pick = self.proxy.clone();

        // A página nasce vazia; o endereço só é carregado depois que o bloqueador está ligado.
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_additional_browser_args(self.args.clone())
            .with_browser_extensions_enabled(self.extensions_on)
            // ferramentas do desenvolvedor só nas páginas (nunca na barra do Pluma)
            .with_devtools(true)
            .with_incognito(private)
            .with_visible(false)
            .with_focused(false)
            .with_navigation_handler(move |target| {
                // Modo "só HTTPS": cancela o pedido `http://` e manda abrir o `https://`.
                if https_only.get() {
                    if let Some(secure) = pluma_core::privacy::upgrade_https(&target) {
                        let _ = on_secure.send_event(UserEvent::Retarget(id, secure));
                        return false;
                    }
                }
                if pluma_core::browser::is_web(&target) {
                    nav_url.borrow_mut().clone_from(&target);
                }
                let _ = on_navigate.send_event(UserEvent::Navigating(id, target));
                true
            })
            .with_on_page_load_handler(move |event, _| {
                let _ = on_load.send_event(match event {
                    PageLoadEvent::Started => UserEvent::Started(id),
                    PageLoadEvent::Finished => UserEvent::Loaded(id),
                });
            })
            .with_document_title_changed_handler(move |title| {
                let _ = on_title.send_event(UserEvent::Title(id, title));
            })
            // Único canal que o site tem com o navegador: só o "Bloquear elemento" o usa. Tudo
            // que não começa com o prefixo dele (ou é grande demais) é jogado fora aqui mesmo;
            // o núcleo ainda confere a senha, a aba e o seletor.
            .with_ipc_handler(move |request: Request<String>| {
                let body = request.into_body();
                if picker::is_candidate(&body) || pluma_core::pip::is_candidate(&body) {
                    let _ = on_pick.send_event(UserEvent::PagePick(id, body));
                }
            })
            .with_new_window_req_handler(move |target, features| {
                let page = popup_url.borrow();
                if popup_shield.borrow().blocks_popup(&page, &target) {
                    let _ = on_popup.send_event(UserEvent::Blocked(id));
                    return NewWindowResponse::Deny;
                }
                // Janela que o site abriu sozinho (sem clique do usuário): recusada, a não ser que
                // o bloqueador esteja desligado neste site ou a opção esteja desligada.
                if popup_guard.get() && !popup_initiated.get() && popup_shield.borrow().active_for(&page) {
                    let _ = on_popup.send_event(UserEvent::Blocked(id));
                    return NewWindowResponse::Deny;
                }
                // Janelinhas com tamanho definido (login com Google, pagamento) precisam
                // abrir como janela de verdade para conseguir responder à página.
                let web = target.starts_with("http://") || target.starts_with("https://");
                if !web || features.size.is_some() {
                    return NewWindowResponse::Allow;
                }
                let _ = on_popup.send_event(UserEvent::NewWindow(id, target));
                NewWindowResponse::Deny
            })
            .build_as_child(&self.window)?;

        // Opcional: sem ele só ficam de fora os remendos (anúncios de vídeo e anti-bloqueador).
        // Precisa estar registrado antes de a página carregar o primeiro endereço.
        let mut scriptlets = String::new();
        let script = shield.borrow().page_script();
        let _ = webview2::set_scriptlets(&view, script.as_deref(), &mut scriptlets);

        webview2::attach_blocker(&view, id, Rc::clone(&url), shield, self.proxy.clone())?;
        webview2::attach_page_events(&view, id, Rc::clone(&url), self.proxy.clone())?;
        webview2::attach_shortcuts(&view, self.proxy.clone())?;
        // Opcional: sem ele o modo "só HTTPS" não consegue avisar quando o site não tem https.
        let _ = webview2::attach_navigation_done(&view, id, self.proxy.clone());
        // Opcional: sem ele a guarda de janelas só age pelo script dentro da página.
        let _ = webview2::attach_user_initiated(&view, initiated);
        // Opcional: falta apenas em versões muito antigas do WebView2.
        let _ = webview2::enable_autofill(&view);
        // Também opcional: se falhar, o download ainda acontece, só que sem o painel.
        let _ = webview2::attach_downloads(
            &view,
            id,
            Rc::clone(&url),
            Rc::clone(&self.download_ids),
            Rc::clone(&self.operations),
            self.ask.clone(),
            self.proxy.clone(),
        );
        // Também opcionais: sem a busca nativa a janela usa a simples; sem o aviso de zoom,
        // só deixa de lembrar o zoom que o usuário mudou com a roda do mouse.
        let _ = webview2::attach_find(&view, id, Rc::clone(&self.finders), self.proxy.clone());
        let _ = webview2::attach_zoom(&view, id, self.proxy.clone());
        // Também opcional: sem ele os pedidos de notificação dos sites voltam a mostrar a pergunta.
        let _ = webview2::attach_permissions(&view, Rc::clone(&self.block_notifications));
        // Também opcional: sem ele a tela dividida só troca de lado pela lista de abas.
        let _ = webview2::attach_focus(&view, id, self.proxy.clone());
        // Também opcional: sem ele o botão direito fica só com o menu do próprio WebView2.
        let _ = webview2::attach_context_menu(&view, Rc::clone(&self.translate_language), self.proxy.clone());
        Ok(Page {
            view,
            url,
            scriptlets,
        })
    }

    /// Páginas à vista usam o nível normal de memória; as escondidas (e todas, com a janela
    /// minimizada) o nível baixo, que o Chromium aproveita para devolver memória ao Windows.
    fn memory_levels(&self) {
        let shown = self.browser.visible_tabs();
        let minimized = self.minimized.get();
        for (other, page) in &self.pages {
            let _ = page.view.set_memory_usage_level(if shown.contains(other) && !minimized {
                MemoryUsageLevel::Normal
            } else {
                MemoryUsageLevel::Low
            });
        }
    }

    fn layout(&self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // janela minimizada: esconder tudo economiza processador e memória
            let _ = self.ui.set_visible(false);
            let _ = self.ui.set_memory_usage_level(MemoryUsageLevel::Low);
            for page in self.pages.values() {
                let _ = page.view.set_visible(false);
                let _ = page.view.set_memory_usage_level(MemoryUsageLevel::Low);
            }
            self.minimized.set(true);
            return;
        }
        if self.frameless {
            // o botão de maximizar vira "restaurar" (e as bordas de cima somem) com a janela cheia
            let maximized = self.window.is_maximized();
            if self.told_maximized.replace(Some(maximized)) != Some(maximized) {
                let _ = self.ui.evaluate_script(&format!(
                    "window.Pluma&&window.Pluma.maximized({maximized})"
                ));
            }
        }
        if self.minimized.replace(false) {
            // voltou: a barra e as páginas à vista recuperam o nível normal
            let _ = self.ui.set_memory_usage_level(MemoryUsageLevel::Normal);
            self.memory_levels();
        }
        let fullscreen = self.browser.window_fullscreen || self.browser.video_fullscreen;
        if self.window.fullscreen().is_some() != fullscreen {
            self.window
                .set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        let (ui, page) = self
            .browser
            .layout(size.width, size.height, self.window.scale_factor());
        place(&self.ui, ui);
        // uma página (ou duas, na tela dividida); as outras ficam escondidas
        let panes = page.map(|area| self.browser.panes(area)).unwrap_or_default();
        for (id, p) in &self.pages {
            let area = panes.iter().find(|(pane, _)| pane == id).map(|(_, a)| *a);
            place(&p.view, area);
        }
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Create { id, private } => match self.create_page(id, private) {
                    Ok(page) => {
                        self.pages.insert(id, page);
                    }
                    Err(error) => error_box(&format!("Não consegui abrir a aba: {error}")),
                },
                Effect::Load { id, url } => {
                    let Some(page) = self.pages.get(&id) else {
                        continue;
                    };
                    page.url.borrow_mut().clone_from(&url);
                    if url.is_empty() {
                        let private = self.browser.tab(id).is_some_and(|t| t.private);
                        let _ = page.view.load_html(&self.browser.new_tab_page(private));
                    } else {
                        let _ = page.view.load_url(&url);
                    }
                }
                Effect::Destroy(id) => {
                    webview2::forget_tab_downloads(&self.operations, id);
                    webview2::forget_find(&self.finders, id);
                    self.pages.remove(&id);
                }
                Effect::ShowPage { id, html } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.load_html(&html);
                    }
                }
                Effect::OpenFile(path) => open_file(&path),
                Effect::ShowFile(path) => show_file(&path),
                Effect::CancelDownload(id) => webview2::cancel_download(&self.operations, id),
                Effect::PauseDownload(id) => webview2::pause_download(&self.operations, id),
                Effect::ResumeDownload(id) => webview2::resume_download(&self.operations, id),
                Effect::FindStart {
                    id,
                    text,
                    case_sensitive,
                } => {
                    let Some(page) = self.pages.get(&id) else {
                        continue;
                    };
                    let native = webview2::start_find(
                        &page.view,
                        &self.finders,
                        id,
                        &text,
                        case_sensitive,
                        &self.proxy,
                    );
                    if !native {
                        // WebView2 antigo: busca simples, sem contador de resultados
                        let script = format!("window.find({},{},false,true)", json(&text), case_sensitive);
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::FindStep { id, forward } => {
                    let Some(page) = self.pages.get(&id) else {
                        continue;
                    };
                    if !webview2::step_find(&self.finders, id, forward) {
                        let find = &self.browser.find;
                        let script = format!(
                            "window.find({},{},{},true)",
                            json(&find.text),
                            find.case_sensitive,
                            !forward
                        );
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::FindStop(id) => {
                    if self.finders.borrow().contains_key(&id) {
                        webview2::stop_find(&self.finders, id);
                    } else if let Some(page) = self.pages.get(&id) {
                        let _ = page
                            .view
                            .evaluate_script("window.getSelection()&&window.getSelection().removeAllRanges()");
                    }
                }
                Effect::ImportBookmarks(kind) => {
                    // Em outro fio: a janela "Abrir" e a leitura dos arquivos não travam o navegador.
                    let proxy = self.proxy.clone();
                    let owner = self.ask.owner;
                    std::thread::spawn(move || {
                        let files = if import::is_html(&kind) == Some(true) {
                            let filter =
                                "Favoritos (*.html;*.htm)\0*.html;*.htm\0Todos os arquivos (*.*)\0*.*\0\0";
                            match dialogs::open_file(owner, "Importar favoritos", filter) {
                                Some(path) => importer::html_file(&path),
                                // cancelou a janela: não há o que avisar
                                None => return,
                            }
                        } else {
                            importer::browser_files(&kind)
                        };
                        let _ = proxy.send_event(UserEvent::ImportFiles(kind, files));
                    });
                }
                Effect::UpdateLists => self.update_lists(true),
                Effect::UpdateCheck { manual } => {
                    // Em outro fio. A procura automática espera um pouco, para não competir com a
                    // abertura das abas.
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        if !manual {
                            std::thread::sleep(Duration::from_secs(20));
                        }
                        let curl = updater::curl_path();
                        let result = selfupdate::check(curl.as_deref(), update::repo());
                        let _ = proxy.send_event(UserEvent::UpdateChecked { result, manual });
                    });
                }
                Effect::UpdateDownload(release) => {
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        let curl = updater::curl_path();
                        let result = match selfupdate::exe() {
                            Some(exe) => selfupdate::download(curl.as_deref(), &release, exe),
                            None => Err("Não sei onde o programa está guardado.".to_string()),
                        };
                        let _ = proxy.send_event(UserEvent::UpdateDownloaded(result));
                    });
                }
                Effect::UpdateRestart => {
                    let outcome = match selfupdate::exe() {
                        Some(exe) => selfupdate::restart(exe, update::version()),
                        None => Err("não sei onde o programa está guardado.".to_string()),
                    };
                    match outcome {
                        Ok(opened) => {
                            if !opened {
                                error_box("O Pluma foi atualizado, mas não consegui abri-lo de novo sozinho. Abra-o pelo atalho ou pelo arquivo.");
                            }
                            // a cópia nova espera esta terminar de fechar
                            self.quit = true;
                        }
                        Err(error) => {
                            let _ = self.proxy.send_event(UserEvent::UpdateInstallFailed(error));
                        }
                    }
                }
                Effect::ExtensionPickFile => {
                    // Em outro fio: a janela "Abrir" não trava o navegador.
                    let proxy = self.proxy.clone();
                    let owner = self.ask.owner;
                    std::thread::spawn(move || {
                        let filter = "Extensão (manifest.json, .crx, .zip)\0manifest.json;*.crx;*.zip\0Todos os arquivos (*.*)\0*.*\0\0";
                        // cancelou a janela: não há o que avisar
                        if let Some(path) = dialogs::open_file(owner, "Adicionar extensão", filter) {
                            let _ = proxy.send_event(UserEvent::ExtensionFile(path));
                        }
                    });
                }
                Effect::ExtensionArchive(path) => {
                    let proxy = self.proxy.clone();
                    let data = data_dir();
                    std::thread::spawn(move || {
                        let tar = extensions::tar_path();
                        let result = extensions::install_archive(&data, Path::new(&path), tar.as_deref(), None);
                        let _ = proxy.send_event(UserEvent::ExtensionInstalled(result));
                    });
                }
                Effect::ExtensionDownload { id } => {
                    let proxy = self.proxy.clone();
                    let data = data_dir();
                    std::thread::spawn(move || {
                        let (curl, tar) = (updater::curl_path(), extensions::tar_path());
                        let result = extensions::download_store(&data, &id, curl.as_deref(), tar.as_deref());
                        let _ = proxy.send_event(UserEvent::ExtensionInstalled(result));
                    });
                }
                Effect::ExtensionAdd(dir) => {
                    if self.extensions_on {
                        let path = pluma_core::extensions::folder(&data_dir()).join(&dir);
                        let on = !self.browser.store.config.extensions_off.contains(&dir);
                        let _ = webview2::add_extension(&self.ui, &self.installed, &dir, &path, on);
                    }
                }
                Effect::ExtensionRemove(dir) => webview2::remove_extension(&self.installed, &dir),
                Effect::ExtensionEnable { dir, on } => {
                    webview2::enable_extension(&self.installed, &dir, on);
                }
                Effect::ExtensionOpen { dir, page } => {
                    let event = match webview2::extension_page(&self.installed, &dir, &page) {
                        Some(url) => UserEvent::ExtensionPage(url),
                        None => UserEvent::ExtensionInstalled(Err(
                            "A extensão ainda não está pronta (ou o Pluma foi aberto com as extensões desligadas). Reinicie o Pluma e tente de novo.".to_string(),
                        )),
                    };
                    let _ = self.proxy.send_event(event);
                }
                Effect::ExtensionsFolder => {
                    let folder = pluma_core::extensions::folder(&data_dir());
                    let _ = std::fs::create_dir_all(&folder);
                    system::show_folder(&folder);
                }
                Effect::PickElement { id, script } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::PageScript { id, script } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::PipScript { id, script } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::PipClick { id, x, y } => {
                    if let Some(page) = self.pages.get(&id) {
                        let proxy = self.proxy.clone();
                        let report: Rc<dyn Fn(bool)> = Rc::new(move |ok| {
                            if !ok {
                                let _ = proxy.send_event(UserEvent::PipClickFailed(id));
                            }
                        });
                        if webview2::click_page(&page.view, x, y, Rc::clone(&report)).is_err() {
                            report(false);
                        }
                    }
                }
                Effect::Mobile { id, on, reload } => {
                    if let Some(page) = self.pages.get(&id) {
                        let proxy = self.proxy.clone();
                        let finished: Rc<dyn Fn(bool)> = Rc::new(move |ok| {
                            if !ok {
                                let _ = proxy.send_event(UserEvent::MobileFailed(id));
                            } else if reload {
                                let _ = proxy.send_event(UserEvent::MobileApplied(id));
                            }
                        });
                        if webview2::set_mobile(&page.view, on, Rc::clone(&finished)).is_err() {
                            finished(false);
                        }
                    }
                }
                Effect::ReloadEngine => {
                    // montar o motor (centenas de milhares de regras) não pode travar a janela
                    let proxy = self.proxy.clone();
                    let data = data_dir();
                    let extras = self.browser.store.config.extra_lists;
                    std::thread::spawn(move || {
                        let engine = Box::new(load_engine(&data, extras));
                        let _ = proxy.send_event(UserEvent::Engine(engine));
                    });
                }
                Effect::FocusFind => {
                    self.focus_find = true;
                    self.redraw = true;
                }
                Effect::SetZoom { id, percent } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.zoom(f64::from(percent) / 100.0);
                    }
                }
                Effect::Show(_) => self.memory_levels(),
                Effect::Back(id) => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.go_back();
                    }
                }
                Effect::Forward(id) => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.go_forward();
                    }
                }
                Effect::Reload(id) => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.reload();
                    }
                }
                Effect::FocusAddress => {
                    let _ = self.ui.focus();
                    let _ = self.ui.evaluate_script("window.Pluma&&Pluma.focusAddress()");
                }
                Effect::FocusPage(id) => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.focus();
                    }
                }
                Effect::DevTools(id) => {
                    if let Some(page) = self.pages.get(&id) {
                        webview2::open_devtools(&page.view);
                    }
                }
                Effect::UiScript(script) => {
                    let _ = self.ui.evaluate_script(&script);
                }
                Effect::RefreshScriptlets => {
                    let script = self.browser.shield.borrow().page_script();
                    for page in self.pages.values_mut() {
                        let _ = webview2::set_scriptlets(
                            &page.view,
                            script.as_deref(),
                            &mut page.scriptlets,
                        );
                    }
                }
                Effect::Cosmetic(id) => {
                    let (Some(page), Some(tab)) = (self.pages.get(&id), self.browser.tab(id))
                    else {
                        continue;
                    };
                    let script = self.browser.shield.borrow().cosmetic_script(&tab.url);
                    if let Some(script) = script {
                        let _ = page.view.evaluate_script(&script);
                    }
                }
                Effect::MakeDefault => {
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        let ok = std::env::current_exe().is_ok_and(|exe| system::register(&exe));
                        if ok {
                            system::open_default_apps();
                        }
                        let _ = proxy.send_event(UserEvent::DefaultRegistered(ok));
                        let _ = proxy.send_event(UserEvent::DefaultStatus(system::is_default()));
                    });
                }
                Effect::InstallSelf => {
                    let started = std::env::current_exe().is_ok_and(|exe| system::install_self(&exe));
                    if started {
                        // o instalador precisa do programa fechado para copiá-lo
                        self.keep_exe = true;
                        self.quit = true;
                    } else {
                        error_box("Não consegui abrir o instalador.");
                    }
                }
                Effect::Layout => self.layout(),
                Effect::Render => self.redraw = true,
                Effect::Quit => self.quit = true,
                Effect::Window(action) => match action {
                    WindowAction::Minimize => self.window.set_minimized(true),
                    WindowAction::ToggleMaximize => {
                        self.window.set_maximized(!self.window.is_maximized());
                    }
                    WindowAction::Drag => {
                        let _ = self.window.drag_window();
                    }
                    WindowAction::Resize(edge) => {
                        let direction = match edge {
                            "n" => ResizeDirection::North,
                            "ne" => ResizeDirection::NorthEast,
                            "nw" => ResizeDirection::NorthWest,
                            "e" => ResizeDirection::East,
                            "w" => ResizeDirection::West,
                            "s" => ResizeDirection::South,
                            "se" => ResizeDirection::SouthEast,
                            _ => ResizeDirection::SouthWest,
                        };
                        let _ = self.window.drag_resize_window(direction);
                    }
                },
            }
        }
    }

    fn handle(&mut self, event: UserEvent) {
        let now = self.now();
        let effects = match event {
            UserEvent::Command(command) => self.browser.command(&command, now),
            UserEvent::Navigating(id, url) => self.browser.navigating(id, &url),
            UserEvent::Started(id) => self.browser.started(id),
            UserEvent::Loaded(id) => self.browser.loaded(id),
            UserEvent::Title(id, title) => self.browser.title_changed(id, &title),
            UserEvent::History(id, url, back, forward) => {
                self.browser.history_changed(id, &url, back, forward)
            }
            UserEvent::Blocked(id) => self.browser.blocked(id),
            UserEvent::NewWindow(id, url) => self.browser.new_window(id, &url, now),
            UserEvent::VideoFullscreen(id, on) => self.browser.video_fullscreen(id, on),
            UserEvent::DownloadStarted(tab, download, url, path, total) => {
                self.browser.download_started(download, tab, &url, &path, total)
            }
            UserEvent::DownloadProgress(download, received, total) => {
                self.browser.download_progress(download, received, total)
            }
            UserEvent::DownloadDeclined(tab) => self.browser.download_declined(tab),
            UserEvent::FindResult(id, index, count) => self.browser.find_result(id, index, count),
            UserEvent::Zoom(id, percent) => self.browser.zoom_changed(id, percent),
            UserEvent::PageFocused(id) => self.browser.pane_focused(id),
            UserEvent::External(url) => {
                self.bring_to_front();
                self.browser.open_external(&url, now)
            }
            UserEvent::DefaultStatus(is_default) => self.browser.default_status(is_default),
            UserEvent::DefaultRegistered(ok) => self.browser.default_registered(ok),
            UserEvent::ImportFiles(kind, files) => self.browser.import_files(&kind, &files),
            UserEvent::PagePick(id, body) => self.browser.page_message(id, &body),
            UserEvent::PipClickFailed(id) => self.browser.pip_click_failed(id),
            UserEvent::MobileApplied(id) => vec![Effect::Reload(id)],
            UserEvent::MobileFailed(id) => self.browser.mobile_failed(id),
            UserEvent::ExtensionFile(path) => self.browser.extension_file_chosen(&path),
            UserEvent::ExtensionInstalled(result) => self.browser.extension_installed(result),
            UserEvent::ExtensionPage(url) => self.browser.open_extension_page(&url, now),
            UserEvent::Retarget(id, url) => self.browser.retarget(id, &url),
            UserEvent::NavDone(id, ok) => self.browser.navigation_done(id, ok),
            UserEvent::UpdateChecked { result, manual } => {
                self.browser.update_checked(result, manual, wall_clock())
            }
            UserEvent::UpdateDownloaded(result) => self.browser.update_downloaded(result),
            UserEvent::UpdateInstallFailed(error) => self.browser.update_install_failed(&error),
            UserEvent::Engine(engine) => {
                self.browser.shield.borrow_mut().engine = *engine;
                self.browser.apply_my_filters();
                Vec::new()
            }
            UserEvent::Lists {
                engine,
                downloaded,
                failed,
                manual,
            } => {
                if let Some(engine) = engine {
                    self.browser.shield.borrow_mut().engine = *engine;
                    // as regras do "Bloquear elemento" não vêm das listas: voltam por cima
                    self.browser.apply_my_filters();
                }
                let rules = self.browser.shield.borrow().engine.rule_count();
                self.browser.lists_done(downloaded, failed, rules, manual)
            }
            UserEvent::DownloadChanged(download, state, note) => {
                if state.finished() {
                    webview2::forget_download(&self.operations, download);
                }
                if state == DownloadState::Failed {
                    self.browser.download_failed(download, note)
                } else {
                    self.browser.download_state(download, state)
                }
            }
        };
        self.unsaved = true;
        self.ask.enabled.set(self.browser.store.config.ask_download);
        self.block_notifications
            .set(self.browser.store.config.block_notifications);
        self.popup_guard.set(self.browser.store.config.popup_guard);
        self.translate_language
            .replace(self.browser.store.config.translate_lang.clone());
        self.https_only.set(self.browser.store.config.https_only);
        self.apply(effects);
    }

    /// Traz a janela para a frente (outra cópia do Pluma pediu um link).
    fn bring_to_front(&self) {
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_visible(true);
        self.window.set_focus();
    }

    /// Pergunta ao Windows (em outro fio) se o Pluma é o navegador padrão. `heal`: refaz o
    /// registro se for, para o caminho do programa continuar certo depois de uma atualização.
    fn check_default(&mut self, heal: bool) {
        if !heal && self.default_checked.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.default_checked = Instant::now();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let is_default = system::is_default();
            if is_default && heal {
                if let Ok(exe) = std::env::current_exe() {
                    if system::is_installed_copy(&exe) {
                        let _ = system::register(&exe);
                    }
                }
            }
            let _ = proxy.send_event(UserEvent::DefaultStatus(is_default));
        });
    }

    fn tick(&mut self) {
        for id in self.browser.sleep_candidates(self.now()) {
            let playing = self
                .pages
                .get(&id)
                .is_some_and(|p| webview2::is_playing_audio(&p.view));
            if !playing {
                let effects = self.browser.put_to_sleep(id);
                self.apply(effects);
            }
        }
        // hora de procurar versão nova do Pluma? (só se a opção estiver ligada)
        let effects = self.browser.update_poll(wall_clock());
        if !effects.is_empty() {
            self.unsaved = true;
            self.apply(effects);
        }
        if self.unsaved {
            self.browser.save();
            self.unsaved = false;
        }
    }

    /// Redesenha a barra uma vez só, mesmo que muitos eventos tenham chegado juntos.
    fn flush_ui(&mut self) {
        if self.redraw {
            self.redraw = false;
            let script = format!("window.Pluma&&Pluma.render({})", self.browser.state_json());
            let _ = self.ui.evaluate_script(&script);
            let title = match self.browser.tab(self.browser.active) {
                Some(tab) => format!("{} - Pluma", tab.title),
                None => "Pluma".to_string(),
            };
            self.window.set_title(&title);
            if std::mem::take(&mut self.focus_find) {
                let _ = self.ui.focus();
                let _ = self.ui.evaluate_script("window.Pluma&&Pluma.focusFind()");
            }
        }
    }
}

pub fn run() {
    std::panic::set_hook(Box::new(|info| {
        error_box(&format!("O Pluma encontrou um erro e vai fechar.\n\n{info}"));
    }));

    selfupdate::init();
    // Uma janela só: se o Pluma já está aberto, entrega a ele o link e fecha esta cópia.
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    // Aberto pela atualização: a cópia antiga ainda está fechando, então espera ela sair antes de
    // assumir a janela única (senão entregaria o pedido a quem está de saída).
    let after_update = match arguments.iter().position(|a| a == selfupdate::AFTER_UPDATE) {
        Some(index) => {
            arguments.remove(index);
            true
        }
        None => false,
    };
    let address = arguments
        .first()
        .map(|arg| pluma_core::url::from_launch_argument(arg));
    let _ = std::fs::create_dir_all(data_dir());
    if after_update {
        let _ = instance::wait_until_free(&data_dir(), Duration::from_secs(20));
    }
    let server = match instance::start(&data_dir(), address.as_deref().unwrap_or(""), || unsafe {
        // quem acabou de ser chamado pelo usuário pode passar o direito de ir para a frente
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }) {
        Role::Forwarded => return,
        Role::Primary(server) => server,
    };

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    // Já atende as outras cópias enquanto a janela ainda abre: os pedidos esperam na fila do
    // programa e são tratados assim que a janela estiver pronta.
    let notify = event_loop.create_proxy();
    server.serve(move |url| {
        let _ = notify.send_event(UserEvent::External(url));
    });
    let mut app = match App::new(&event_loop) {
        Ok(app) => app,
        Err(error) => {
            error_box(&format!(
                "Não consegui iniciar. Confira se o \"Microsoft Edge WebView2 Runtime\" está instalado.\n\n{error}"
            ));
            return;
        }
    };

    app.server = Some(server);
    let effects = app.browser.start(address.as_deref(), 0);
    app.apply(effects);
    // Depois de uma atualização (e na primeira vez): aba com as novidades. Quem veio abrir um
    // link não é interrompido; as novidades aparecem na próxima abertura.
    if address.is_none() {
        let now = app.now();
        let effects = app.browser.whats_new(now);
        app.apply(effects);
        app.unsaved = true;
    }
    // sobras da atualização anterior (programa antigo, downloads pela metade)
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(5));
        if let Some(exe) = selfupdate::exe() {
            selfupdate::cleanup(exe, update::version());
        }
    });
    app.check_default(true);
    if app.browser.store.config.auto_lists {
        app.update_lists(false);
    }
    let mut next_tick = Instant::now() + TICK;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(next_tick);
        match event {
            Event::UserEvent(event) => app.handle(event),
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => app.quit = true,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => app.layout(),
                WindowEvent::Moved(_) => {
                    webview2::window_moved(&app.ui);
                    for page in app.pages.values() {
                        webview2::window_moved(&page.view);
                    }
                }
                WindowEvent::Focused(true) => {
                    if let Some(page) = app.pages.get(&app.browser.active) {
                        let _ = page.view.focus();
                    }
                    // de volta da tela "Aplicativos padrão" do Windows (ou com as configurações
                    // abertas): confere a escolha do usuário
                    if app.browser.panel == Panel::Settings || !app.browser.default_note.is_empty() {
                        app.check_default(false);
                    }
                }
                _ => {}
            },
            Event::MainEventsCleared => {
                if Instant::now() >= next_tick {
                    app.tick();
                    next_tick = Instant::now() + TICK;
                    *control_flow = ControlFlow::WaitUntil(next_tick);
                }
                app.flush_ui();
            }
            _ => {}
        }
        if app.quit {
            app.browser.save();
            if let Some(server) = app.server.take() {
                server.forget();
            }
            app.operations.borrow_mut().clear();
            app.finders.borrow_mut().clear();
            app.pages.clear();
            // Uma versão nova já baixada e conferida entra agora, para a próxima abertura já ser
            // ela (se não houver nenhuma, ou se algo falhar, nada muda).
            if !app.keep_exe {
                if let Some(exe) = selfupdate::exe() {
                    let _ = selfupdate::apply(exe, update::version());
                }
            }
            *control_flow = ControlFlow::Exit;
        }
    });
}
