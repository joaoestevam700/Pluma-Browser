//! O comportamento do navegador (abas, comandos, painéis), sem nada de janela.
//!
//! Quem usa este módulo manda comandos e eventos e recebe uma lista de "efeitos" para
//! executar: criar uma página, carregar um endereço, redesenhar a barra, etc.

use std::cell::RefCell;
use std::rc::Rc;

use crate::shield::Shield;
use crate::store::{Entry, Store};
use crate::text::{html, json};
use crate::url;

pub type Id = u32;

/// Altura da barra (abas + endereço), em pixels lógicos.
pub const TOOLBAR_HEIGHT: f64 = 84.0;

const NEW_TAB_TITLE: &str = "Nova aba";
const PRIVATE_TAB_TITLE: &str = "Aba anônima";

#[derive(Debug)]
pub struct Tab {
    pub id: Id,
    /// Vazio na página "Nova aba".
    pub url: String,
    pub title: String,
    pub private: bool,
    pub loading: bool,
    pub blocked: u32,
    pub can_back: bool,
    pub can_forward: bool,
    /// `false` quando a aba está dormindo (sem página na memória).
    pub awake: bool,
    pub idle_since: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Closed,
    History,
    Bookmarks,
    Settings,
}

impl Panel {
    fn name(self) -> &'static str {
        match self {
            Panel::Closed => "",
            Panel::History => "history",
            Panel::Bookmarks => "bookmarks",
            Panel::Settings => "settings",
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Create { id: Id, private: bool },
    /// URL vazia = página "Nova aba".
    Load { id: Id, url: String },
    Destroy(Id),
    Show(Id),
    Back(Id),
    Forward(Id),
    Reload(Id),
    FocusAddress,
    FocusPage(Id),
    /// Script para rodar na barra.
    UiScript(String),
    /// Esconder anúncios na página.
    Cosmetic(Id),
    Layout,
    Render,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Browser {
    pub tabs: Vec<Tab>,
    pub active: Id,
    next_id: Id,
    closed: Vec<Entry>,
    pub panel: Panel,
    pub video_fullscreen: bool,
    pub window_fullscreen: bool,
    pub store: Store,
    pub shield: Rc<RefCell<Shield>>,
}

/// Endereços que aparecem na barra. `about:`, `data:`, `mailto:` e afins não mudam a aba.
pub fn is_web(url: &str) -> bool {
    ["http://", "https://", "file:"]
        .iter()
        .any(|p| url.starts_with(p))
}

impl Browser {
    pub fn new(store: Store, shield: Shield) -> Browser {
        let mut shield = shield;
        shield.enabled = store.config.adblock;
        shield.allowed = store.config.allowed.clone();
        Browser {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            closed: Vec::new(),
            panel: Panel::Closed,
            video_fullscreen: false,
            window_fullscreen: false,
            store,
            shield: Rc::new(RefCell::new(shield)),
        }
    }

    pub fn tab(&self, id: Id) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    fn tab_mut(&mut self, id: Id) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn active_index(&self) -> usize {
        self.tabs.iter().position(|t| t.id == self.active).unwrap_or(0)
    }

    fn push_tab(&mut self, url: &str, title: &str, private: bool) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        let title = match title {
            "" if url.is_empty() && private => PRIVATE_TAB_TITLE.to_string(),
            "" if url.is_empty() => NEW_TAB_TITLE.to_string(),
            "" => url::host(url),
            t => t.to_string(),
        };
        self.tabs.push(Tab {
            id,
            url: url.to_string(),
            title,
            private,
            loading: false,
            blocked: 0,
            can_back: false,
            can_forward: false,
            awake: false,
            idle_since: 0,
        });
        id
    }

    /// Abre o navegador. Só a aba ativa é carregada; as outras restauradas ficam dormindo.
    pub fn start(&mut self, url: Option<&str>, now: u64) -> Vec<Effect> {
        let mut active = 0;
        if self.store.config.restore {
            let (entries, index) = self.store.load_session();
            for e in &entries {
                self.push_tab(&e.url, &e.title, false);
            }
            active = self.tabs.get(index).or(self.tabs.first()).map_or(0, |t| t.id);
        }
        match url {
            Some(u) => {
                let target = url::omnibox(u, &self.store.config.search);
                self.open_tab(&target, false, now)
            }
            None if active != 0 => self.activate(active, now),
            None => self.open_tab("", false, now),
        }
    }

    fn open_tab(&mut self, url: &str, private: bool, now: u64) -> Vec<Effect> {
        let id = self.push_tab(url, "", private);
        self.activate(id, now)
    }

    fn activate(&mut self, id: Id, now: u64) -> Vec<Effect> {
        if self.tab(id).is_none() {
            return Vec::new();
        }
        let previous = self.active;
        if let Some(t) = self.tab_mut(previous) {
            t.idle_since = now;
        }
        self.active = id;
        self.panel = Panel::Closed;
        self.video_fullscreen = false;
        let mut effects = Vec::new();
        if let Some(t) = self.tab_mut(id) {
            if !t.awake {
                t.awake = true;
                t.loading = !t.url.is_empty();
                effects.push(Effect::Create {
                    id,
                    private: t.private,
                });
                effects.push(Effect::Load {
                    id,
                    url: t.url.clone(),
                });
            }
        }
        effects.extend([Effect::Show(id), Effect::Layout, Effect::Render]);
        if self.tab(id).is_some_and(|t| t.url.is_empty()) {
            effects.push(Effect::FocusAddress);
        } else {
            effects.push(Effect::FocusPage(id));
        }
        effects
    }

    fn close(&mut self, id: Id, now: u64) -> Vec<Effect> {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return Vec::new();
        };
        let tab = self.tabs.remove(index);
        if !tab.private && !tab.url.is_empty() {
            self.closed.push(Entry {
                url: tab.url,
                title: tab.title,
            });
            if self.closed.len() > 20 {
                self.closed.remove(0);
            }
        }
        let mut effects = Vec::new();
        if tab.awake {
            effects.push(Effect::Destroy(id));
        }
        if self.tabs.is_empty() {
            effects.push(Effect::Quit);
        } else if self.active == id {
            let next = self.tabs[index.min(self.tabs.len() - 1)].id;
            effects.extend(self.activate(next, now));
        } else {
            effects.push(Effect::Render);
        }
        effects
    }

    fn navigate(&mut self, target: String) -> Vec<Effect> {
        if target.is_empty() {
            return Vec::new();
        }
        let id = self.active;
        self.panel = Panel::Closed;
        let Some(tab) = self.tab_mut(id) else {
            return Vec::new();
        };
        tab.title = url::host(&target);
        tab.url = target.clone();
        tab.loading = true;
        vec![
            Effect::Load { id, url: target },
            Effect::Layout,
            Effect::FocusPage(id),
            Effect::Render,
        ]
    }

    fn save_config(&mut self) {
        self.store.config_changed = true;
        let mut shield = self.shield.borrow_mut();
        shield.enabled = self.store.config.adblock;
        shield.allowed = self.store.config.allowed.clone();
    }

    fn reload_active(&self) -> Vec<Effect> {
        match self.tab(self.active) {
            Some(t) if !t.url.is_empty() => vec![Effect::Reload(t.id), Effect::Render],
            _ => vec![Effect::Render],
        }
    }

    fn suggestions(&self) -> String {
        let mut seen = std::collections::HashSet::new();
        let items: Vec<String> = self
            .store
            .bookmarks
            .iter()
            .chain(self.store.history.iter().rev())
            .filter(|e| seen.insert(e.url.as_str()))
            .take(150)
            .map(|e| entry_json(e))
            .collect();
        format!("Pluma.suggest([{}])", items.join(","))
    }

    /// Um comando vindo da barra ou de um atalho, no formato `nome<TAB>argumento`.
    pub fn command(&mut self, line: &str, now: u64) -> Vec<Effect> {
        let (name, arg) = line.split_once('\t').unwrap_or((line, ""));
        let id = self.active;
        match name {
            "ready" => vec![Effect::Render],
            "go" => {
                let target = url::omnibox(arg, &self.store.config.search);
                self.navigate(target)
            }
            "open" if arg.starts_with("http") || arg.starts_with("file:") => {
                self.navigate(arg.to_string())
            }
            "new" => {
                self.window_fullscreen = false;
                self.open_tab("", false, now)
            }
            "private" => self.open_tab("", true, now),
            "close" => self.close(arg.parse().unwrap_or(id), now),
            "reopen" => match self.closed.pop() {
                Some(e) => {
                    let id = self.push_tab(&e.url, &e.title, false);
                    self.activate(id, now)
                }
                None => Vec::new(),
            },
            "select" => arg.parse().map_or(Vec::new(), |i| self.activate(i, now)),
            "next" | "prev" | "nth" => {
                let len = self.tabs.len();
                if len == 0 {
                    return Vec::new();
                }
                let index = match name {
                    "next" => (self.active_index() + 1) % len,
                    "prev" => (self.active_index() + len - 1) % len,
                    _ => match arg.parse::<usize>() {
                        Ok(9) => len - 1,
                        Ok(n) if n >= 1 && n <= len => n - 1,
                        _ => return Vec::new(),
                    },
                };
                let target = self.tabs[index].id;
                self.activate(target, now)
            }
            "back" => vec![Effect::Back(id)],
            "forward" => vec![Effect::Forward(id)],
            "reload" => self.reload_active(),
            "home" => {
                let Some(tab) = self.tab_mut(id) else {
                    return Vec::new();
                };
                tab.url.clear();
                tab.title = NEW_TAB_TITLE.into();
                tab.blocked = 0;
                tab.loading = false;
                self.panel = Panel::Closed;
                vec![
                    Effect::Load {
                        id,
                        url: String::new(),
                    },
                    Effect::Layout,
                    Effect::Render,
                    Effect::FocusAddress,
                ]
            }
            "focus-address" => {
                self.window_fullscreen = false;
                self.panel = Panel::Closed;
                vec![Effect::Layout, Effect::Render, Effect::FocusAddress]
            }
            "suggest" => vec![Effect::UiScript(self.suggestions())],
            "bookmark" => {
                if let Some((url, title)) = self.tab(id).map(|t| (t.url.clone(), t.title.clone())) {
                    if !url.is_empty() {
                        self.store.toggle_bookmark(&url, &title);
                    }
                }
                vec![Effect::Render]
            }
            "remove-bookmark" => {
                if self.store.is_bookmarked(arg) {
                    self.store.toggle_bookmark(arg, "");
                }
                vec![Effect::Render]
            }
            "panel" => {
                let wanted = match arg {
                    "history" => Panel::History,
                    "bookmarks" => Panel::Bookmarks,
                    "settings" => Panel::Settings,
                    _ => Panel::Closed,
                };
                self.panel = if self.panel == wanted {
                    Panel::Closed
                } else {
                    wanted
                };
                let mut effects = vec![Effect::Layout, Effect::Render];
                if self.panel == Panel::Closed {
                    effects.push(Effect::FocusPage(id));
                }
                effects
            }
            "shield" => {
                let host = self.tab(id).map(|t| url::host(&t.url)).unwrap_or_default();
                if host.is_empty() || !self.store.config.adblock {
                    return Vec::new();
                }
                if !self.store.config.allowed.remove(&host) {
                    self.store.config.allowed.insert(host);
                }
                self.save_config();
                self.reload_active()
            }
            "adblock" => {
                self.store.config.adblock = !self.store.config.adblock;
                self.save_config();
                self.reload_active()
            }
            "search" if url::SEARCH_ENGINES.iter().any(|e| e.0 == arg) => {
                self.store.config.search = arg.to_string();
                self.save_config();
                vec![Effect::Render]
            }
            "restore" => {
                self.store.config.restore = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "sleep" => {
                if let Ok(minutes) = arg.parse() {
                    self.store.config.sleep_minutes = minutes;
                    self.save_config();
                }
                vec![Effect::Render]
            }
            "clear-history" => {
                self.store.history.clear();
                self.store.history_changed = true;
                self.closed.clear();
                vec![Effect::Render]
            }
            "fullscreen" => {
                self.window_fullscreen = !self.window_fullscreen;
                vec![Effect::Layout]
            }
            _ => Vec::new(),
        }
    }

    // ----- eventos vindos das páginas -----

    /// A página principal começou a ir para `url` (clique, redirecionamento, etc).
    pub fn navigating(&mut self, id: Id, url: &str) -> Vec<Effect> {
        match self.tab_mut(id) {
            Some(t) if is_web(url) => {
                if t.url != url {
                    t.title = url::host(url);
                    t.url = url.to_string();
                }
                t.loading = true;
                t.blocked = 0;
                vec![Effect::Render]
            }
            _ => Vec::new(),
        }
    }

    pub fn started(&mut self, id: Id) -> Vec<Effect> {
        vec![Effect::Cosmetic(id)]
    }

    pub fn loaded(&mut self, id: Id) -> Vec<Effect> {
        let Some(t) = self.tab_mut(id) else {
            return Vec::new();
        };
        t.loading = false;
        let (url, title, private) = (t.url.clone(), t.title.clone(), t.private);
        if !private && url.starts_with("http") {
            self.store.add_history(&url, &title);
        }
        vec![Effect::Cosmetic(id), Effect::Render]
    }

    pub fn title_changed(&mut self, id: Id, title: &str) -> Vec<Effect> {
        let Some(t) = self.tab_mut(id) else {
            return Vec::new();
        };
        if title.is_empty() || (t.url.is_empty() && t.private) {
            return Vec::new();
        }
        t.title = title.to_string();
        let url = t.url.clone();
        if let Some(e) = self.store.history.iter_mut().rev().find(|e| e.url == url) {
            e.title = title.to_string();
            self.store.history_changed = true;
        }
        vec![Effect::Render]
    }

    /// Mudança de endereço sem recarregar (sites de página única) e estado dos botões.
    pub fn history_changed(&mut self, id: Id, url: &str, back: bool, forward: bool) -> Vec<Effect> {
        let Some(t) = self.tab_mut(id) else {
            return Vec::new();
        };
        t.can_back = back;
        t.can_forward = forward;
        if is_web(url) {
            t.url = url.to_string();
        } else if forward && (url.starts_with("about:") || url.starts_with("data:")) {
            // o usuário voltou até a página "Nova aba"
            t.url.clear();
            t.title = NEW_TAB_TITLE.to_string();
        }
        vec![Effect::Render]
    }

    pub fn blocked(&mut self, id: Id) -> Vec<Effect> {
        match self.tab_mut(id) {
            Some(t) => {
                t.blocked = t.blocked.saturating_add(1);
                vec![Effect::Render]
            }
            None => Vec::new(),
        }
    }

    /// Link que pede uma janela nova: abre em aba, mantendo o modo anônimo.
    pub fn new_window(&mut self, opener: Id, url: &str, now: u64) -> Vec<Effect> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Vec::new();
        }
        let private = self.tab(opener).is_some_and(|t| t.private);
        self.open_tab(url, private, now)
    }

    pub fn video_fullscreen(&mut self, id: Id, on: bool) -> Vec<Effect> {
        if id != self.active {
            return Vec::new();
        }
        self.video_fullscreen = on;
        vec![Effect::Layout]
    }

    // ----- abas dormindo -----

    /// Abas em segundo plano paradas há tempo suficiente. Anônimas nunca dormem, porque
    /// fechar a página apagaria o login delas.
    pub fn sleep_candidates(&self, now: u64) -> Vec<Id> {
        let limit = self.store.config.sleep_minutes.saturating_mul(60);
        if limit == 0 {
            return Vec::new();
        }
        self.tabs
            .iter()
            .filter(|t| {
                t.awake
                    && !t.private
                    && t.id != self.active
                    && now.saturating_sub(t.idle_since) >= limit
            })
            .map(|t| t.id)
            .collect()
    }

    pub fn put_to_sleep(&mut self, id: Id) -> Vec<Effect> {
        if id == self.active {
            return Vec::new();
        }
        match self.tab_mut(id) {
            Some(t) if t.awake => {
                t.awake = false;
                t.loading = false;
                t.can_back = false;
                t.can_forward = false;
                vec![Effect::Destroy(id), Effect::Render]
            }
            _ => Vec::new(),
        }
    }

    // ----- aparência -----

    /// Onde ficam a barra e a página, para uma janela de `width` x `height` pixels.
    pub fn layout(&self, width: u32, height: u32, scale: f64) -> (Option<Area>, Option<Area>) {
        let full = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        if self.panel != Panel::Closed {
            return (Some(full), None);
        }
        if self.video_fullscreen || self.window_fullscreen {
            return (None, Some(full));
        }
        let bar = ((TOOLBAR_HEIGHT * scale).round() as u32).min(height);
        (
            Some(Area {
                height: bar,
                ..full
            }),
            Some(Area {
                y: bar,
                height: height - bar,
                ..full
            }),
        )
    }

    /// Tudo o que a barra precisa para se desenhar.
    pub fn state_json(&self) -> String {
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|t| {
                format!(
                    "{{\"id\":{},\"title\":{},\"private\":{},\"loading\":{},\"asleep\":{}}}",
                    t.id,
                    json(&t.title),
                    t.private,
                    t.loading,
                    !t.awake
                )
            })
            .collect();
        let items: Vec<String> = match self.panel {
            Panel::History => self.store.history.iter().rev().take(500).map(entry_json).collect(),
            Panel::Bookmarks => self.store.bookmarks.iter().map(entry_json).collect(),
            _ => Vec::new(),
        };
        let tab = self.tab(self.active);
        let url = tab.map_or("", |t| t.url.as_str());
        let config = &self.store.config;
        let shield = self.shield.borrow();
        let engines: Vec<String> = url::SEARCH_ENGINES
            .iter()
            .map(|e| format!("[{},{}]", json(e.0), json(e.1)))
            .collect();
        format!(
            "{{\"tabs\":[{}],\"active\":{},\"url\":{},\"canBack\":{},\"canForward\":{},\
             \"loading\":{},\"private\":{},\"blocked\":{},\"shieldOn\":{},\"adblock\":{},\
             \"bookmarked\":{},\"panel\":{},\"items\":[{}],\"search\":{},\"engines\":[{}],\
             \"restore\":{},\"sleep\":{},\"rules\":{}}}",
            tabs.join(","),
            self.active,
            json(url),
            tab.is_some_and(|t| t.can_back),
            tab.is_some_and(|t| t.can_forward),
            tab.is_some_and(|t| t.loading),
            tab.is_some_and(|t| t.private),
            tab.map_or(0, |t| t.blocked),
            shield.active_for(url),
            config.adblock,
            self.store.is_bookmarked(url),
            json(self.panel.name()),
            items.join(","),
            json(&config.search),
            engines.join(","),
            config.restore,
            config.sleep_minutes,
            shield.engine.rule_count(),
        )
    }

    /// HTML da página "Nova aba". É um formulário comum: a página não fala com o navegador.
    pub fn new_tab_page(&self, private: bool) -> String {
        let links: String = if private {
            String::new()
        } else {
            self.store
                .bookmarks
                .iter()
                .take(12)
                .map(|e| {
                    let label = if e.title.is_empty() { &e.url } else { &e.title };
                    format!("<a href=\"{}\">{}</a>", html(&e.url), html(label))
                })
                .collect()
        };
        let note = if private {
            "Aba anônima: nada desta aba vai para o histórico. Seu provedor e os sites ainda podem ver sua navegação."
        } else {
            ""
        };
        include_str!("../../ui/newtab.html")
            .replace("{{ACTION}}", url::search_action(&self.store.config.search))
            .replace("{{NOTE}}", note)
            .replace("{{CLASS}}", if private { "private" } else { "" })
            .replace("{{BOOKMARKS}}", &links)
    }

    /// Grava no disco o que mudou e a lista de abas abertas.
    pub fn save(&mut self) {
        self.store.flush();
        let tabs: Vec<&Tab> = self
            .tabs
            .iter()
            .filter(|t| !t.private && !t.url.is_empty())
            .collect();
        let active = tabs.iter().position(|t| t.id == self.active).unwrap_or(0);
        let entries: Vec<Entry> = tabs
            .iter()
            .map(|t| Entry {
                url: t.url.clone(),
                title: t.title.clone(),
            })
            .collect();
        self.store.save_session(&entries, active);
    }
}

fn entry_json(e: &Entry) -> String {
    format!("{{\"url\":{},\"title\":{}}}", json(&e.url), json(&e.title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adblock::{Engine, SCRIPT};

    fn browser() -> Browser {
        let mut engine = Engine::new();
        engine.add_list("||anuncios.com^\n##.ad", true);
        Browser::new(Store::in_memory(), Shield::new(engine))
    }

    fn started() -> Browser {
        let mut b = browser();
        b.start(None, 0);
        b
    }

    #[test]
    fn starts_with_new_tab() {
        let mut b = browser();
        let fx = b.start(None, 0);
        assert!(fx.contains(&Effect::Create { id: 1, private: false }));
        assert!(fx.contains(&Effect::FocusAddress));
        assert_eq!(b.tabs.len(), 1);
    }

    #[test]
    fn navigation_title_and_history() {
        let mut b = started();
        let fx = b.command("go\texemplo.com", 1);
        assert_eq!(
            fx[0],
            Effect::Load {
                id: 1,
                url: "https://exemplo.com".into()
            }
        );
        b.navigating(1, "https://exemplo.com/");
        b.loaded(1);
        b.title_changed(1, "Exemplo");
        assert_eq!(b.store.history[0].title, "Exemplo");
        b.navigating(1, "about:blank");
        assert_eq!(b.tabs[0].url, "https://exemplo.com/");
    }

    #[test]
    fn private_tabs_leave_no_trace() {
        let mut b = started();
        b.command("private", 1);
        let id = b.active;
        b.command("go\tsegredo.com", 2);
        b.loaded(id);
        assert!(b.store.history.is_empty());
        assert!(b.sleep_candidates(1_000_000).iter().all(|&i| i != id));
        b.command("close", 3);
        assert!(b.command("reopen", 4).is_empty());
    }

    #[test]
    fn closing_and_reopening() {
        let mut b = started();
        b.command("go\ta.com", 1);
        b.command("new", 2);
        b.command("go\tb.com", 2);
        b.command("new", 3);
        b.command("select\t2", 4);
        let fx = b.command("close", 5);
        assert!(fx.contains(&Effect::Destroy(2)));
        assert_eq!(b.active, 3);
        b.command("reopen", 6);
        assert_eq!(b.tab(b.active).unwrap().url, "https://b.com");
        for _ in 0..2 {
            b.command("close", 7);
        }
        assert!(b.command("close", 8).contains(&Effect::Quit));
    }

    #[test]
    fn tab_switching_by_keyboard() {
        let mut b = started();
        b.command("new", 1);
        b.command("new", 1);
        b.command("next", 2);
        assert_eq!(b.active, 1);
        b.command("prev", 2);
        assert_eq!(b.active, 3);
        b.command("nth\t2", 2);
        assert_eq!(b.active, 2);
        b.command("nth\t9", 2);
        assert_eq!(b.active, 3);
        assert!(b.command("nth\t7", 2).is_empty());
    }

    #[test]
    fn background_tabs_sleep_and_wake() {
        let mut b = started();
        b.command("go\ta.com", 0);
        b.command("new", 100);
        assert!(b.sleep_candidates(100 + 14 * 60).is_empty());
        assert_eq!(b.sleep_candidates(100 + 15 * 60), vec![1]);
        assert!(b.put_to_sleep(1).contains(&Effect::Destroy(1)));
        assert!(b.put_to_sleep(2).is_empty(), "a aba ativa não dorme");
        let fx = b.command("select\t1", 2000);
        assert!(fx.contains(&Effect::Load {
            id: 1,
            url: "https://a.com".into()
        }));
        b.command("sleep\t0", 2000);
        assert!(b.sleep_candidates(u64::MAX).is_empty());
    }

    #[test]
    fn shield_toggle_is_per_site() {
        let mut b = started();
        b.command("go\tjornal.com", 1);
        let blocks = |b: &Browser| {
            b.shield.borrow().blocks(
                "https://jornal.com",
                "https://anuncios.com/a.js",
                SCRIPT,
            )
        };
        assert!(blocks(&b));
        assert!(b.command("shield", 2).contains(&Effect::Reload(1)));
        assert!(!blocks(&b));
        assert!(b.shield.borrow().cosmetic_script("https://jornal.com").is_none());
        assert!(b.shield.borrow().cosmetic_script("https://outro.com").is_some());
        b.command("shield", 3);
        assert!(blocks(&b));
        b.command("adblock", 4);
        assert!(!blocks(&b));
    }

    #[test]
    fn layout_with_panel_and_fullscreen() {
        let mut b = started();
        let (ui, page) = b.layout(1000, 700, 1.5);
        assert_eq!(ui.unwrap().height, 126);
        assert_eq!(page.unwrap().y, 126);
        assert_eq!(page.unwrap().height, 574);
        b.command("panel\tsettings", 1);
        assert_eq!(b.layout(1000, 700, 1.0).1, None);
        b.command("panel\tsettings", 1);
        b.video_fullscreen(1, true);
        assert_eq!(b.layout(1000, 700, 1.0).0, None);
        assert_eq!(b.layout(100, 10, 2.0).1.unwrap().height, 10);
    }

    #[test]
    fn session_restores_lazily() {
        let dir = std::env::temp_dir().join(format!("pluma-sessao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut b = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
        b.start(None, 0);
        b.command("go\ta.com", 0);
        b.command("new", 0);
        b.command("go\tb.com", 0);
        b.command("private", 0);
        b.command("go\tsegredo.com", 0);
        b.command("select\t1", 0);
        b.save();
        let mut again = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
        let fx = again.start(None, 0);
        assert_eq!(again.tabs.len(), 2, "aba anônima não é restaurada");
        let created = fx.iter().filter(|e| matches!(e, Effect::Create { .. })).count();
        assert_eq!(created, 1, "só a aba ativa carrega");
        assert_eq!(again.tab(again.active).unwrap().url, "https://a.com");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn popups_only_accept_web_addresses() {
        let mut b = started();
        assert!(b.new_window(1, "javascript:alert(1)", 1).is_empty());
        assert!(b.new_window(1, "file:///c:/x", 1).is_empty());
        assert!(b.command("open\tjavascript:alert(1)", 1).is_empty());
        b.new_window(1, "https://ok.com/", 1);
        assert_eq!(b.tabs.len(), 2);
    }

    #[test]
    fn going_back_to_new_tab_and_external_links() {
        let mut b = started();
        b.command("go\ta.com", 0);
        b.history_changed(1, "about:blank", false, false);
        assert_eq!(b.tabs[0].url, "https://a.com");
        b.navigating(1, "mailto:x@y.com");
        assert_eq!(b.tabs[0].url, "https://a.com");
        b.history_changed(1, "about:blank", false, true);
        assert_eq!(b.tabs[0].url, "");
    }

    #[test]
    fn hostile_titles_are_escaped() {
        let mut b = started();
        b.command("go\ta.com", 0);
        b.title_changed(1, "\"</script><img src=x>");
        assert!(!b.state_json().contains("<img"));
        b.command("bookmark", 0);
        assert!(!b.new_tab_page(false).contains("<img"));
    }
}
