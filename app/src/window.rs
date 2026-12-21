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
use pluma_core::browser::{Area, Browser, Effect, Id};
use pluma_core::downloads::DownloadState;
use pluma_core::import;
use pluma_core::lists;
use pluma_core::shield::Shield;
use pluma_core::text::json;
use pluma_core::store::Store;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Fullscreen, Icon, Window, WindowBuilder};
use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::http::Request;
use wry::{
    MemoryUsageLevel, NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::{dialogs, importer, updater, webview2};

/// Todas as páginas precisam usar os mesmos argumentos. A lista padrão do `wry` também
/// desliga o SmartScreen (proteção contra golpes); aqui ele fica ligado.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI";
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
}

struct Page {
    view: WebView,
    /// Endereço atual, usado pelo bloqueador.
    url: Rc<RefCell<String>>,
    /// Número do script dos "remendos" registrado nesta página (vazio = nenhum).
    scriptlets: String,
}

struct App {
    // A ordem importa: os downloads e as páginas são destruídos antes da janela.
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
    clock: Instant,
    redraw: bool,
    /// Depois do próximo redesenho da barra, o cursor vai para o campo de busca.
    focus_find: bool,
    unsaved: bool,
    quit: bool,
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

/// Ícone desenhado em código: uma pena branca sobre um quadrado verde-azulado.
fn icon() -> Option<Icon> {
    const SIZE: i32 = 32;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // coordenadas giradas 45 graus: "along" segue a haste, "across" é a largura
            let along = (x - y) as f32 / 1.414;
            let across = (x + y - (SIZE - 1)) as f32 / 1.414;
            let feather = (along / 13.0).powi(2) + (across / 5.5).powi(2) <= 1.0;
            let shaft = across.abs() < 0.8 && along.abs() < 16.0;
            let color: [u8; 4] = if shaft {
                [15, 118, 110, 255]
            } else if feather {
                [255, 253, 249, 255]
            } else {
                [15, 118, 110, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    Icon::from_rgba(pixels, SIZE as u32, SIZE as u32).ok()
}

fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Pluma")
}

/// Lista embutida mais os arquivos .txt das pastas "listas". Os que o próprio Pluma baixou
/// (na pasta de dados) valem no lugar dos de mesmo nome que vieram junto do programa.
fn load_engine(data: &Path) -> Engine {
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
            if path.extension().is_some_and(|e| e == "txt") {
                if let Ok(bytes) = std::fs::read(path) {
                    engine.add_list(&String::from_utf8_lossy(&bytes), false);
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
        let browser = Browser::new(store, Shield::new(load_engine(&data)));

        let window = WindowBuilder::new()
            .with_title("Pluma")
            .with_inner_size(LogicalSize::new(1200.0, 800.0))
            .with_min_inner_size(LogicalSize::new(520.0, 360.0))
            .with_window_icon(icon())
            .build(event_loop)?;
        let proxy = event_loop.create_proxy();
        let mut context = WebContext::new(Some(data.join("perfil")));

        let size = window.inner_size();
        let (ui_area, _) = browser.layout(size.width, size.height, window.scale_factor());
        let ipc = proxy.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(BROWSER_ARGS)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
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
        let ui = builder.build_as_child(&window)?;
        webview2::attach_shortcuts(&ui, proxy.clone())?;
        let owner = window.hwnd();
        let ask_download = browser.store.config.ask_download;
        // downloads guardados da última vez já usam os primeiros números
        let first_download = browser.download_id_floor();

        Ok(App {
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
            clock: Instant::now(),
            redraw: false,
            focus_find: false,
            unsaved: false,
            quit: false,
        })
    }

    /// Baixa as listas de bloqueio em outro fio e depois monta o motor novo lá mesmo, para o
    /// navegador não travar. A rodada automática espera um pouco, para não competir com a
    /// abertura das abas.
    fn update_lists(&self, manual: bool) {
        let proxy = self.proxy.clone();
        let data = data_dir();
        std::thread::spawn(move || {
            if !manual {
                std::thread::sleep(Duration::from_secs(20));
            }
            let curl = updater::curl_path();
            let outcome = updater::run(&data, manual, curl.as_deref(), &lists::SOURCES);
            let engine = (outcome.downloaded > 0).then(|| Box::new(load_engine(&data)));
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
        let on_navigate = self.proxy.clone();
        let on_load = self.proxy.clone();
        let on_title = self.proxy.clone();
        let on_popup = self.proxy.clone();

        // A página nasce vazia; o endereço só é carregado depois que o bloqueador está ligado.
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_additional_browser_args(BROWSER_ARGS)
            .with_incognito(private)
            .with_visible(false)
            .with_focused(false)
            .with_navigation_handler(move |target| {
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
            .with_new_window_req_handler(move |target, features| {
                let page = popup_url.borrow();
                if popup_shield.borrow().blocks_popup(&page, &target) {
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
        let script = shield.borrow().scriptlet_script();
        let _ = webview2::set_scriptlets(&view, script.as_deref(), &mut scriptlets);

        webview2::attach_blocker(&view, id, Rc::clone(&url), shield, self.proxy.clone())?;
        webview2::attach_page_events(&view, id, Rc::clone(&url), self.proxy.clone())?;
        webview2::attach_shortcuts(&view, self.proxy.clone())?;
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
        // Também opcional: sem ele a tela dividida só troca de lado pela lista de abas.
        let _ = webview2::attach_focus(&view, id, self.proxy.clone());
        Ok(Page {
            view,
            url,
            scriptlets,
        })
    }

    fn layout(&self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // janela minimizada: esconder tudo economiza processador e memória
            let _ = self.ui.set_visible(false);
            for page in self.pages.values() {
                let _ = page.view.set_visible(false);
            }
            return;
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
                Effect::FocusFind => {
                    self.focus_find = true;
                    self.redraw = true;
                }
                Effect::SetZoom { id, percent } => {
                    if let Some(page) = self.pages.get(&id) {
                        let _ = page.view.zoom(f64::from(percent) / 100.0);
                    }
                }
                Effect::Show(_) => {
                    let shown = self.browser.visible_tabs();
                    for (other, page) in &self.pages {
                        let _ = page.view.set_memory_usage_level(if shown.contains(other) {
                            MemoryUsageLevel::Normal
                        } else {
                            MemoryUsageLevel::Low
                        });
                    }
                }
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
                Effect::UiScript(script) => {
                    let _ = self.ui.evaluate_script(&script);
                }
                Effect::RefreshScriptlets => {
                    let script = self.browser.shield.borrow().scriptlet_script();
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
                Effect::Layout => self.layout(),
                Effect::Render => self.redraw = true,
                Effect::Quit => self.quit = true,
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
            UserEvent::ImportFiles(kind, files) => self.browser.import_files(&kind, &files),
            UserEvent::Lists {
                engine,
                downloaded,
                failed,
                manual,
            } => {
                let rules = match &engine {
                    Some(engine) => engine.rule_count(),
                    None => self.browser.shield.borrow().engine.rule_count(),
                };
                if let Some(engine) = engine {
                    self.browser.shield.borrow_mut().engine = *engine;
                }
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
        self.apply(effects);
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

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let mut app = match App::new(&event_loop) {
        Ok(app) => app,
        Err(error) => {
            error_box(&format!(
                "Não consegui iniciar. Confira se o \"Microsoft Edge WebView2 Runtime\" está instalado.\n\n{error}"
            ));
            return;
        }
    };

    let address = std::env::args().nth(1);
    let effects = app.browser.start(address.as_deref(), 0);
    app.apply(effects);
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
            app.operations.borrow_mut().clear();
            app.finders.borrow_mut().clear();
            app.pages.clear();
            *control_flow = ControlFlow::Exit;
        }
    });
}
