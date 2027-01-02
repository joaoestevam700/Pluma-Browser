//! Chamadas diretas ao WebView2, para o que a biblioteca `wry` não oferece:
//! bloquear pedidos de rede, atalhos de teclado, histórico e tela cheia de vídeo.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pluma_core::adblock;
use pluma_core::browser::Id;
use pluma_core::downloads::{dialog_filter, file_name, folder, free_path, DownloadState};
use pluma_core::extensions;
use pluma_core::mobile;
use pluma_core::shield::Shield;
use pluma_core::shortcuts;
use pluma_core::translate;
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, BrowserExtensionEnableCompletedHandler,
    BrowserExtensionRemoveCompletedHandler, ProfileAddBrowserExtensionCompletedHandler,
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, BytesReceivedChangedEventHandler,
    CallDevToolsProtocolMethodCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
    CustomItemSelectedEventHandler, DownloadStartingEventHandler,
    FindActiveMatchIndexChangedEventHandler, FocusChangedEventHandler, FindMatchCountChangedEventHandler,
    FindStartCompletedHandler, HistoryChangedEventHandler, NavigationCompletedEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler,
    StateChangedEventHandler,
    WebResourceRequestedEventHandler, ZoomFactorChangedEventHandler,
};
use windows::core::{w, Interface, Result, BOOL, HSTRING, PWSTR};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use wry::{WebView, WebViewExtWindows};

use crate::dialogs;
use crate::window::UserEvent;

fn kind_of(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> u16 {
    match context {
        // a página principal é tratada à parte; aqui "documento" é um quadro (iframe)
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => adblock::SUBDOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => adblock::STYLESHEET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => adblock::IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => adblock::MEDIA,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => adblock::FONT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => adblock::SCRIPT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => adblock::XHR,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => adblock::WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => adblock::PING,
        _ => adblock::OTHER,
    }
}

fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// Verifica cada pedido de rede da página e responde "403" para os anúncios.
pub fn attach_blocker(
    view: &WebView,
    id: Id,
    page: Rc<RefCell<String>>,
    shield: Rc<RefCell<Shield>>,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<()> {
    let core = view.webview();
    let environment = view.environment();
    unsafe {
        // A versão nova do filtro também enxerga quadros e "service workers".
        match core.cast::<ICoreWebView2_22>() {
            Ok(newer) => newer.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?,
            Err(_) => core
                .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let request = args.Request()?;
            let mut uri = PWSTR::null();
            request.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            args.ResourceContext(&mut context)?;

            let (Ok(page), Ok(shield)) = (page.try_borrow(), shield.try_borrow()) else {
                return Ok(());
            };
            // Nunca bloqueia o endereço que o próprio usuário está abrindo.
            if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                && without_fragment(&uri) == without_fragment(&page)
            {
                return Ok(());
            }
            if shield.blocks(&page, &uri, kind_of(context)) {
                let response = environment.CreateWebResourceResponse(
                    None::<&IStream>,
                    403,
                    w!("Blocked"),
                    w!(""),
                )?;
                args.SetResponse(&response)?;
                let _ = proxy.send_event(UserEvent::Blocked(id));
            }
            Ok(())
        }));
        let mut token = 0i64;
        core.add_WebResourceRequested(&handler, &mut token)
    }
}

/// Endereço, botões voltar/avançar e vídeo em tela cheia.
pub fn attach_page_events(
    view: &WebView,
    id: Id,
    page: Rc<RefCell<String>>,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<()> {
    let core = view.webview();
    let fullscreen_proxy = proxy.clone();
    unsafe {
        let history = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
            let Some(core) = sender else { return Ok(()) };
            let mut uri = PWSTR::null();
            core.Source(&mut uri)?;
            let uri = take_pwstr(uri);
            let (mut back, mut forward) = (BOOL::default(), BOOL::default());
            core.CanGoBack(&mut back)?;
            core.CanGoForward(&mut forward)?;
            if pluma_core::browser::is_web(&uri) {
                if let Ok(mut page) = page.try_borrow_mut() {
                    page.clone_from(&uri);
                }
            }
            let _ = proxy.send_event(UserEvent::History(
                id,
                uri,
                back.as_bool(),
                forward.as_bool(),
            ));
            Ok(())
        }));
        let mut token = 0i64;
        core.add_HistoryChanged(&history, &mut token)?;

        let fullscreen =
            ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                let Some(core) = sender else { return Ok(()) };
                let mut on = BOOL::default();
                core.ContainsFullScreenElement(&mut on)?;
                let _ = fullscreen_proxy.send_event(UserEvent::VideoFullscreen(id, on.as_bool()));
                Ok(())
            }));
        core.add_ContainsFullScreenElementChanged(&fullscreen, &mut token)
    }
}

/// Atalhos do navegador, capturados antes de a página receber a tecla.
pub fn attach_shortcuts(view: &WebView, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    let controller = view.controller();
    unsafe {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                return Ok(());
            }
            let mut key = 0u32;
            args.VirtualKey(&mut key)?;
            let down = |k: VIRTUAL_KEY| GetKeyState(i32::from(k.0)) < 0;
            if let Some(command) =
                shortcuts::command(key, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU))
            {
                args.SetHandled(true)?;
                let _ = proxy.send_event(UserEvent::Command(command.to_string()));
            }
            Ok(())
        }));
        let mut token = 0i64;
        controller.add_AcceleratorKeyPressed(&handler, &mut token)
    }
}

/// Downloads em andamento, para pausar, continuar e cancelar. Cada um guarda a aba de origem.
/// Fica só no fio da janela (nunca é enviado entre fios), como as outras partilhas com `Rc`.
pub type Operations = Rc<RefCell<HashMap<u32, (Id, ICoreWebView2DownloadOperation)>>>;

/// O que a janela "Salvar como" precisa saber. Fica só no fio da janela, como `Operations`.
#[derive(Clone)]
pub struct Ask {
    /// A configuração "perguntar onde salvar cada download".
    pub enabled: Rc<Cell<bool>>,
    /// Há uma janela "Salvar como" aberta agora (outro download começou enquanto isso).
    pub open: Rc<Cell<bool>>,
    /// Última pasta escolhida pelo usuário, para a próxima janela abrir nela.
    pub folder: Rc<RefCell<String>>,
    /// A janela principal, dona da janela "Salvar como".
    pub owner: isize,
}

/// Assume os downloads da página: escolhe um nome livre, avisa o núcleo e acompanha o
/// progresso. Com `SetHandled`, a janelinha padrão do WebView2 não aparece; o painel
/// Downloads do Pluma faz esse papel. O arquivo vai para a pasta que o próprio WebView2
/// propõe (Downloads do usuário), ou, com `ask` ligado, para onde o usuário escolher.
pub fn attach_downloads(
    view: &WebView,
    id: Id,
    page: Rc<RefCell<String>>,
    counter: Rc<Cell<u32>>,
    operations: Operations,
    ask: Ask,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<()> {
    let core = view.webview().cast::<ICoreWebView2_4>()?;
    unsafe {
        let handler = DownloadStartingEventHandler::create(Box::new(move |sender, args| {
            let Some(args) = args else { return Ok(()) };
            let operation = args.DownloadOperation()?;

            let mut uri = PWSTR::null();
            operation.Uri(&mut uri)?;
            let uri = take_pwstr(uri);

            let mut proposed = PWSTR::null();
            args.ResultFilePath(&mut proposed)?;
            let proposed = take_pwstr(proposed);
            let mut path = free_path(&proposed, |p| std::path::Path::new(p).exists());

            // Perguntar onde salvar. Uma só janela por vez: se outro download começar com ela
            // aberta, ele segue para a pasta padrão em vez de empilhar janelas.
            if ask.enabled.get() && !ask.open.get() && !path.is_empty() {
                let start = match ask.folder.borrow().as_str() {
                    "" => folder(&path).to_string(),
                    last => last.to_string(),
                };
                let (filter, extension) = dialog_filter(file_name(&path));
                ask.open.set(true);
                let picked =
                    dialogs::save_file(ask.owner, &start, file_name(&path), &filter, &extension);
                ask.open.set(false);
                match picked {
                    Some(picked) => {
                        *ask.folder.borrow_mut() = folder(&picked).to_string();
                        path = picked;
                    }
                    None => {
                        let _ = args.SetCancel(true);
                        let _ = proxy.send_event(UserEvent::DownloadDeclined(id));
                        return Ok(());
                    }
                }
            }
            if !path.is_empty() {
                let _ = args.SetResultFilePath(&HSTRING::from(path.as_str()));
            }
            let _ = args.SetHandled(true);

            // Um link que vira download não troca a página. O bloqueador compara os pedidos
            // com o endereço da página, então ele volta a ser o endereço que está de fato aberto.
            if let Some(core) = sender {
                let mut source = PWSTR::null();
                if core.Source(&mut source).is_ok() {
                    let source = take_pwstr(source);
                    if pluma_core::browser::is_web(&source) {
                        if let Ok(mut page) = page.try_borrow_mut() {
                            page.clone_from(&source);
                        }
                    }
                }
            }

            let mut total = 0i64;
            operation.TotalBytesToReceive(&mut total)?;
            let download = counter.get() + 1;
            counter.set(download);
            operations
                .borrow_mut()
                .insert(download, (id, operation.clone()));
            let _ = proxy.send_event(UserEvent::DownloadStarted(
                id,
                download,
                uri,
                path,
                total.max(0) as u64,
            ));

            // Progresso: no máximo 4 avisos por segundo.
            let progress_proxy = proxy.clone();
            let mut last: Option<Instant> = None;
            let progress = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let now = Instant::now();
                if last.is_some_and(|t| now.duration_since(t) < Duration::from_millis(250)) {
                    return Ok(());
                }
                last = Some(now);
                let (mut received, mut total) = (0i64, 0i64);
                op.BytesReceived(&mut received)?;
                op.TotalBytesToReceive(&mut total)?;
                let _ = progress_proxy.send_event(UserEvent::DownloadProgress(
                    download,
                    received.max(0) as u64,
                    total.max(0) as u64,
                ));
                Ok(())
            }));
            let mut token = 0i64;
            operation.add_BytesReceivedChanged(&progress, &mut token)?;

            // Pausa, cancelamento e conclusão chegam como mudança de estado.
            let state_proxy = proxy.clone();
            let changed = StateChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                op.State(&mut state)?;
                let mut note = "";
                let mapped = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    // o último pedaço pode não ter gerado aviso de progresso
                    let (mut received, mut total) = (0i64, 0i64);
                    op.BytesReceived(&mut received)?;
                    op.TotalBytesToReceive(&mut total)?;
                    let _ = state_proxy.send_event(UserEvent::DownloadProgress(
                        download,
                        received.max(0) as u64,
                        total.max(0) as u64,
                    ));
                    DownloadState::Done
                } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                    op.InterruptReason(&mut reason)?;
                    if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                        DownloadState::Paused
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                        DownloadState::Cancelled
                    } else {
                        note = failure_note(reason);
                        DownloadState::Failed
                    }
                } else {
                    DownloadState::Active
                };
                let _ =
                    state_proxy.send_event(UserEvent::DownloadChanged(download, mapped, note));
                Ok(())
            }));
            operation.add_StateChanged(&changed, &mut token)
        }));
        let mut token = 0i64;
        core.add_DownloadStarting(&handler, &mut token)
    }
}

/// O motivo de um download interrompido, em palavras que o usuário entende.
fn failure_note(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> &'static str {
    match reason {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => {
            "sem permissão para gravar na pasta"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "sem espaço no disco",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG => {
            "nome do arquivo longo demais"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE => {
            "arquivo grande demais para o disco"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => {
            "bloqueado pela segurança do Windows"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN => "falha de conexão",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED => {
            "o site não autorizou o download"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM => {
            "o servidor respondeu com erro"
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN => "o navegador foi fechado",
        _ => "",
    }
}

fn find_operation(operations: &Operations, id: u32) -> Option<ICoreWebView2DownloadOperation> {
    operations.borrow().get(&id).map(|(_, op)| op.clone())
}

pub fn pause_download(operations: &Operations, id: u32) {
    if let Some(op) = find_operation(operations, id) {
        let _ = unsafe { op.Pause() };
    }
}

pub fn resume_download(operations: &Operations, id: u32) {
    if let Some(op) = find_operation(operations, id) {
        let _ = unsafe { op.Resume() };
    }
}

pub fn cancel_download(operations: &Operations, id: u32) {
    if let Some(op) = find_operation(operations, id) {
        let _ = unsafe { op.Cancel() };
    }
}

/// O download terminou (ou foi cancelado): não precisa mais ser controlado.
pub fn forget_download(operations: &Operations, id: u32) {
    operations.borrow_mut().remove(&id);
}

/// A página foi destruída: os downloads dela também.
pub fn forget_tab_downloads(operations: &Operations, tab: Id) {
    operations.borrow_mut().retain(|_, (owner, _)| *owner != tab);
}

/// A busca nativa do WebView2 de cada página. Só existe em versões do WebView2 de 2024 em diante;
/// sem ela, a janela usa um recurso mais simples (veja `window.rs`).
pub type Finders = Rc<RefCell<HashMap<Id, ICoreWebView2Find>>>;

/// Lê a posição e o total de resultados e avisa a janela.
fn report_find(id: Id, find: &ICoreWebView2Find, proxy: &EventLoopProxy<UserEvent>) -> Result<()> {
    let (mut index, mut count) = (0i32, 0i32);
    unsafe {
        find.ActiveMatchIndex(&mut index)?;
        find.MatchCount(&mut count)?;
    }
    let _ = proxy.send_event(UserEvent::FindResult(id, index, count));
    Ok(())
}

/// Liga a busca na página. Falha (sem problema) se o WebView2 instalado for antigo.
pub fn attach_find(
    view: &WebView,
    id: Id,
    finders: Finders,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<()> {
    let find = unsafe { view.webview().cast::<ICoreWebView2_28>()?.Find()? };
    let count_proxy = proxy.clone();
    let index_proxy = proxy;
    unsafe {
        let count = FindMatchCountChangedEventHandler::create(Box::new(move |find, _| {
            match find {
                Some(find) => report_find(id, &find, &count_proxy),
                None => Ok(()),
            }
        }));
        let index = FindActiveMatchIndexChangedEventHandler::create(Box::new(move |find, _| {
            match find {
                Some(find) => report_find(id, &find, &index_proxy),
                None => Ok(()),
            }
        }));
        let mut token = 0i64;
        find.add_MatchCountChanged(&count, &mut token)?;
        find.add_ActiveMatchIndexChanged(&index, &mut token)?;
    }
    finders.borrow_mut().insert(id, find);
    Ok(())
}

/// Começa (ou refaz) a busca. `false` quando esta página não tem a busca nativa.
pub fn start_find(
    view: &WebView,
    finders: &Finders,
    id: Id,
    text: &str,
    case_sensitive: bool,
    proxy: &EventLoopProxy<UserEvent>,
) -> bool {
    let Some(find) = finders.borrow().get(&id).cloned() else {
        return false;
    };
    let started = || -> Result<()> {
        unsafe {
            let options = view
                .environment()
                .cast::<ICoreWebView2Environment15>()?
                .CreateFindOptions()?;
            options.SetFindTerm(&HSTRING::from(text))?;
            options.SetIsCaseSensitive(case_sensitive)?;
            options.SetShouldHighlightAllMatches(true)?;
            options.SetShouldMatchWord(false)?;
            // a barra de busca é a do Pluma, não a do WebView2
            options.SetSuppressDefaultFindDialog(true)?;
            let (done, done_find) = (proxy.clone(), find.clone());
            let completed = FindStartCompletedHandler::create(Box::new(move |_| {
                // sem aviso de mudança quando a contagem continua zero: pergunta no fim
                report_find(id, &done_find, &done)
            }));
            find.Start(&options, &completed)
        }
    };
    // Se a busca nativa falhar, a janela tenta o recurso simples.
    started().is_ok()
}

pub fn step_find(finders: &Finders, id: Id, forward: bool) -> bool {
    let Some(find) = finders.borrow().get(&id).cloned() else {
        return false;
    };
    unsafe {
        if forward {
            find.FindNext().is_ok()
        } else {
            find.FindPrevious().is_ok()
        }
    }
}

pub fn stop_find(finders: &Finders, id: Id) {
    if let Some(find) = finders.borrow().get(&id).cloned() {
        let _ = unsafe { find.Stop() };
    }
}

pub fn forget_find(finders: &Finders, id: Id) {
    finders.borrow_mut().remove(&id);
}

/// Avisa o núcleo quando o zoom da página muda (Ctrl + roda do mouse, por exemplo).
pub fn attach_zoom(view: &WebView, id: Id, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    let controller = view.controller();
    unsafe {
        let handler = ZoomFactorChangedEventHandler::create(Box::new(move |controller, _| {
            let Some(controller) = controller else {
                return Ok(());
            };
            let mut factor = 0f64;
            controller.ZoomFactor(&mut factor)?;
            let percent = (factor * 100.0).round().max(0.0) as u32;
            let _ = proxy.send_event(UserEvent::Zoom(id, percent));
            Ok(())
        }));
        let mut token = 0i64;
        controller.add_ZoomFactorChanged(&handler, &mut token)
    }
}

/// Avisa o núcleo quando o usuário clica na página (ela ganha o foco do teclado). Na tela
/// dividida, é assim que se sabe qual das duas páginas a barra de endereço deve controlar.
pub fn attach_focus(view: &WebView, id: Id, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    let controller = view.controller();
    unsafe {
        let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
            let _ = proxy.send_event(UserEvent::PageFocused(id));
            Ok(())
        }));
        let mut token = 0i64;
        controller.add_GotFocus(&handler, &mut token)
    }
}

/// Um item de comando do botão direito: ao escolher, o `command` vai para o navegador.
fn menu_command_item(
    environment: &ICoreWebView2Environment9,
    label: &str,
    command: String,
    proxy: &EventLoopProxy<UserEvent>,
) -> Result<ICoreWebView2ContextMenuItem> {
    unsafe {
        let item = environment.CreateContextMenuItem(
            &HSTRING::from(label),
            None::<&IStream>,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
        )?;
        let proxy = proxy.clone();
        let handler = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
            let _ = proxy.send_event(UserEvent::Command(command.clone()));
            Ok(())
        }));
        let mut token = 0i64;
        item.add_CustomItemSelected(&handler, &mut token)?;
        Ok(item)
    }
}

/// Item sem comando: separador ou submenu.
fn menu_plain_item(
    environment: &ICoreWebView2Environment9,
    label: &str,
    kind: COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND,
) -> Result<ICoreWebView2ContextMenuItem> {
    unsafe { environment.CreateContextMenuItem(&HSTRING::from(label), None::<&IStream>, kind) }
}

/// Acrescenta itens ao botão direito das páginas (o resto do menu é o do próprio WebView2):
/// "Traduzir esta página" (e "Mostrar o original"), "Pesquisar" o texto escolhido, "Modo leitura"
/// e "Imagem sobre imagem" em cima de um vídeo. Em caixas de texto o menu fica como está. Os
/// itens só mandam comandos fixos ao navegador (o texto escolhido segue como dado para a busca).
/// `language` é o código do idioma da tradução, lido a cada vez que o menu abre.
pub fn attach_context_menu(
    view: &WebView,
    language: Rc<RefCell<String>>,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<()> {
    let core = view.webview().cast::<ICoreWebView2_11>()?;
    let environment = view.environment().cast::<ICoreWebView2Environment9>()?;
    unsafe {
        let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let target = args.ContextMenuTarget()?;
            let mut editable = BOOL::default();
            target.IsEditable(&mut editable)?;
            if editable.as_bool() {
                return Ok(());
            }
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
            target.Kind(&mut kind)?;
            let mut page = PWSTR::null();
            target.PageUri(&mut page)?;
            let page = take_pwstr(page);
            let mut has_selection = BOOL::default();
            target.HasSelection(&mut has_selection)?;
            let mut selection = String::new();
            if has_selection.as_bool() {
                let mut text = PWSTR::null();
                target.SelectionText(&mut text)?;
                selection = take_pwstr(text);
            }

            let mut added: Vec<ICoreWebView2ContextMenuItem> = Vec::new();
            let selected: String = selection.split_whitespace().collect::<Vec<_>>().join(" ");
            if !selected.is_empty() {
                let short: String = selected.chars().take(28).collect();
                let label = if selected.chars().count() > 28 {
                    format!("Pesquisar \u{201c}{short}\u{2026}\u{201d}")
                } else {
                    format!("Pesquisar \u{201c}{short}\u{201d}")
                };
                added.push(menu_command_item(
                    &environment,
                    &label,
                    format!("search-selection\t{selected}"),
                    &proxy,
                )?);
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO {
                added.push(menu_command_item(
                    &environment,
                    "Imagem sobre imagem",
                    "pip".to_string(),
                    &proxy,
                )?);
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE
                || kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT
            {
                let code = language.borrow().clone();
                let translated = translate::is_translated(&page);
                let source = translate::original_url(&page).unwrap_or_else(|| page.clone());
                if translate::translated_url(&source, &code).is_some() {
                    if translated {
                        added.push(menu_command_item(
                            &environment,
                            "Mostrar o original",
                            "translate-undo".to_string(),
                            &proxy,
                        )?);
                    }
                    added.push(menu_command_item(
                        &environment,
                        &format!("Traduzir para {}", translate::language_name(&code)),
                        format!("translate\t{code}"),
                        &proxy,
                    )?);
                    let more = menu_plain_item(
                        &environment,
                        "Traduzir para outro idioma",
                        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
                    )?;
                    let children = more.Children()?;
                    for (index, (other, name)) in translate::LANGUAGES.iter().enumerate() {
                        let child = menu_command_item(
                            &environment,
                            name,
                            format!("translate\t{other}"),
                            &proxy,
                        )?;
                        children.InsertValueAtIndex(index as u32, &child)?;
                    }
                    added.push(more);
                }
                if page.starts_with("http://") || page.starts_with("https://") {
                    added.push(menu_command_item(
                        &environment,
                        "Modo leitura",
                        "reader".to_string(),
                        &proxy,
                    )?);
                }
            }
            if added.is_empty() {
                return Ok(());
            }
            added.push(menu_plain_item(
                &environment,
                "",
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            )?);
            let items = args.MenuItems()?;
            for (index, item) in added.iter().enumerate() {
                items.InsertValueAtIndex(index as u32, item)?;
            }
            Ok(())
        }));
        let mut token = 0i64;
        core.add_ContextMenuRequested(&handler, &mut token)
    }
}

/// Recusa sozinho os pedidos de notificação dos sites enquanto `block_notifications` estiver
/// ligado. Os outros pedidos (câmera, microfone, localização...) seguem com a pergunta normal
/// do WebView2. A chave é lida a cada pedido, então ligar e desligar vale na hora.
pub fn attach_permissions(view: &WebView, block_notifications: Rc<Cell<bool>>) -> Result<()> {
    let core = view.webview();
    unsafe {
        let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut kind)?;
            if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS && block_notifications.get() {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            Ok(())
        }));
        let mut token = 0i64;
        core.add_PermissionRequested(&handler, &mut token)
    }
}

/// Abre as ferramentas do desenvolvedor do Edge para esta página: inspecionar elementos, console,
/// rede e, lá dentro, a barra de aparelhos (Ctrl+Shift+M) que simula celular e tablet.
pub fn open_devtools(view: &WebView) {
    unsafe {
        let _ = view.webview().OpenDevToolsWindow();
    }
}

/// Liga o salvamento de senhas e o preenchimento de formulários.
pub fn enable_autofill(view: &WebView) -> Result<()> {
    unsafe {
        let settings = view.webview().Settings()?.cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(true)?;
        settings.SetIsGeneralAutofillEnabled(true)
    }
}

/// Avisa o núcleo quando a página principal termina de carregar ou falha (menos quando o
/// próprio usuário cancelou ou trocou de endereço no meio do caminho).
pub fn attach_navigation_done(view: &WebView, id: Id, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    let core = view.webview();
    unsafe {
        let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut success = BOOL::default();
            args.IsSuccess(&mut success)?;
            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            args.WebErrorStatus(&mut status)?;
            if success.as_bool() || status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                let _ = proxy.send_event(UserEvent::NavDone(id, success.as_bool()));
            }
            Ok(())
        }));
        let mut token = 0i64;
        core.add_NavigationCompleted(&handler, &mut token)
    }
}

/// Anota, a cada pedido de janela nova, se veio de um clique do usuário. O `wry` só decide o que
/// fazer com o pedido um instante depois (já no laço de mensagens da janela), quando esta
/// anotação já foi feita. Se o WebView2 não souber dizer, a janela é tratada como pedida pelo
/// usuário (nunca bloqueia por engano).
pub fn attach_user_initiated(view: &WebView, initiated: Rc<Cell<bool>>) -> Result<()> {
    let core = view.webview();
    unsafe {
        let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut user: BOOL = true.into();
            if args.IsUserInitiated(&mut user).is_err() {
                user = true.into();
            }
            initiated.set(user.as_bool());
            Ok(())
        }));
        let mut token = 0i64;
        core.add_NewWindowRequested(&handler, &mut token)
    }
}

/// Faz um clique de verdade (botão esquerdo) no ponto `(x, y)` da página, pelo protocolo de
/// depuração do Chromium. Para o Chromium é um clique do usuário, que é o que ele exige para
/// deixar um vídeo flutuar. `done(false)` se algum passo do clique falhar.
pub fn click_page(view: &WebView, x: f64, y: f64, done: Rc<dyn Fn(bool)>) -> Result<()> {
    let at = |kind: &str, buttons: u8| {
        let pressed = if kind == "mouseMoved" {
            String::new()
        } else {
            ",\"button\":\"left\",\"clickCount\":1".to_string()
        };
        format!(
            "{{\"type\":\"{kind}\",\"x\":{x:.1},\"y\":{y:.1},\"buttons\":{buttons},\"pointerType\":\"mouse\"{pressed}}}"
        )
    };
    let steps: VecDeque<String> = [
        at("mouseMoved", 0),
        at("mousePressed", 1),
        at("mouseReleased", 0),
    ]
    .into();
    send_mouse_steps(view.webview(), steps, done)
}

/// Manda os eventos do mouse um depois do outro (cada um só sai quando o anterior terminou).
fn send_mouse_steps(
    core: ICoreWebView2,
    mut steps: VecDeque<String>,
    done: Rc<dyn Fn(bool)>,
) -> Result<()> {
    let Some(params) = steps.pop_front() else {
        done(true);
        return Ok(());
    };
    let (next_core, next_done) = (core.clone(), Rc::clone(&done));
    unsafe {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
            if result.is_err() {
                next_done(false);
            } else if send_mouse_steps(next_core, steps, Rc::clone(&next_done)).is_err() {
                next_done(false);
            }
            Ok(())
        }));
        core.CallDevToolsProtocolMethod(w!("Input.dispatchMouseEvent"), &HSTRING::from(params), &handler)
    }
}

/// Manda pedidos ao protocolo de depuração do Chromium um depois do outro (cada um só sai quando o
/// anterior terminou). `done(false)` se algum falhar; `done(true)` depois do último.
fn send_protocol_steps(
    core: ICoreWebView2,
    mut steps: VecDeque<(&'static str, String)>,
    done: Rc<dyn Fn(bool)>,
) -> Result<()> {
    let Some((method, params)) = steps.pop_front() else {
        done(true);
        return Ok(());
    };
    let (next_core, next_done) = (core.clone(), Rc::clone(&done));
    unsafe {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
            if result.is_err() {
                next_done(false);
            } else if send_protocol_steps(next_core, steps, Rc::clone(&next_done)).is_err() {
                next_done(false);
            }
            Ok(())
        }));
        core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &handler)
    }
}

/// "Página para celular": liga ou desliga, nesta página, o modo de celular do motor, a tela de toque
/// e a identificação de celular (os pedidos estão em `pluma_core::mobile`). `done(true)` quando os
/// três terminaram; só então a página recarrega, para o site já ver a identificação nova.
pub fn set_mobile(view: &WebView, on: bool, done: Rc<dyn Fn(bool)>) -> Result<()> {
    let core = view.webview();
    // a identificação normal do motor, de onde sai a versão do Chrome
    let mut agent = String::new();
    unsafe {
        if let Ok(settings) = core.Settings().and_then(|s| s.cast::<ICoreWebView2Settings2>()) {
            let mut text = PWSTR::null();
            if settings.UserAgent(&mut text).is_ok() {
                agent = take_pwstr(text);
            }
        }
    }
    let steps: VecDeque<(&'static str, String)> = mobile::calls(on, &agent).into();
    send_protocol_steps(core, steps, done)
}

/// As extensões que o WebView2 já aceitou nesta abertura, pela pasta delas. Servem para ligar,
/// desligar, remover e descobrir o número da extensão (que muda a página de opções).
pub type Installed = Rc<RefCell<HashMap<String, ICoreWebView2BrowserExtension>>>;

fn profile_of(view: &WebView) -> Result<ICoreWebView2Profile7> {
    unsafe {
        view.webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile7>()
    }
}

/// Põe a extensão da pasta no perfil do WebView2 (a pasta precisa ser uma extensão
/// descompactada) e já aplica se ela está ligada ou desligada. Só funciona se o ambiente foi
/// criado com as extensões ligadas; senão o Windows recusa e a extensão simplesmente não age.
pub fn add_extension(
    view: &WebView,
    installed: &Installed,
    dir: &str,
    path: &Path,
    on: bool,
) -> Result<()> {
    let profile = profile_of(view)?;
    let installed = Rc::clone(installed);
    let dir = dir.to_string();
    let path = HSTRING::from(path);
    unsafe {
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
            move |result, extension| {
                if result.is_ok() {
                    if let Some(extension) = extension {
                        let done = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                        let _ = extension.Enable(on, &done);
                        installed.borrow_mut().insert(dir, extension);
                    }
                }
                Ok(())
            },
        ));
        profile.AddBrowserExtension(&path, &handler)
    }
}

/// Liga ou desliga uma extensão que já foi aceita.
pub fn enable_extension(installed: &Installed, dir: &str, on: bool) {
    let Some(extension) = installed.borrow().get(dir).cloned() else {
        return;
    };
    unsafe {
        let done = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
        let _ = extension.Enable(on, &done);
    }
}

/// Tira a extensão do perfil do WebView2.
pub fn remove_extension(installed: &Installed, dir: &str) {
    let Some(extension) = installed.borrow_mut().remove(dir) else {
        return;
    };
    unsafe {
        let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
        let _ = extension.Remove(&done);
    }
}

/// Endereço de uma página de dentro da extensão (opções ou janelinha), se o WebView2 já a
/// aceitou e o número que ele deu serve.
pub fn extension_page(installed: &Installed, dir: &str, page: &str) -> Option<String> {
    let extension = installed.borrow().get(dir).cloned()?;
    let mut id = PWSTR::null();
    unsafe { extension.Id(&mut id).ok()? };
    extensions::page_url(&take_pwstr(id), page)
}

/// Troca o script dos "remendos" (anúncios de vídeo, avisos de anti-bloqueador), que o WebView2
/// roda no começo de todo documento e quadro da página. `id` guarda o número do script
/// registrado antes, para ele ser removido primeiro; `None` deixa a página sem o script.
pub fn set_scriptlets(
    view: &WebView,
    script: Option<&str>,
    id: &mut String,
) -> webview2_com::Result<()> {
    let core = view.webview();
    if !id.is_empty() {
        // se falhar, não há o que fazer: o número antigo não vale mais de qualquer forma
        let _ = unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id.as_str())) };
        id.clear();
    }
    let Some(script) = script else {
        return Ok(());
    };
    let js = HSTRING::from(script);
    let created = Rc::new(RefCell::new(String::new()));
    let slot = Rc::clone(&created);
    AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            core.AddScriptToExecuteOnDocumentCreated(&js, &handler)
                .map_err(Into::into)
        }),
        Box::new(move |error, new_id| {
            *slot.borrow_mut() = new_id;
            error
        }),
    )?;
    *id = created.take();
    Ok(())
}

pub fn is_playing_audio(view: &WebView) -> bool {
    let mut playing = BOOL::default();
    let result = view
        .webview()
        .cast::<ICoreWebView2_8>()
        .and_then(|core| unsafe { core.IsDocumentPlayingAudio(&mut playing) });
    result.is_ok() && playing.as_bool()
}

/// Mantém menus e balões da página no lugar certo quando a janela se move.
pub fn window_moved(view: &WebView) {
    unsafe {
        let _ = view.controller().NotifyParentWindowPositionChanged();
    }
}
