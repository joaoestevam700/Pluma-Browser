//! Chamadas diretas ao WebView2, para o que a biblioteca `wry` não oferece:
//! bloquear pedidos de rede, atalhos de teclado, histórico e tela cheia de vídeo.

use std::cell::RefCell;
use std::rc::Rc;

use pluma_core::adblock;
use pluma_core::browser::Id;
use pluma_core::shield::Shield;
use pluma_core::shortcuts;
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    HistoryChangedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, Result, BOOL, PWSTR};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use wry::{WebView, WebViewExtWindows};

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

/// Liga o salvamento de senhas e o preenchimento de formulários.
pub fn enable_autofill(view: &WebView) -> Result<()> {
    unsafe {
        let settings = view.webview().Settings()?.cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(true)?;
        settings.SetIsGeneralAutofillEnabled(true)
    }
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
