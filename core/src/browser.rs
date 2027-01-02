//! O comportamento do navegador (abas, comandos, painéis), sem nada de janela.
//!
//! Quem usa este módulo manda comandos e eventos e recebe uma lista de "efeitos" para
//! executar: criar uma página, carregar um endereço, redesenhar a barra, etc.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::downloads::{file_name, Download, DownloadState, Saved};
use crate::import;
use crate::extensions;
use crate::instance;
use crate::picker;
use crate::pip;
use crate::privacy;
use crate::shield::Shield;
use crate::store::{Entry, Store};
use crate::text::{html, json};
use crate::url;
use crate::zoom;

pub mod floating;
pub mod reading;
pub mod translating;
pub mod groups;
pub mod updating;
pub mod view;
use floating::PipState;
use updating::UpdateState;
use groups::{Context, Group};

pub type Id = u32;

/// Altura da barra (abas + endereço), em pixels lógicos.
pub const TOOLBAR_HEIGHT: f64 = 84.0;
/// Altura extra da barra de busca na página (aparece abaixo das abas e do endereço).
pub const FIND_HEIGHT: f64 = 40.0;

/// O nome da página inicial (a do botão da casinha). É o que toda aba em branco mostra.
const NEW_TAB_TITLE: &str = "Início";
const PRIVATE_TAB_TITLE: &str = "Aba anônima";

#[derive(Debug)]
pub struct Tab {
    pub id: Id,
    /// Vazio na página inicial ("Início").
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
    /// Endereço e título de antes da navegação em andamento. Servem para desfazer a mudança
    /// quando a navegação vira um download (a página continua a mesma).
    pub previous: String,
    pub previous_title: String,
    /// Zoom que a página está usando agora, em porcentagem.
    pub zoom: u32,
    /// Grupo de abas a que pertence (0 = nenhum).
    pub group: u32,
    /// "Página para celular" ligada nesta aba (vale até a aba fechar).
    pub mobile: bool,
}

/// A busca na página (Ctrl+F), da aba ativa.
#[derive(Clone, Debug, PartialEq)]
pub struct Find {
    pub open: bool,
    pub text: String,
    pub case_sensitive: bool,
    /// Posição do resultado atual (começa em 1; -1 quando não há).
    pub index: i32,
    /// Quantos resultados existem; -1 enquanto o WebView2 ainda não respondeu.
    pub count: i32,
}

impl Find {
    fn new() -> Find {
        Find {
            open: false,
            text: String::new(),
            case_sensitive: false,
            index: -1,
            count: -1,
        }
    }

    fn forget_result(&mut self) {
        self.index = -1;
        self.count = -1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Closed,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Extensions,
}

impl Panel {
    fn name(self) -> &'static str {
        match self {
            Panel::Closed => "",
            Panel::History => "history",
            Panel::Bookmarks => "bookmarks",
            Panel::Downloads => "downloads",
            Panel::Settings => "settings",
            Panel::Extensions => "extensions",
        }
    }
}

/// Pedidos à janela quando o Pluma desenha a própria barra de título.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    /// Começar a arrastar a janela (o botão do mouse está apertado na faixa das abas).
    Drag,
    /// Começar a redimensionar por uma borda ou canto: `n`, `ne`, `nw`, `e`, `w`, `s`, `se`, `sw`.
    Resize(&'static str),
}

const RESIZE_EDGES: [&str; 8] = ["n", "ne", "nw", "e", "w", "s", "se", "sw"];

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
    /// Abrir as ferramentas do desenvolvedor (inspecionar, console e a barra de aparelhos que
    /// simula celular) da página desta aba.
    DevTools(Id),
    /// Ligar (`on`) ou desligar a "Página para celular" nesta página (veja `mobile`). Com `reload`,
    /// a página recarrega quando o motor termina de trocar, para o site ver a identificação nova.
    Mobile { id: Id, on: bool, reload: bool },
    /// Script para rodar na barra.
    UiScript(String),
    /// Esconder anúncios na página.
    Cosmetic(Id),
    /// O script dos "remendos" mudou (bloqueador ligado/desligado, site liberado): trocar em
    /// todas as páginas abertas, antes de recarregar a atual.
    RefreshScriptlets,
    /// Abrir o arquivo baixado com o programa padrão do Windows.
    OpenFile(String),
    /// Mostrar o arquivo baixado na pasta.
    ShowFile(String),
    CancelDownload(u32),
    PauseDownload(u32),
    ResumeDownload(u32),
    /// Começar (ou refazer) a busca na página.
    FindStart {
        id: Id,
        text: String,
        case_sensitive: bool,
    },
    /// Ir para o próximo (`true`) ou o anterior resultado.
    FindStep { id: Id, forward: bool },
    FindStop(Id),
    /// Levar o cursor para o campo de busca da barra.
    FocusFind,
    /// Baixar de novo as listas de bloqueio agora (pedido do usuário).
    UpdateLists,
    /// Registrar o Pluma no Windows e abrir a tela onde o usuário o escolhe como padrão.
    MakeDefault,
    /// Copiar o Pluma para a pasta de programas, criar os atalhos e fechar esta janela.
    InstallSelf,
    /// Minimizar, maximizar, arrastar ou redimensionar a janela (barra de título do Pluma).
    Window(WindowAction),
    /// Abrir a janela para escolher o `manifest.json` (ou um `.crx`/`.zip`) de uma extensão.
    ExtensionPickFile,
    /// Abrir um pacote `.crx` ou `.zip` e instalar a extensão que está dentro dele.
    ExtensionArchive(String),
    /// Baixar a extensão da loja do Chrome (número de 32 letras) e instalá-la.
    ExtensionDownload { id: String },
    /// Pôr a extensão da pasta (nova ou atualizada) no perfil do WebView2.
    ExtensionAdd(String),
    ExtensionRemove(String),
    ExtensionEnable { dir: String, on: bool },
    /// Abrir uma página da extensão (`page`: caminho dentro dela) numa aba.
    ExtensionOpen { dir: String, page: String },
    /// Mostrar a pasta das extensões no Explorador de Arquivos.
    ExtensionsFolder,
    /// Mostrar uma página de aviso (feita pelo próprio Pluma) no lugar do que a aba tentou abrir.
    ShowPage { id: Id, html: String },
    /// Rodar o script do "Bloquear elemento" na página.
    PickElement { id: Id, script: String },
    /// Rodar um script pedido pelo próprio Pluma na página (modo leitura, impressão).
    PageScript { id: Id, script: String },
    /// Procurar no GitHub se existe uma versão nova do Pluma (`manual`: pedido pela pessoa).
    UpdateCheck { manual: bool },
    /// Baixar e conferir a versão nova, deixando-a pronta para entrar.
    UpdateDownload(crate::update::Release),
    /// Trocar o programa pela versão baixada e abrir de novo.
    UpdateRestart,
    /// Rodar na página um pedido do botão de imagem sobre imagem (procurar, escolher, plano B).
    PipScript { id: Id, script: String },
    /// Fazer um clique de verdade neste ponto da página (pixels da página): é o que deixa o
    /// Chromium aceitar o vídeo flutuante.
    PipClick { id: Id, x: f64, y: f64 },
    /// Refazer o bloqueador do zero (listas + regras do usuário), depois de apagar regras.
    ReloadEngine,
    SetZoom { id: Id, percent: u32 },
    /// Ler os favoritos de outro navegador (nome de `import::SOURCES`) ou de um arquivo HTML.
    ImportBookmarks(String),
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
    /// Os concluídos (e só eles) ficam guardados para a próxima vez.
    pub downloads: Vec<Download>,
    downloads_dirty: bool,
    pub find: Find,
    /// Aviso curto para o usuário (resultado de uma importação). Some ao abrir outro painel.
    pub notice: String,
    /// Baixando as listas de bloqueio a pedido do usuário.
    pub lists_busy: bool,
    /// 0 = ainda não se sabe, 1 = não é o navegador padrão, 2 = é.
    pub default_state: u8,
    pub default_busy: bool,
    pub default_note: String,
    /// "Bloquear elemento" em andamento: aba e senha da conversa com a página.
    pub picking: Option<(Id, String)>,
    /// Botão de imagem sobre imagem em andamento.
    pub pip: PipState,
    /// Atualização do próprio Pluma.
    pub update: UpdateState,
    /// Extensões instaladas (lidas da pasta `extensoes`).
    pub ext_list: Vec<extensions::Info>,
    pub ext_busy: bool,
    pub ext_note: String,
    /// As extensões estavam ligadas quando o Pluma abriu: só nesse caso o motor das páginas
    /// carrega as extensões (mudar a opção vale na próxima abertura).
    pub ext_started: bool,
    /// Abas que o modo "só HTTPS" mandou para a versão segura: endereço https e o http de origem.
    upgraded: HashMap<Id, (String, String)>,
    /// Resultado da última atualização das listas (aparece nas configurações).
    pub lists_note: String,
    pub groups: Vec<Group>,
    next_group: u32,
    /// Menu de contexto aberto (de uma aba ou de um grupo).
    pub context: Context,
    groups_saved: String,
    /// Tela dividida: as duas abas lado a lado (esquerda, direita). A ativa é uma delas.
    pub split: Option<(Id, Id)>,
}

/// 1234567 -> "1.234.567" (como o Brasil escreve).
fn group_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Endereços que aparecem na barra. `about:`, `data:`, `mailto:` e afins não mudam a aba.
pub fn is_web(url: &str) -> bool {
    ["http://", "https://", "file:"]
        .iter()
        .any(|p| url.starts_with(p))
}

impl Browser {
    pub fn new(store: Store, shield: Shield) -> Browser {
        let mut store = store;
        // "Apagar ao fechar": o histórico some na próxima abertura (os cookies, a janela apaga antes de abrir o motor).
        if store.config.clear_on_exit && !store.history.is_empty() {
            store.history.clear();
            store.history_changed = true;
        }
        let mut shield = shield;
        shield.enabled = store.config.adblock;
        shield.allowed = store.config.allowed.clone();
        shield.popups = store.config.popup_guard;
        shield.notifications = store.config.block_notifications;
        shield.strip_tracking = store.config.strip_tracking;
        shield.slots = store.config.ad_slots;
        shield.engine.add_list(&store.my_filters_text(), false);
        let ext_list = store.dir().map(extensions::scan).unwrap_or_default();
        let ext_started = store.config.extensions;
        let downloads: Vec<Download> = store
            .load_downloads()
            .into_iter()
            .enumerate()
            .map(|(i, saved)| Download {
                id: i as u32 + 1,
                tab: 0,
                name: saved.name,
                path: saved.path,
                url: String::new(),
                received: saved.size,
                total: saved.size,
                state: DownloadState::Done,
                private: false,
                note: String::new(),
            })
            .collect();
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
            downloads,
            downloads_dirty: false,
            find: Find::new(),
            notice: String::new(),
            lists_busy: false,
            default_state: 0,
            default_busy: false,
            default_note: String::new(),
            picking: None,
            pip: PipState::default(),
            update: UpdateState::default(),
            ext_list,
            ext_busy: false,
            ext_note: String::new(),
            ext_started,
            upgraded: HashMap::new(),
            lists_note: String::new(),
            groups: Vec::new(),
            next_group: 1,
            context: Context::None,
            groups_saved: String::new(),
            split: None,
        }
    }

    /// O maior número de download já usado. A janela continua a contagem a partir dele.
    pub fn download_id_floor(&self) -> u32 {
        self.downloads.iter().map(|d| d.id).max().unwrap_or(0)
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
            previous: String::new(),
            previous_title: String::new(),
            zoom: 100,
            group: 0,
            mobile: false,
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
            let saved = self.store.load_groups();
            self.restore_groups(&saved);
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
        let (url, original) = self.cleaned(url);
        let id = self.push_tab(&url, "", private);
        if let Some(original) = original {
            self.upgraded.insert(id, (url.clone(), original));
        }
        self.activate(id, now)
    }

    /// O endereço depois da limpeza de rastros e do modo "só HTTPS" (se ligados). Devolve também
    /// o endereço `http://` de origem quando ele foi trocado pelo seguro.
    fn cleaned(&self, address: &str) -> (String, Option<String>) {
        let mut address = address.to_string();
        if self.store.config.strip_tracking {
            if let Some(clean) = privacy::strip_tracking(&address) {
                address = clean;
            }
        }
        if self.store.config.https_only {
            if let Some(secure) = privacy::upgrade_https(&address) {
                return (secure, Some(address));
            }
        }
        (address, None)
    }

    fn activate(&mut self, id: Id, now: u64) -> Vec<Effect> {
        if self.tab(id).is_none() {
            return Vec::new();
        }
        let previous = self.active;
        if !self.in_split(id) {
            self.split = None;
        }
        if let Some(t) = self.tab_mut(previous) {
            t.idle_since = now;
        }
        let mut effects = Vec::new();
        if previous != id {
            effects.extend(self.end_find(previous));
        }
        self.active = id;
        self.panel = Panel::Closed;
        self.video_fullscreen = false;
        // a faixa de atualização acompanha a pessoa de aba em aba
        if self.context != Context::Update {
            self.context = Context::None;
        }
        if self.pip.tab != id {
            self.pip = PipState::default();
        }
        self.expand_group_of(id);
        if let Some(t) = self.tab_mut(id) {
            if !t.awake {
                t.awake = true;
                // a página nova começa em 100%; o zoom do site é aplicado quando ela navega
                t.zoom = 100;
                t.loading = !t.url.is_empty();
                effects.push(Effect::Create {
                    id,
                    private: t.private,
                });
                // a página nova perdeu a simulação da antiga: antes do endereço, para a primeira
                // visita já sair como celular
                if t.mobile {
                    effects.push(Effect::Mobile {
                        id,
                        on: true,
                        reload: false,
                    });
                }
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
        // fechar uma das metades desfaz a tela dividida
        let split_ended = self.in_split(id);
        if split_ended {
            self.split = None;
        }
        self.drop_empty_groups();
        let context_changed = self.fix_context() || split_ended;
        // Fechar a aba derruba a página, e com ela os downloads que ela estava fazendo.
        for d in &mut self.downloads {
            if d.tab == id && !d.state.finished() {
                d.state = DownloadState::Failed;
            }
        }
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
            // fechar a última aba não fecha o navegador: volta para o Início (a casinha)
            effects.extend(self.open_tab("", false, now));
        } else if self.active == id {
            let next = self.tabs[index.min(self.tabs.len() - 1)].id;
            effects.extend(self.activate(next, now));
        } else {
            if context_changed {
                effects.push(Effect::Layout);
            }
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
        let mut effects = self.end_find(id);
        let (target, original) = self.cleaned(&target);
        match original {
            Some(original) => self.upgraded.insert(id, (target.clone(), original)),
            None => self.upgraded.remove(&id),
        };
        let Some(tab) = self.tab_mut(id) else {
            return Vec::new();
        };
        if !tab.loading {
            tab.previous = tab.url.clone();
            tab.previous_title = tab.title.clone();
        }
        tab.title = url::host(&target);
        tab.url = target.clone();
        tab.loading = true;
        effects.extend([
            Effect::Load { id, url: target },
            Effect::Layout,
            Effect::FocusPage(id),
            Effect::Render,
        ]);
        effects
    }

    // ----- busca na página -----

    /// Fecha a busca (se estiver aberta) e manda a página tirar os destaques.
    fn end_find(&mut self, tab: Id) -> Vec<Effect> {
        if !self.find.open {
            return Vec::new();
        }
        self.find.open = false;
        self.find.forget_result();
        vec![Effect::FindStop(tab), Effect::Layout]
    }

    fn start_find(&mut self) -> Vec<Effect> {
        self.find.forget_result();
        let id = self.active;
        if self.find.text.is_empty() {
            return vec![Effect::FindStop(id), Effect::Render];
        }
        vec![
            Effect::FindStart {
                id,
                text: self.find.text.clone(),
                case_sensitive: self.find.case_sensitive,
            },
            Effect::Render,
        ]
    }

    /// O WebView2 informou quantos resultados há e qual está em destaque.
    pub fn find_result(&mut self, id: Id, index: i32, count: i32) -> Vec<Effect> {
        if id != self.active || !self.find.open {
            return Vec::new();
        }
        self.find.count = count.max(-1);
        self.find.index = index.max(-1);
        vec![Effect::Render]
    }

    // ----- importar favoritos -----

    /// Chegaram os arquivos de favoritos de `kind` (vazio: não havia nenhum).
    pub fn import_files(&mut self, kind: &str, files: &[String]) -> Vec<Effect> {
        const MAX_BOOKMARKS: usize = 20_000;
        let Some(html) = import::is_html(kind) else {
            return Vec::new();
        };
        let label = import::label(kind);
        let (mut found, mut added) = (0usize, 0usize);
        for text in files {
            let entries = if html {
                import::from_html(text)
            } else {
                import::from_chromium(text)
            };
            for entry in entries {
                found += 1;
                if !self.store.is_bookmarked(&entry.url) && self.store.bookmarks.len() < MAX_BOOKMARKS {
                    self.store.bookmarks.push(entry);
                    added += 1;
                }
            }
        }
        if added > 0 {
            self.store.bookmarks_changed = true;
        }
        self.notice = match (files.is_empty(), found, added) {
            (true, _, _) if html => "Não consegui ler esse arquivo.".to_string(),
            (true, _, _) => format!("Não encontrei favoritos do {label} neste computador."),
            (false, 0, _) => format!("Nenhum favorito encontrado no {label}."),
            (false, _, 0) => format!("Os {found} favoritos do {label} já estavam aqui."),
            (false, _, 1) => format!("1 favorito importado do {label}."),
            (false, _, n) => format!("{n} favoritos importados do {label}."),
        };
        vec![Effect::Render]
    }

    // ----- zoom -----

    /// O zoom mudou na página (Ctrl + roda do mouse, por exemplo). Fica guardado para o site,
    /// menos em aba anônima, que não deixa rastro.
    pub fn zoom_changed(&mut self, id: Id, percent: u32) -> Vec<Effect> {
        let percent = zoom::clamp(percent);
        let Some(t) = self.tab_mut(id) else {
            return Vec::new();
        };
        if t.zoom == percent {
            return Vec::new();
        }
        t.zoom = percent;
        let (host, private) = (url::host(&t.url), t.private);
        if !private {
            self.store.set_zoom(&host, percent);
        }
        vec![Effect::Render]
    }

    fn zoom_command(&mut self, arg: &str) -> Vec<Effect> {
        let id = self.active;
        let Some(t) = self.tab(id) else {
            return Vec::new();
        };
        // a página "Nova aba" não tem site
        if url::host(&t.url).is_empty() {
            return Vec::new();
        }
        let next = match arg {
            "in" => zoom::step(t.zoom, true),
            "out" => zoom::step(t.zoom, false),
            "reset" => 100,
            _ => return Vec::new(),
        };
        let effects = self.zoom_changed(id, next);
        if effects.is_empty() {
            return effects;
        }
        vec![Effect::SetZoom { id, percent: next }, Effect::Render]
    }

    /// Terminou uma rodada de atualização das listas. `rules` é quantas regras estão ativas
    /// agora; o motor novo (se algo foi baixado) já foi posto no lugar pela janela.
    pub fn lists_done(&mut self, downloaded: usize, failed: usize, rules: usize, manual: bool) -> Vec<Effect> {
        self.lists_busy = false;
        let note = if downloaded > 0 {
            let plural = if downloaded == 1 { "lista atualizada" } else { "listas atualizadas" };
            format!("{downloaded} {plural}. {} regras ativas.", group_thousands(rules))
        } else if failed > 0 && manual {
            "Não consegui baixar as listas agora. Confira a conexão com a internet.".to_string()
        } else if manual {
            "Nada para atualizar.".to_string()
        } else {
            // rodada automática sem novidade: não incomoda
            return vec![Effect::Render];
        };
        self.lists_note = note;
        if downloaded > 0 {
            // o conjunto de remendos pode ter mudado
            vec![Effect::RefreshScriptlets, Effect::Render]
        } else {
            vec![Effect::Render]
        }
    }

    /// A parte do Windows leu a escolha do usuário em "Aplicativos padrão".
    pub fn default_status(&mut self, is_default: bool) -> Vec<Effect> {
        let state = if is_default { 2 } else { 1 };
        if self.default_state == state && !(is_default && !self.default_note.is_empty()) {
            return Vec::new();
        }
        self.default_state = state;
        if is_default {
            self.default_note.clear();
        }
        vec![Effect::Render]
    }

    /// Terminou o registro no Windows (e a tela de escolha foi aberta, se deu certo).
    pub fn default_registered(&mut self, ok: bool) -> Vec<Effect> {
        self.default_busy = false;
        self.default_note = if ok {
            "Na tela do Windows que abriu, clique em \"Definir como padrão\" ao lado do Pluma. \
             O Windows exige essa confirmação."
                .to_string()
        } else {
            "Não consegui registrar o Pluma no Windows.".to_string()
        };
        vec![Effect::Render]
    }

    // ----- extensões -----

    fn rescan_extensions(&mut self) {
        self.ext_list = self.store.dir().map(extensions::scan).unwrap_or_default();
        // desligadas de extensões que não existem mais não ficam no arquivo de configuração
        let known: Vec<&str> = self.ext_list.iter().map(|e| e.dir.as_str()).collect();
        let before = self.store.config.extensions_off.len();
        self.store.config.extensions_off.retain(|d| known.contains(&d.as_str()));
        if self.store.config.extensions_off.len() != before {
            self.save_config();
        }
    }

    /// As extensões a pôr no WebView2 na abertura: pasta, caminho completo e se está ligada.
    pub fn extension_dirs(&self) -> Vec<(String, String, bool)> {
        let Some(root) = self.store.dir() else {
            return Vec::new();
        };
        self.ext_list
            .iter()
            .map(|e| {
                let path = extensions::folder(root).join(&e.dir).to_string_lossy().into_owned();
                (e.dir.clone(), path, !self.store.config.extensions_off.contains(&e.dir))
            })
            .collect()
    }

    /// O usuário escolheu um arquivo na janela "Adicionar extensão".
    pub fn extension_file_chosen(&mut self, path: &str) -> Vec<Effect> {
        if !self.store.config.extensions || self.ext_busy {
            return Vec::new();
        }
        let chosen = std::path::Path::new(path);
        let name = chosen
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if name == "manifest.json" {
            let (Some(folder), Some(root)) = (chosen.parent(), self.store.dir()) else {
                return Vec::new();
            };
            return self.extension_installed(extensions::install_dir(&root.to_path_buf(), folder, None));
        }
        if name.ends_with(".crx") || name.ends_with(".zip") {
            self.ext_busy = true;
            self.ext_note = "Instalando a extensão…".to_string();
            return vec![Effect::ExtensionArchive(path.to_string()), Effect::Render];
        }
        self.ext_note = "Escolha o arquivo manifest.json da extensão (ou um arquivo .crx ou .zip).".to_string();
        vec![Effect::Render]
    }

    /// Terminou a instalação: o nome da pasta nova, ou o motivo de não ter dado certo.
    pub fn extension_installed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        self.ext_busy = false;
        match result {
            Ok(dir) => {
                self.rescan_extensions();
                // reinstalar uma extensão que estava desligada a liga de novo
                if self.store.config.extensions_off.remove(&dir) {
                    self.save_config();
                }
                let name = self
                    .ext_list
                    .iter()
                    .find(|e| e.dir == dir)
                    .map_or_else(|| dir.clone(), |e| e.name.clone());
                self.ext_note = format!("Extensão instalada: {name}. Recarregue as páginas abertas para ela agir nelas.");
                vec![Effect::ExtensionAdd(dir), Effect::Render]
            }
            Err(note) => {
                self.ext_note = note;
                vec![Effect::Render]
            }
        }
    }

    /// Abre uma página de uma extensão (opções ou janelinha) numa aba nova.
    pub fn open_extension_page(&mut self, url: &str, now: u64) -> Vec<Effect> {
        if !extensions::is_page_url(url) {
            return Vec::new();
        }
        self.window_fullscreen = false;
        self.open_tab(url, false, now)
    }

    fn extension_command(&mut self, name: &str, arg: &str) -> Vec<Effect> {
        let enabled = self.store.config.extensions;
        let known = |b: &Browser, dir: &str| b.ext_list.iter().find(|e| e.dir == dir).cloned();
        match name {
            "extensions" => {
                self.store.config.extensions = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "ext-add-file" if enabled && !self.ext_busy => {
                self.ext_note.clear();
                vec![Effect::ExtensionPickFile]
            }
            "ext-add-store" if enabled && !self.ext_busy => match extensions::store_id(arg) {
                Some(id) => {
                    self.ext_busy = true;
                    self.ext_note = "Baixando a extensão da loja do Chrome…".to_string();
                    vec![Effect::ExtensionDownload { id }, Effect::Render]
                }
                None => {
                    self.ext_note = "Não entendi. Cole o link da página da extensão na loja do Chrome ou o número de 32 letras dela.".to_string();
                    vec![Effect::Render]
                }
            },
            "ext-folder" if enabled => vec![Effect::ExtensionsFolder],
            "ext-enable" if enabled => {
                let (dir, on) = arg.split_once('\t').unwrap_or((arg, "1"));
                if known(self, dir).is_none() {
                    return Vec::new();
                }
                let on = on != "0";
                if on {
                    self.store.config.extensions_off.remove(dir);
                } else {
                    self.store.config.extensions_off.insert(dir.to_string());
                }
                self.save_config();
                vec![Effect::ExtensionEnable { dir: dir.to_string(), on }, Effect::Render]
            }
            "ext-remove" if enabled => {
                let (Some(info), Some(root)) = (known(self, arg), self.store.dir().map(|d| d.to_path_buf())) else {
                    return Vec::new();
                };
                if !extensions::remove(&root, &info.dir) {
                    self.ext_note = "Não consegui apagar a pasta da extensão.".to_string();
                    return vec![Effect::Render];
                }
                self.rescan_extensions();
                self.ext_note = format!("Extensão removida: {}.", info.name);
                vec![Effect::ExtensionRemove(info.dir), Effect::Render]
            }
            "ext-open" if enabled => {
                let (dir, kind) = arg.split_once('\t').unwrap_or((arg, ""));
                let Some(info) = known(self, dir) else {
                    return Vec::new();
                };
                let page = if kind == "popup" { info.popup } else { info.options };
                if page.is_empty() {
                    return Vec::new();
                }
                vec![Effect::ExtensionOpen { dir: info.dir, page }]
            }
            _ => Vec::new(),
        }
    }

    // ----- "Bloquear elemento" -----

    /// O botão "Bloquear elemento": põe na página aberta o seletor de elementos.
    pub fn start_pick(&mut self) -> Vec<Effect> {
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        let web = tab.url.starts_with("http://") || tab.url.starts_with("https://");
        if !web || !tab.awake {
            return Vec::new();
        }
        let (id, private) = (tab.id, tab.private);
        let token = picker::new_token();
        let script = picker::script(&token, private);
        self.picking = Some((id, token));
        let mut effects = Vec::new();
        if self.panel != Panel::Closed {
            self.panel = Panel::Closed;
            effects.push(Effect::Layout);
            effects.push(Effect::Render);
        }
        effects.push(Effect::PickElement { id, script });
        // o teclado (Esc, Enter) precisa estar na página, e não na barra
        effects.push(Effect::FocusPage(id));
        effects
    }

    /// Mensagem que a página mandou (pelo canal do WebView2). Só vale se for do
    /// "Bloquear elemento" que está em andamento nessa mesma aba, com a senha certa.
    pub fn page_message(&mut self, id: Id, body: &str) -> Vec<Effect> {
        if pip::is_candidate(body) {
            return self.pip_message(id, body);
        }
        let Some((token, selector)) = picker::parse_message(body) else {
            return Vec::new();
        };
        match &self.picking {
            Some((picking, expected)) if *picking == id && expected == token => {}
            _ => return Vec::new(),
        }
        self.picking = None;
        let Some(tab) = self.tab(id) else {
            return Vec::new();
        };
        // Aba anônima: o elemento some só dessa página; nada vai para o disco.
        if selector.is_empty() || tab.private {
            return Vec::new();
        }
        let Some(rule) = picker::rule(&url::host(&tab.url), selector) else {
            return Vec::new();
        };
        if self.store.add_my_filter(rule.clone()) {
            self.shield.borrow_mut().engine.add_list(&rule, false);
        }
        vec![Effect::Render]
    }

    /// Põe de novo no bloqueador as regras do usuário (depois de ele ter sido refeito).
    pub fn apply_my_filters(&self) {
        let rules = self.store.my_filters_text();
        self.shield.borrow_mut().engine.add_list(&rules, false);
    }

    /// Link ou página vinda de outro programa (o Pluma é o navegador padrão). Abre numa aba
    /// nova, ou na aba em branco que já estava aberta.
    pub fn open_external(&mut self, url: &str, now: u64) -> Vec<Effect> {
        let url = url.trim();
        if !instance::acceptable(url) {
            return Vec::new();
        }
        self.window_fullscreen = false;
        let blank = self
            .tab(self.active)
            .is_some_and(|t| t.url.is_empty() && !t.private && t.awake);
        if blank {
            return self.navigate(url.to_string());
        }
        self.open_tab(url, false, now)
    }

    fn save_config(&mut self) {
        self.store.config_changed = true;
        let mut shield = self.shield.borrow_mut();
        shield.enabled = self.store.config.adblock;
        shield.allowed = self.store.config.allowed.clone();
        shield.popups = self.store.config.popup_guard;
        shield.notifications = self.store.config.block_notifications;
        shield.strip_tracking = self.store.config.strip_tracking;
        shield.slots = self.store.config.ad_slots;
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
                let mut effects = self.end_find(id);
                effects.extend([
                    Effect::Load {
                        id,
                        url: String::new(),
                    },
                    Effect::Layout,
                    Effect::Render,
                    Effect::FocusAddress,
                ]);
                effects
            }
            "find" => {
                if self.panel != Panel::Closed || self.tab(id).is_none() {
                    return Vec::new();
                }
                self.window_fullscreen = false;
                let was_open = self.find.open;
                self.find.open = true;
                let mut effects = vec![Effect::Layout, Effect::Render, Effect::FocusFind];
                if !was_open && !self.find.text.is_empty() {
                    effects.extend(self.start_find());
                }
                effects
            }
            "find-text" if self.find.open => {
                self.find.text = crate::text::one_line(arg).chars().take(200).collect();
                self.start_find()
            }
            "find-case" if self.find.open => {
                self.find.case_sensitive = arg == "1";
                if self.find.text.is_empty() {
                    return vec![Effect::Render];
                }
                self.start_find()
            }
            "find-next" | "find-prev" if self.find.open && !self.find.text.is_empty() => {
                vec![Effect::FindStep {
                    id,
                    forward: name == "find-next",
                }]
            }
            "find-close" => {
                let mut effects = self.end_find(id);
                if !effects.is_empty() {
                    effects.extend([Effect::Render, Effect::FocusPage(id)]);
                }
                effects
            }
            "zoom" => self.zoom_command(arg),
            "split" => self.split_command(None),
            "split-with" => match arg.parse::<Id>() {
                Ok(partner) => self.split_command(Some(partner)),
                Err(_) => Vec::new(),
            },
            "vertical" => self.vertical_command(arg),
            "tab-menu" | "group-menu" | "context-close" | "group-new" | "group-add"
            | "group-remove" | "group-rename" | "group-color" | "group-toggle"
            | "group-ungroup" | "group-close" => self.group_command(name, arg, now),
            "tab-move" | "group-move" | "tab-shift" => self.order_command(name, arg),
            "import" => {
                if import::is_html(arg).is_none() {
                    return Vec::new();
                }
                self.notice.clear();
                vec![Effect::ImportBookmarks(arg.to_string()), Effect::Render]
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
                self.notice.clear();
                let wanted = match arg {
                    "history" => Panel::History,
                    "bookmarks" => Panel::Bookmarks,
                    "downloads" => Panel::Downloads,
                    "settings" => Panel::Settings,
                    "extensions" => Panel::Extensions,
                    _ => Panel::Closed,
                };
                self.panel = if self.panel == wanted {
                    Panel::Closed
                } else {
                    wanted
                };
                let mut effects = Vec::new();
                if self.panel != Panel::Closed {
                    effects.extend(self.end_find(id));
                }
                effects.extend([Effect::Layout, Effect::Render]);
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
                let mut effects = vec![Effect::RefreshScriptlets];
                effects.extend(self.reload_active());
                effects
            }
            "adblock" => {
                self.store.config.adblock = !self.store.config.adblock;
                self.save_config();
                let mut effects = vec![Effect::RefreshScriptlets];
                effects.extend(self.reload_active());
                effects
            }
            "search" if url::SEARCH_ENGINES.iter().any(|e| e.0 == arg) => {
                self.store.config.search = arg.to_string();
                self.save_config();
                vec![Effect::Render]
            }
            "auto-lists" => {
                self.store.config.auto_lists = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "update-lists" => {
                if self.lists_busy {
                    return Vec::new();
                }
                self.lists_busy = true;
                self.lists_note = "Baixando as listas…".to_string();
                vec![Effect::UpdateLists, Effect::Render]
            }
            "notifications" => {
                self.store.config.block_notifications = arg != "0";
                self.save_config();
                vec![Effect::RefreshScriptlets, Effect::Render]
            }
            "strip-tracking" => {
                self.store.config.strip_tracking = arg != "0";
                self.save_config();
                vec![Effect::RefreshScriptlets, Effect::Render]
            }
            "https-only" => {
                self.store.config.https_only = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "clear-on-exit" => {
                self.store.config.clear_on_exit = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "auto-update" => {
                self.store.config.auto_update = arg != "0";
                self.save_config();
                vec![Effect::Render]
            }
            "extra-lists" => {
                let on = arg == "1";
                self.store.config.extra_lists = on;
                self.save_config();
                if !on {
                    return vec![Effect::ReloadEngine, Effect::Render];
                }
                self.lists_busy = true;
                self.lists_note = "Baixando as listas extras…".to_string();
                vec![Effect::ReloadEngine, Effect::UpdateLists, Effect::Render]
            }
            "translate" => self.translate_page(arg),
            "translate-undo" => self.translate_undo(),
            "translate-lang" if crate::translate::valid_language(arg) => {
                self.store.config.translate_lang = arg.to_string();
                self.save_config();
                vec![Effect::Render]
            }
            "search-selection" => self.search_selection(arg, now),
            "toolbar-button" => {
                // `nome<TAB>1` mostra o botão, `nome<TAB>0` esconde (os atalhos de teclado continuam)
                let (button, show) = arg.split_once('\t').unwrap_or((arg, "1"));
                if !crate::store::valid_toolbar_button(button) {
                    return Vec::new();
                }
                if show == "0" {
                    self.store.config.hidden_buttons.insert(button.to_string());
                } else {
                    self.store.config.hidden_buttons.remove(button);
                }
                self.save_config();
                vec![Effect::Render]
            }
            "ad-slots" => {
                self.store.config.ad_slots = arg != "0";
                self.save_config();
                // a caixa já escondida só volta a aparecer ao recarregar
                self.reload_active()
            }
            "popup-guard" => {
                self.store.config.popup_guard = arg != "0";
                self.save_config();
                vec![Effect::RefreshScriptlets, Effect::Render]
            }
            "low-memory" => {
                self.store.config.low_memory = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "make-default" => {
                if self.default_busy {
                    return Vec::new();
                }
                self.default_busy = true;
                self.default_note = "Registrando o Pluma no Windows…".to_string();
                vec![Effect::MakeDefault, Effect::Render]
            }
            "install-self" => vec![Effect::InstallSelf],
            "win-minimize" => vec![Effect::Window(WindowAction::Minimize)],
            "win-maximize" => vec![Effect::Window(WindowAction::ToggleMaximize)],
            "win-drag" => vec![Effect::Window(WindowAction::Drag)],
            "win-close" => vec![Effect::Quit],
            "win-resize" => match RESIZE_EDGES.iter().find(|e| **e == arg) {
                Some(edge) => vec![Effect::Window(WindowAction::Resize(edge))],
                None => Vec::new(),
            },
            "native-titlebar" => {
                self.store.config.native_titlebar = arg == "1";
                self.save_config();
                vec![Effect::Render]
            }
            "pick" => self.start_pick(),
            "pip" => self.pip_toggle(),
            "reader" => self.reader_toggle(),
            "print" => self.print_page(),
            "devtools" => self.devtools(),
            "mobile" => self.mobile_toggle(),
            "pip-pick" => self.pip_pick(arg),
            "update-check" => self.update_check_now(),
            "update-now" => self.update_download(),
            "update-restart" => self.update_restart(),
            "update-later" => self.update_later(),
            "update-news" => self.update_news(now),
            "update-notes" => self.update_notes(now),
            "extensions" | "ext-add-file" | "ext-add-store" | "ext-folder" | "ext-enable"
            | "ext-remove" | "ext-open" => self.extension_command(name, arg),
            "my-filters-undo" | "my-filters-clear" => {
                if self.store.my_filters.is_empty() {
                    return Vec::new();
                }
                if name == "my-filters-undo" {
                    self.store.undo_my_filter();
                } else {
                    self.store.clear_my_filters();
                }
                // as páginas abertas já esconderam o elemento: recarregar a atual mostra a mudança
                vec![Effect::ReloadEngine, Effect::Reload(self.active), Effect::Render]
            }
            "ask-download" => {
                self.store.config.ask_download = arg == "1";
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
            "download-cancel" | "download-pause" | "download-resume" | "download-open"
            | "download-show" | "download-remove" => match arg.parse() {
                Ok(download) => self.download_command(name, download),
                Err(_) => Vec::new(),
            },
            "download-clear" => {
                self.downloads.retain(|d| !d.state.finished());
                self.downloads_dirty = true;
                vec![Effect::Render]
            }
            _ => Vec::new(),
        }
    }

    // ----- downloads -----

    /// Comandos da lista de downloads. Cada um só vale no estado em que faz sentido:
    /// só arquivos concluídos abrem, só os parados ou em andamento cancelam, e assim por diante.
    /// O caminho do arquivo vem do registro guardado aqui, nunca da barra.
    fn download_command(&mut self, name: &str, id: u32) -> Vec<Effect> {
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else {
            return Vec::new();
        };
        match (name, d.state) {
            ("download-cancel", DownloadState::Active | DownloadState::Paused) => {
                d.state = DownloadState::Cancelled;
                vec![Effect::CancelDownload(id), Effect::Render]
            }
            ("download-pause", DownloadState::Active) => {
                d.state = DownloadState::Paused;
                vec![Effect::PauseDownload(id), Effect::Render]
            }
            ("download-resume", DownloadState::Paused) => {
                d.state = DownloadState::Active;
                vec![Effect::ResumeDownload(id), Effect::Render]
            }
            ("download-open", DownloadState::Done) => vec![Effect::OpenFile(d.path.clone())],
            ("download-show", DownloadState::Done) => vec![Effect::ShowFile(d.path.clone())],
            ("download-remove", state) if state.finished() => {
                self.downloads.retain(|d| d.id != id);
                self.downloads_dirty = true;
                vec![Effect::Render]
            }
            _ => Vec::new(),
        }
    }


    /// Um link que vira download não troca a página. Se a barra já mostrava o endereço do
    /// arquivo, volta ao de antes (senão a sessão salvaria o endereço do arquivo).
    fn undo_download_navigation(&mut self, tab: Id) {
        let Some(t) = self.tab_mut(tab) else { return };
        if !t.loading {
            return;
        }
        t.loading = false;
        t.url = std::mem::take(&mut t.previous);
        t.title = std::mem::take(&mut t.previous_title);
        if t.title.is_empty() {
            t.title = match (t.url.is_empty(), t.private) {
                (true, true) => PRIVATE_TAB_TITLE.to_string(),
                (true, false) => NEW_TAB_TITLE.to_string(),
                (false, _) => url::host(&t.url),
            };
        }
    }

    /// O usuário fechou a janela "Salvar como" sem escolher: não há download, e a aba
    /// continua na página em que estava.
    pub fn download_declined(&mut self, tab: Id) -> Vec<Effect> {
        self.undo_download_navigation(tab);
        vec![Effect::Render]
    }

    /// Um download começou. `id` é escolhido por quem chama (a janela) e identifica o
    /// download nos eventos seguintes.
    pub fn download_started(
        &mut self,
        id: u32,
        tab: Id,
        url: &str,
        path: &str,
        total: u64,
    ) -> Vec<Effect> {
        if self.downloads.iter().any(|d| d.id == id) {
            return Vec::new();
        }
        let private = self.tab(tab).is_some_and(|t| t.private);
        self.undo_download_navigation(tab);
        let name = match file_name(path) {
            "" => "arquivo",
            name => name,
        };
        self.downloads.push(Download {
            id,
            tab,
            name: name.to_string(),
            path: path.to_string(),
            url: url.to_string(),
            received: 0,
            total,
            state: DownloadState::Active,
            private,
            note: String::new(),
        });
        // A lista não cresce sem limite: sai o concluído mais antigo.
        while self.downloads.len() > 100 {
            match self.downloads.iter().position(|d| d.state.finished()) {
                Some(i) => {
                    self.downloads.remove(i);
                    self.downloads_dirty = true;
                }
                None => break,
            }
        }
        vec![Effect::Render]
    }

    pub fn download_progress(&mut self, id: u32, received: u64, total: u64) -> Vec<Effect> {
        let Some(d) = self
            .downloads
            .iter_mut()
            .find(|d| d.id == id && d.state == DownloadState::Active)
        else {
            return Vec::new();
        };
        d.received = received;
        if total > 0 {
            d.total = total;
        }
        vec![Effect::Render]
    }

    /// O WebView2 avisou que o estado mudou. Concluído, falho e cancelado não mudam mais.
    pub fn download_state(&mut self, id: u32, state: DownloadState) -> Vec<Effect> {
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else {
            return Vec::new();
        };
        if d.state.finished() {
            return Vec::new();
        }
        d.state = state;
        if state == DownloadState::Done {
            if d.total == 0 {
                d.total = d.received;
            } else {
                d.received = d.total;
            }
            self.downloads_dirty = true;
        }
        vec![Effect::Render]
    }

    /// O download falhou. `note` explica o motivo (pode ser vazio) e aparece no painel.
    pub fn download_failed(&mut self, id: u32, note: &str) -> Vec<Effect> {
        let effects = self.download_state(id, DownloadState::Failed);
        if !effects.is_empty() {
            if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                d.note = crate::text::one_line(note);
            }
        }
        effects
    }

    /// Download em andamento ou pausado nesta aba? Fechar a página o derrubaria.
    fn downloading(&self, tab: Id) -> bool {
        self.downloads
            .iter()
            .any(|d| d.tab == tab && !d.state.finished())
    }

    // ----- eventos vindos das páginas -----

    /// A página principal começou a ir para `url` (clique, redirecionamento, etc).
    pub fn navigating(&mut self, id: Id, url: &str) -> Vec<Effect> {
        if self.upgraded.get(&id).is_some_and(|(secure, _)| secure != url) {
            self.upgraded.remove(&id);
        }
        if self.picking.as_ref().is_some_and(|(tab, _)| *tab == id) {
            self.picking = None;
        }
        self.pip_leave(id);
        let wanted = self.store.zoom_for(&url::host(url));
        match self.tab_mut(id) {
            Some(t) if is_web(url) => {
                if !t.loading {
                    t.previous = t.url.clone();
                    t.previous_title = t.title.clone();
                }
                if t.url != url {
                    t.title = url::host(url);
                    t.url = url.to_string();
                }
                t.loading = true;
                t.blocked = 0;
                let mut effects = Vec::new();
                // Cada site com o seu zoom. Aba anônima mantém o que a aba já tem.
                if !t.private && t.zoom != wanted {
                    t.zoom = wanted;
                    effects.push(Effect::SetZoom { id, percent: wanted });
                }
                effects.push(Effect::Render);
                effects
            }
            _ => Vec::new(),
        }
    }

    /// Uma página tentou ir para um endereço `http://` e o modo "só HTTPS" mandou abrir o
    /// `https://` no lugar (a janela cancelou o pedido original).
    pub fn retarget(&mut self, id: Id, secure: &str) -> Vec<Effect> {
        let Some(rest) = secure.strip_prefix("https://") else {
            return Vec::new();
        };
        if !self.store.config.https_only || self.tab(id).is_none() {
            return Vec::new();
        }
        let original = format!("http://{rest}");
        self.upgraded.insert(id, (secure.to_string(), original));
        let Some(tab) = self.tab_mut(id) else {
            return Vec::new();
        };
        if !tab.loading {
            tab.previous = tab.url.clone();
            tab.previous_title = tab.title.clone();
        }
        tab.title = url::host(secure);
        tab.url = secure.to_string();
        tab.loading = true;
        vec![
            Effect::Load {
                id,
                url: secure.to_string(),
            },
            Effect::Render,
        ]
    }

    /// A página principal terminou de carregar (`ok`) ou falhou. Se era uma versão segura que o
    /// modo "só HTTPS" escolheu e ela falhou, a aba mostra o aviso com a opção de abrir sem segurança.
    pub fn navigation_done(&mut self, id: Id, ok: bool) -> Vec<Effect> {
        let Some((secure, plain)) = self.upgraded.get(&id).cloned() else {
            return Vec::new();
        };
        if ok {
            self.upgraded.remove(&id);
            return Vec::new();
        }
        self.upgraded.remove(&id);
        let Some(tab) = self.tab_mut(id) else {
            return Vec::new();
        };
        if tab.url != secure {
            return Vec::new();
        }
        tab.loading = false;
        let host = url::host(&secure);
        tab.title = host.clone();
        vec![
            Effect::ShowPage {
                id,
                html: privacy::insecure_notice(&plain, &host),
            },
            Effect::Render,
        ]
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
        let mut effects = vec![Effect::Cosmetic(id), Effect::Render];
        // a busca aberta vale para a página nova também
        if id == self.active && self.find.open && !self.find.text.is_empty() {
            effects.extend(self.start_find());
        }
        effects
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
        let effects = self.open_tab(url, private, now);
        // o link aberto de uma aba de grupo fica no mesmo grupo
        let opened = self.active;
        self.join_group_of(opener, opened);
        effects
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
                    && !self.in_split(t.id)
                    && now.saturating_sub(t.idle_since) >= limit
                    && !self.downloading(t.id)
            })
            .map(|t| t.id)
            .collect()
    }

    pub fn put_to_sleep(&mut self, id: Id) -> Vec<Effect> {
        if id == self.active || self.in_split(id) || self.downloading(id) {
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
        let extra = if self.find.open { FIND_HEIGHT } else { 0.0 }
            + if self.context != Context::None {
                view::CONTEXT_HEIGHT
            } else {
                0.0
            };
        let px = |v: f64| ((v * scale).round() as u32).min(height);
        // "Página para celular": a página fica com a largura de um celular, no meio; a barra cobre a
        // janela toda para pintar o fundo dos lados (como com as abas na vertical)
        let phone = self.split.is_none() && self.tab(self.active).is_some_and(|t| t.mobile);
        let fit = |area: Area| if phone { view::phone_area(area, scale) } else { area };
        if self.store.config.vertical_tabs {
            // A barra cobre a janela inteira (coluna de abas à esquerda, endereço em cima) e
            // as páginas ficam por cima dela, na parte que sobra.
            let left = ((view::SIDEBAR_WIDTH * scale).round() as u32).min(width);
            let top = px(view::VERTICAL_BAR_HEIGHT + extra);
            return (
                Some(full),
                Some(fit(Area {
                    x: left,
                    y: top,
                    width: width - left,
                    height: height - top,
                })),
            );
        }
        let bar = px(TOOLBAR_HEIGHT + extra);
        (
            Some(if phone {
                full
            } else {
                Area {
                    height: bar,
                    ..full
                }
            }),
            Some(fit(Area {
                y: bar,
                height: height - bar,
                ..full
            })),
        )
    }

    /// Tudo o que a barra precisa para se desenhar.
    pub fn state_json(&self) -> String {
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|t| {
                format!(
                    "{{\"id\":{},\"title\":{},\"private\":{},\"loading\":{},\"asleep\":{},\"group\":{},\"home\":{}}}",
                    t.id,
                    json(&t.title),
                    t.private,
                    t.loading,
                    !t.awake,
                    t.group,
                    t.url.is_empty() && !t.private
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
        let groups: Vec<String> = self
            .groups
            .iter()
            .map(|g| groups::group_json(g, self.tabs.iter().filter(|t| t.group == g.id).count()))
            .collect();
        let ext_list: Vec<String> = self
            .ext_list
            .iter()
            .map(|e| {
                format!(
                    "{{\"dir\":{},\"name\":{},\"version\":{},\"desc\":{},\"on\":{},\"options\":{},\"popup\":{},\"all\":{}}}",
                    json(&e.dir),
                    json(&e.name),
                    json(&e.version),
                    json(&e.description),
                    !config.extensions_off.contains(&e.dir),
                    !e.options.is_empty(),
                    !e.popup.is_empty(),
                    e.all_sites
                )
            })
            .collect();
        let downloads: Vec<String> = self.downloads.iter().map(download_json).collect();
        let downloading = self.downloads.iter().filter(|d| !d.state.finished()).count();
        format!(
            "{{\"tabs\":[{}],\"active\":{},\"url\":{},\"canBack\":{},\"canForward\":{},\
             \"loading\":{},\"private\":{},\"blocked\":{},\"shieldOn\":{},\"adblock\":{},\
             \"bookmarked\":{},\"panel\":{},\"items\":[{}],\"search\":{},\"engines\":[{}],\
             \"restore\":{},\"sleep\":{},\"rules\":{},\"downloads\":[{}],\"dlActive\":{},\"askDownload\":{},\"find\":{{\"open\":{},\"text\":{},\"case\":{},\"index\":{},\"count\":{}}},\"zoom\":{},\"notice\":{},\"autoLists\":{},\"listsBusy\":{},\"listsNote\":{},\"groups\":[{}],\"context\":{},\"vertical\":{},\"split\":[{}],\"blockNotifications\":{},\"popupGuard\":{},\"stripTracking\":{},\"httpsOnly\":{},\"clearOnExit\":{},\"extraLists\":{},\"autoUpdate\":{},\"lowMemory\":{},\"defaultState\":{},\"defaultBusy\":{},\"defaultNote\":{},\"myFilters\":{},\"picking\":{},\"extensions\":{},\"extStarted\":{},\"extBusy\":{},\"extNote\":{},\"extList\":[{}],\"pip\":{},\"update\":{}{}}}",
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
            downloads.join(","),
            downloading,
            config.ask_download,
            self.find.open,
            json(&self.find.text),
            self.find.case_sensitive,
            self.find.index,
            self.find.count,
            tab.map_or(100, |t| t.zoom),
            json(&self.notice),
            config.auto_lists,
            self.lists_busy,
            json(&self.lists_note),
            groups.join(","),
            self.context.json(),
            config.vertical_tabs,
            self.split.map_or(String::new(), |(l, r)| format!("{l},{r}")),
            config.block_notifications,
            config.popup_guard,
            config.strip_tracking,
            config.https_only,
            config.clear_on_exit,
            config.extra_lists,
            config.auto_update,
            config.low_memory,
            self.default_state,
            self.default_busy,
            json(&self.default_note),
            self.store.my_filters.len(),
            self.picking.is_some(),
            config.extensions,
            self.ext_started,
            self.ext_busy,
            json(&self.ext_note),
            ext_list.join(","),
            self.pip.json(),
            self.update.json(),
            self.state_tail(),
        )
    }

    /// Campos do fim do estado (guardados à parte para a lista acima não crescer sem fim).
    fn state_tail(&self) -> String {
        let config = &self.store.config;
        let hidden: Vec<String> = config.hidden_buttons.iter().map(|b| format!("\"{b}\"")).collect();
        let languages: Vec<String> = crate::translate::LANGUAGES
            .iter()
            .map(|(code, name)| format!("[{},{}]", json(code), json(name)))
            .collect();
        let translated = self
            .tab(self.active)
            .is_some_and(|t| crate::translate::is_translated(&t.url));
        format!(
            ",\"adSlots\":{},\"hiddenButtons\":[{}],\"translateLang\":{},\"languages\":[{}],\"translated\":{},\"nativeTitlebar\":{},\"phone\":{}",
            config.ad_slots,
            hidden.join(","),
            json(&config.translate_lang),
            languages.join(","),
            translated,
            config.native_titlebar,
            self.tab(self.active).is_some_and(|t| t.mobile)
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
                    format!(
                        "<a href=\"{}\"><i>{}</i><span>{}</span></a>",
                        html(&e.url),
                        html(&initial_of(e)),
                        html(label)
                    )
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
        let groups = self.groups_text();
        if groups != self.groups_saved {
            self.store.save_groups(&groups);
            self.groups_saved = groups;
        }
        if self.downloads_dirty {
            self.downloads_dirty = false;
            let saved: Vec<Saved> = self
                .downloads
                .iter()
                .filter(|d| d.state == DownloadState::Done && !d.private)
                .map(|d| Saved {
                    name: d.name.clone(),
                    path: d.path.clone(),
                    size: d.total,
                })
                .collect();
            self.store.save_downloads(&saved);
        }
    }
}

/// A letra que vai no quadradinho do favorito na página inicial: a primeira letra ou número do
/// título (ou do nome do site, quando não há título), em maiúscula.
fn initial_of(e: &Entry) -> String {
    let host = url::host(&e.url);
    let site = host.strip_prefix("www.").unwrap_or(&host);
    [e.title.as_str(), site]
        .iter()
        .find_map(|text| text.chars().find(|c| c.is_alphanumeric()))
        .map_or_else(|| "·".to_string(), |c| c.to_uppercase().collect())
}

fn entry_json(e: &Entry) -> String {
    format!("{{\"url\":{},\"title\":{}}}", json(&e.url), json(&e.title))
}

/// O endereço de origem não vai para a barra: ela só precisa do que mostra.
fn download_json(d: &Download) -> String {
    format!(
        "{{\"id\":{},\"name\":{},\"path\":{},\"received\":{},\"total\":{},\"state\":{},\"private\":{},\"note\":{}}}",
        d.id,
        json(&d.name),
        json(&d.path),
        d.received,
        d.total,
        json(d.state.name()),
        d.private,
        json(&d.note)
    )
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
        // fechar a última aba não fecha o navegador: volta para o Início, com uma aba nova em branco
        let fx = b.command("close", 8);
        assert!(!fx.contains(&Effect::Quit));
        assert_eq!(b.tabs.len(), 1);
        let home = &b.tabs[0];
        assert!(home.url.is_empty() && home.title == "Início" && home.awake && !home.private);
        assert_eq!(b.active, home.id);
        let (created, loaded) = (
            fx.iter().any(|e| matches!(e, Effect::Create { id, private: false } if *id == home.id)),
            fx.iter().any(|e| matches!(e, Effect::Load { id, url } if *id == home.id && url.is_empty())),
        );
        assert!(created && loaded && fx.contains(&Effect::Show(home.id)) && fx.contains(&Effect::FocusAddress));
        // e quem manda fechar a janela continua fechando
        assert!(b.command("win-close", 9).contains(&Effect::Quit));
    }

    #[test]
    fn the_home_tab_is_marked_and_closing_the_last_private_tab_goes_home_not_private() {
        let mut b = started();
        // a aba em branco é o Início (com a casinha); uma página da internet e uma aba anônima não
        let home = b.active;
        assert_eq!(b.tab(home).unwrap().title, "Início");
        assert!(b.state_json().contains(&format!("\"id\":{home},\"title\":\"Início\"")));
        assert!(b.state_json().contains("\"group\":0,\"home\":true"));
        b.command("go\texemplo.com", 1);
        assert!(b.state_json().contains("\"home\":false") && !b.state_json().contains("\"home\":true"));
        b.command("home", 2);
        assert!(b.state_json().contains("\"home\":true"), "a casinha leva ao Início");
        b.command("private", 3);
        assert!(b.state_json().contains("\"home\":true") && b.state_json().contains("\"home\":false"));
        // fechar as duas: sobra um Início comum (nunca anônimo), o navegador segue aberto
        b.command("close", 4);
        let fx = b.command("close", 5);
        assert!(!fx.contains(&Effect::Quit));
        assert_eq!(b.tabs.len(), 1);
        assert!(!b.tabs[0].private && b.tabs[0].url.is_empty());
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
        assert!(b.sleep_candidates(100 + 9 * 60).is_empty());
        assert_eq!(b.sleep_candidates(100 + 10 * 60), vec![1]);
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
        let fx = b.command("shield", 2);
        assert!(fx.contains(&Effect::Reload(1)));
        // o script dos remendos é trocado *antes* de recarregar a página
        let at = |e: &Effect| fx.iter().position(|x| x == e).unwrap();
        assert!(at(&Effect::RefreshScriptlets) < at(&Effect::Reload(1)));
        assert!(!blocks(&b));
        assert!(b.shield.borrow().cosmetic_script("https://jornal.com").is_none());
        assert!(b.shield.borrow().cosmetic_script("https://outro.com").is_some());
        b.command("shield", 3);
        assert!(blocks(&b));
        let fx = b.command("adblock", 4);
        assert!(fx.contains(&Effect::RefreshScriptlets));
        assert!(!blocks(&b));
    }

    #[test]
    fn list_updates_report_and_persist_the_switch() {
        let mut b = started();
        let state = |b: &Browser| b.state_json();
        assert!(state(&b).contains("\"autoLists\":true") && state(&b).contains("\"listsBusy\":false"));
        // pedido do usuário
        let fx = b.command("update-lists", 1);
        assert_eq!(fx, vec![Effect::UpdateLists, Effect::Render]);
        assert!(state(&b).contains("\"listsBusy\":true") && state(&b).contains("Baixando as listas"));
        assert!(b.command("update-lists", 2).is_empty(), "um pedido de cada vez");
        // terminou com novidades: troca os remendos e mostra o resumo
        let fx = b.lists_done(3, 1, 123_456, true);
        assert!(fx.contains(&Effect::RefreshScriptlets));
        assert_eq!(b.lists_note, "3 listas atualizadas. 123.456 regras ativas.");
        assert!(state(&b).contains("\"listsBusy\":false"));
        b.lists_done(1, 0, 999, true);
        assert_eq!(b.lists_note, "1 lista atualizada. 999 regras ativas.");
        // falhou / nada a fazer: só quando o usuário pediu
        b.lists_done(0, 2, 5, true);
        assert!(b.lists_note.starts_with("Não consegui baixar"));
        b.lists_done(0, 0, 5, true);
        assert_eq!(b.lists_note, "Nada para atualizar.");
        b.lists_done(0, 3, 5, false);
        assert_eq!(b.lists_note, "Nada para atualizar.", "rodada automática que falha não incomoda");
        // a chave liga/desliga e vai para o disco
        b.command("auto-lists\t0", 3);
        assert!(!b.store.config.auto_lists && state(&b).contains("\"autoLists\":false"));
        let saved = b.store.config.serialize();
        assert!(!crate::store::Config::parse(&saved).auto_lists);
        assert!(crate::store::Config::parse("busca=google\n").auto_lists, "padrão: ligado");
    }

    #[test]
    fn thousands_are_grouped_the_brazilian_way() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1.000");
        assert_eq!(group_thousands(1234567), "1.234.567");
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

    const FILE: &str = "C:\\Users\\ana\\Downloads\\relatório.pdf";

    /// Abre um site e depois um link que vira download.
    fn with_download() -> Browser {
        let mut b = started();
        b.command("go\tsite.com", 1);
        b.navigating(1, "https://site.com/");
        b.loaded(1);
        b.title_changed(1, "Meu site");
        b.command("go\tsite.com/arquivo.pdf", 2);
        b.navigating(1, "https://site.com/arquivo.pdf");
        b.download_started(1, 1, "https://site.com/arquivo.pdf", FILE, 1000);
        b
    }

    #[test]
    fn download_lifecycle() {
        let mut b = with_download();
        let d = &b.downloads[0];
        assert_eq!((d.name.as_str(), d.state, d.total), ("relatório.pdf", DownloadState::Active, 1000));
        assert!(b.state_json().contains("\"dlActive\":1"));

        assert!(!b.download_progress(1, 400, 1000).is_empty());
        assert_eq!(b.downloads[0].received, 400);
        // tamanho desconhecido no começo, informado depois
        b.download_started(2, 1, "https://site.com/b.bin", "C:\\D\\b.bin", 0);
        b.download_progress(2, 10, 0);
        assert_eq!(b.downloads[1].total, 0);
        b.download_progress(2, 20, 80);
        assert_eq!(b.downloads[1].total, 80);

        b.download_state(1, DownloadState::Done);
        let d = &b.downloads[0];
        assert_eq!((d.state, d.received, d.total), (DownloadState::Done, 1000, 1000));
        assert!(b.state_json().contains("\"dlActive\":1"), "só o segundo continua ativo");

        // sem tamanho informado, o total passa a ser o que foi recebido
        b.download_progress(2, 77, 0);
        b.download_state(2, DownloadState::Done);
        assert_eq!((b.downloads[1].total, b.downloads[1].received), (80, 80));
        assert!(b.state_json().contains("\"dlActive\":0"));
    }

    #[test]
    fn failures_explain_themselves() {
        let mut b = with_download();
        assert!(!b.download_failed(1, "sem espaço no disco").is_empty());
        assert_eq!((b.downloads[0].state, b.downloads[0].note.as_str()), (DownloadState::Failed, "sem espaço no disco"));
        assert!(b.state_json().contains("\"note\":\"sem espaço no disco\""));
        // já terminado: o motivo não é trocado
        assert!(b.download_failed(1, "outro motivo").is_empty());
        assert_eq!(b.downloads[0].note, "sem espaço no disco");
        let mut b = with_download();
        b.download_state(1, DownloadState::Done);
        assert!(b.download_failed(1, "tarde demais").is_empty());
        assert_eq!(b.downloads[0].state, DownloadState::Done);
        // o motivo vem de fora: nunca quebra o JSON nem a linha
        let mut b = with_download();
        b.download_failed(1, "a\"b\n</script>");
        assert!(!b.state_json().contains("</script>"));
    }

    #[test]
    fn follows_the_files_and_ignores_unknown_ones() {
        let mut b = with_download();
        assert!(b.download_progress(99, 1, 1).is_empty());
        assert!(b.download_state(99, DownloadState::Done).is_empty());
        // o mesmo número não cria um segundo registro
        assert!(b.download_started(1, 1, "https://x/", "C:\\D\\x", 1).is_empty());
        assert_eq!(b.downloads.len(), 1);
        // concluído não volta a andar
        b.download_state(1, DownloadState::Done);
        assert!(b.download_state(1, DownloadState::Active).is_empty());
        assert!(b.download_progress(1, 5, 1000).is_empty());
        assert_eq!(b.downloads[0].state, DownloadState::Done);
    }

    #[test]
    fn link_that_becomes_a_download_keeps_the_page() {
        let b = with_download();
        let t = b.tab(1).unwrap();
        assert_eq!((t.url.as_str(), t.title.as_str(), t.loading), ("https://site.com/", "Meu site", false));
        // nem a barra nem a sessão salva ficam com o endereço do arquivo
        assert!(b.tabs.iter().all(|t| !t.url.contains("arquivo.pdf")));
        assert!(!b.state_json().contains("\"url\":\"https://site.com/arquivo.pdf\""));

        // numa aba nova, volta a ser "Nova aba"
        let mut b = started();
        b.command("go\tsite.com/arquivo.pdf", 1);
        b.navigating(1, "https://site.com/arquivo.pdf");
        b.download_started(1, 1, "https://site.com/arquivo.pdf", FILE, 5);
        let t = b.tab(1).unwrap();
        assert_eq!((t.url.as_str(), t.title.as_str(), t.loading), ("", "Início", false));

        // uma página que não estava carregando não é mexida
        let mut b = started();
        b.command("go\ta.com", 1);
        b.navigating(1, "https://a.com/");
        b.loaded(1);
        b.download_started(1, 1, "https://cdn.a.com/x.zip", "C:\\D\\x.zip", 5);
        assert_eq!(b.tab(1).unwrap().url, "https://a.com/");
    }

    fn site(b: &mut Browser, url: &str) {
        b.command(&format!("go\t{url}"), 1);
        b.navigating(b.active, &format!("https://{url}/"));
        b.loaded(b.active);
    }

    #[test]
    fn find_opens_searches_steps_and_closes() {
        let mut b = started();
        site(&mut b, "a.com");
        let effects = b.command("find", 2);
        assert!(effects.contains(&Effect::FocusFind) && effects.contains(&Effect::Layout));
        assert!(b.state_json().contains("\"find\":{\"open\":true"));
        // a página perde a altura da barra de busca
        let (_, page) = b.layout(1000, 800, 1.0);
        assert_eq!(page.unwrap().y, (TOOLBAR_HEIGHT + FIND_HEIGHT) as u32);

        let effects = b.command("find-text\tolá mundo", 3);
        assert!(effects.contains(&Effect::FindStart { id: 1, text: "olá mundo".into(), case_sensitive: false }));
        assert_eq!(b.find.count, -1);
        b.find_result(1, 1, 7);
        let json = b.state_json();
        assert!(json.contains("\"index\":1,\"count\":7"), "{json}");

        assert_eq!(b.command("find-next", 4), vec![Effect::FindStep { id: 1, forward: true }]);
        assert_eq!(b.command("find-prev", 5), vec![Effect::FindStep { id: 1, forward: false }]);
        let effects = b.command("find-case\t1", 6);
        assert!(effects.contains(&Effect::FindStart { id: 1, text: "olá mundo".into(), case_sensitive: true }));

        // texto vazio limpa os destaques
        let effects = b.command("find-text\t", 7);
        assert!(effects.contains(&Effect::FindStop(1)));
        assert!(b.command("find-next", 8).is_empty());

        let effects = b.command("find-close", 9);
        assert!(effects.contains(&Effect::FindStop(1)) && effects.contains(&Effect::FocusPage(1)));
        assert!(!b.find.open);
        let (_, page) = b.layout(1000, 800, 1.0);
        assert_eq!(page.unwrap().y, TOOLBAR_HEIGHT as u32);
        // fechada: não faz nada, e comandos de busca são ignorados
        assert!(b.command("find-close", 10).is_empty());
        assert!(b.command("find-text\tx", 11).is_empty());
        assert!(b.command("find-next", 12).is_empty());
    }

    #[test]
    fn find_ends_when_the_context_changes_and_repeats_on_new_pages() {
        let mut b = started();
        site(&mut b, "a.com");
        b.command("find", 2);
        b.command("find-text\tabc", 3);
        // página nova carregada: a busca é refeita
        let effects = b.loaded(1);
        assert!(effects.iter().any(|e| matches!(e, Effect::FindStart { .. })));
        // trocar de aba fecha a busca da aba anterior
        let effects = b.command("new", 4);
        assert!(effects.contains(&Effect::FindStop(1)));
        assert!(!b.find.open);
        // reabrir lembra o último texto e busca de novo
        b.command("select\t1", 5);
        let effects = b.command("find", 6);
        assert!(effects.iter().any(|e| matches!(e, Effect::FindStart { text, .. } if text == "abc")));
        // abrir um painel fecha a busca
        let effects = b.command("panel\thistory", 7);
        assert!(effects.contains(&Effect::FindStop(1)));
        assert!(b.command("find", 8).is_empty(), "com painel aberto não há busca");
        // resultados de outra aba são ignorados
        b.command("panel\thistory", 9);
        b.command("find", 10);
        assert!(b.find_result(99, 1, 5).is_empty());
    }

    #[test]
    fn search_text_stays_one_short_line() {
        let mut b = started();
        site(&mut b, "a.com");
        b.command("find", 2);
        b.command(&format!("find-text\t{}", "x".repeat(500)), 3);
        assert_eq!(b.find.text.len(), 200);
        let json = b.state_json();
        assert!(!json.contains('\n'));
    }

    #[test]
    fn zoom_is_kept_per_site() {
        let mut b = started();
        site(&mut b, "a.com");
        assert!(b.state_json().contains("\"zoom\":100"));
        let effects = b.command("zoom\tin", 2);
        assert!(effects.contains(&Effect::SetZoom { id: 1, percent: 110 }));
        b.command("zoom\tin", 3);
        assert_eq!(b.tab(1).unwrap().zoom, 125);
        assert_eq!(b.store.zoom_for("a.com"), 125);
        assert!(b.state_json().contains("\"zoom\":125"));

        // outro site: volta a 100% (o WebView2 guardaria o 125% da página anterior)
        b.command("go\tb.com", 4);
        let effects = b.navigating(1, "https://b.com/");
        assert!(effects.contains(&Effect::SetZoom { id: 1, percent: 100 }));
        assert_eq!(b.store.zoom_for("b.com"), 100);
        // voltar ao primeiro: o zoom dele é aplicado de novo
        let effects = b.navigating(1, "https://a.com/");
        assert!(effects.contains(&Effect::SetZoom { id: 1, percent: 125 }));
        // navegar dentro do mesmo site não mexe no zoom
        b.loaded(1);
        let effects = b.navigating(1, "https://a.com/outra");
        assert!(!effects.iter().any(|e| matches!(e, Effect::SetZoom { .. })));

        // Ctrl + roda do mouse (evento do WebView2) também fica guardado
        b.zoom_changed(1, 175);
        assert_eq!(b.store.zoom_for("a.com"), 175);
        // o mesmo valor de novo não faz nada (o eco do que o próprio navegador aplicou)
        assert!(b.zoom_changed(1, 175).is_empty());
        // zerar apaga a entrada
        let effects = b.command("zoom\treset", 5);
        assert!(effects.contains(&Effect::SetZoom { id: 1, percent: 100 }));
        assert!(b.store.zoom.is_empty());
        // limites
        for _ in 0..30 {
            b.command("zoom\tin", 6);
        }
        assert_eq!(b.tab(1).unwrap().zoom, 500);
        assert!(b.command("zoom\tin", 7).is_empty());
    }

    #[test]
    fn private_tabs_do_not_remember_zoom() {
        let mut b = started();
        b.command("private", 1);
        let id = b.active;
        b.command("go\tsecreto.com", 2);
        b.navigating(id, "https://secreto.com/");
        b.command("zoom\tin", 3);
        assert_eq!(b.tab(id).unwrap().zoom, 110);
        assert!(b.store.zoom.is_empty() && !b.store.zoom_changed);
        // numa aba anônima, trocar de site não reaplica zoom nenhum
        let effects = b.navigating(id, "https://outro.com/");
        assert!(!effects.iter().any(|e| matches!(e, Effect::SetZoom { .. })));
        // a página "Nova aba" não tem zoom
        b.command("new", 4);
        assert!(b.command("zoom\tin", 5).is_empty());
    }

    #[test]
    fn a_page_woken_from_sleep_gets_its_site_zoom_again() {
        let mut b = started();
        site(&mut b, "a.com");
        b.command("zoom\tin", 2);
        b.command("new", 3);
        b.put_to_sleep(1);
        b.command("select\t1", 4);
        assert_eq!(b.tab(1).unwrap().zoom, 100, "página nova começa em 100%");
        let effects = b.navigating(1, "https://a.com/");
        assert!(effects.contains(&Effect::SetZoom { id: 1, percent: 110 }));
    }

    #[test]
    fn finished_downloads_are_kept_for_next_time() {
        let dir = std::env::temp_dir().join(format!("pluma-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let shield = || Shield::new(crate::adblock::Engine::new());
        let mut b = Browser::new(Store::load(dir.clone()), shield());
        b.command("new", 1);
        b.download_started(1, 1, "https://x.com/a.pdf", "C:\\D\\a.pdf", 100);
        b.download_started(2, 1, "https://x.com/b.zip", "C:\\D\\b.zip", 100);
        b.download_started(3, 1, "https://x.com/c.zip", "C:\\D\\c.zip", 100);
        b.download_state(1, DownloadState::Done);
        b.download_state(2, DownloadState::Failed);
        // o 3 continua baixando: nada de guardar o que não terminou
        b.save();

        let b2 = Browser::new(Store::load(dir.clone()), shield());
        assert_eq!(b2.downloads.len(), 1);
        let d = &b2.downloads[0];
        assert_eq!((d.name.as_str(), d.state, d.total), ("a.pdf", DownloadState::Done, 100));
        assert_eq!(b2.download_id_floor(), 1);
        // abrir e mostrar funcionam com o caminho guardado
        let mut b2 = b2;
        assert_eq!(b2.command("download-open\t1", 2), vec![Effect::OpenFile("C:\\D\\a.pdf".into())]);
        // remover apaga também do arquivo
        b2.command("download-remove\t1", 3);
        b2.save();
        assert!(Browser::new(Store::load(dir.clone()), shield()).downloads.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn private_downloads_are_never_saved() {
        let dir = std::env::temp_dir().join(format!("pluma-keep2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut b = Browser::new(Store::load(dir.clone()), Shield::new(crate::adblock::Engine::new()));
        b.command("private", 1);
        b.download_started(1, b.active, "https://x.com/s.pdf", "C:\\D\\segredo.pdf", 5);
        b.download_state(1, DownloadState::Done);
        b.save();
        let text = std::fs::read_to_string(dir.join("downloads.tsv")).unwrap_or_default();
        assert!(!text.contains("segredo"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn importing_bookmarks_merges_without_duplicates_and_explains_the_result() {
        let mut b = started();
        b.store.toggle_bookmark("https://jornal.com/", "Meu jornal");
        b.store.bookmarks_changed = false;
        let chrome = r#"{"roots":{"bookmark_bar":{"children":[
            {"type":"url","name":"Jornal","url":"https://jornal.com/"},
            {"type":"url","name":"Novo","url":"https://novo.com/"},
            {"type":"url","name":"Mau","url":"javascript:alert(1)"}]}}}"#;

        let effects = b.command("import\tchrome", 1);
        assert_eq!(effects, vec![Effect::ImportBookmarks("chrome".into()), Effect::Render]);
        b.import_files("chrome", &[chrome.to_string()]);
        assert_eq!(b.store.bookmarks.len(), 2);
        assert_eq!(b.store.bookmarks[0].title, "Meu jornal", "o que já existia não é trocado");
        assert!(b.store.bookmarks_changed);
        assert_eq!(b.notice, "1 favorito importado do Chrome.");
        assert!(b.state_json().contains("1 favorito importado do Chrome."));

        // de novo: nada de novo
        b.store.bookmarks_changed = false;
        b.import_files("chrome", &[chrome.to_string()]);
        assert_eq!(b.notice, "Os 2 favoritos do Chrome já estavam aqui.");
        assert!(!b.store.bookmarks_changed);

        b.import_files("edge", &[]);
        assert_eq!(b.notice, "Não encontrei favoritos do Edge neste computador.");
        b.import_files("brave", &["isto não é json".into()]);
        assert_eq!(b.notice, "Nenhum favorito encontrado no Brave.");
        b.import_files("html", &[]);
        assert_eq!(b.notice, "Não consegui ler esse arquivo.");
        b.import_files("html", &["<A HREF=\"https://a.com/\">A</A><A HREF=\"https://b.com/\">B</A>".into()]);
        assert_eq!(b.notice, "2 favoritos importados do arquivo.");

        // o aviso some quando se muda de painel
        b.command("panel\tbookmarks", 2);
        assert_eq!(b.notice, "");
    }

    #[test]
    fn only_known_import_sources_are_accepted() {
        let mut b = started();
        for bad in ["", "html2", "../../x", "C:\\Users", "chrome\tedge", "CHROME"] {
            assert!(b.command(&format!("import\t{bad}"), 1).is_empty(), "{bad:?}");
            assert!(b.import_files(bad, &["x".into()]).is_empty());
        }
        assert!(b.store.bookmarks.is_empty());
        for good in ["chrome", "edge", "brave", "vivaldi", "opera", "html"] {
            assert!(!b.command(&format!("import\t{good}"), 1).is_empty());
        }
    }

    #[test]
    fn imported_titles_cannot_break_the_toolbar_data() {
        let mut b = started();
        let hostile = r#"{"roots":{"x":{"children":[{"type":"url","name":"</script><img src=x onerror=alert(1)>\n\t","url":"https://a.com/\"x"}]}}}"#;
        b.import_files("chrome", &[hostile.to_string()]);
        b.command("panel\tbookmarks", 1);
        let json = b.state_json();
        assert!(!json.contains('\n'));
        // as aspas e o resto vêm escapados dentro do JSON (a barra só usa textContent)
        assert!(json.contains("\\\"x"));
    }

    #[test]
    fn asking_where_to_save_is_a_setting_that_survives_restarts() {
        let mut b = started();
        assert!(b.state_json().contains("\"askDownload\":false"));
        b.command("ask-download\t1", 1);
        assert!(b.state_json().contains("\"askDownload\":true"));
        assert!(b.store.config_changed);
        let saved = b.store.config.serialize();
        assert!(crate::store::Config::parse(&saved).ask_download);
        b.command("ask-download\t0", 2);
        assert!(!b.store.config.ask_download);
        // arquivo antigo, sem a linha nova: continua desligado
        assert!(!crate::store::Config::parse("busca=google\n").ask_download);
    }

    #[test]
    fn closing_the_save_dialog_leaves_the_page_alone() {
        let mut b = started();
        b.command("go\tsite.com", 1);
        b.navigating(1, "https://site.com/");
        b.loaded(1);
        b.title_changed(1, "Meu site");
        b.command("go\tsite.com/arquivo.pdf", 2);
        b.navigating(1, "https://site.com/arquivo.pdf");
        assert_eq!(b.tab(1).unwrap().url, "https://site.com/arquivo.pdf");
        let effects = b.download_declined(1);
        assert_eq!(effects, vec![Effect::Render]);
        let t = b.tab(1).unwrap();
        assert_eq!((t.url.as_str(), t.title.as_str(), t.loading), ("https://site.com/", "Meu site", false));
        assert!(b.downloads.is_empty());
        // aba que não existe mais: nada acontece
        assert_eq!(b.download_declined(99), vec![Effect::Render]);
    }

    #[test]
    fn download_buttons_only_work_in_the_right_state() {
        let mut b = with_download();
        // ainda baixando: não abre, não mostra, não remove
        for c in ["download-open", "download-show", "download-remove", "download-resume"] {
            assert!(b.command(&format!("{c}\t1"), 5).is_empty(), "{c}");
        }
        assert_eq!(b.command("download-pause\t1", 5)[0], Effect::PauseDownload(1));
        assert_eq!(b.downloads[0].state, DownloadState::Paused);
        assert!(b.command("download-pause\t1", 5).is_empty(), "já está pausado");
        // pausado, não recebe progresso (um aviso atrasado não pode "desfazer" a pausa)
        assert!(b.download_progress(1, 900, 1000).is_empty());
        assert_eq!(b.command("download-resume\t1", 5)[0], Effect::ResumeDownload(1));
        assert_eq!(b.command("download-cancel\t1", 5)[0], Effect::CancelDownload(1));
        assert_eq!(b.downloads[0].state, DownloadState::Cancelled);
        // o aviso "interrompido" que o WebView2 manda depois do cancelamento não muda nada
        assert!(b.download_state(1, DownloadState::Failed).is_empty());
        assert_eq!(b.downloads[0].state, DownloadState::Cancelled);
        assert!(b.command("download-open\t1", 5).is_empty(), "cancelado não abre");
        assert!(b.command("download-cancel\t1", 5).is_empty());
        assert!(!b.command("download-remove\t1", 5).is_empty());
        assert!(b.downloads.is_empty());
    }

    #[test]
    fn open_and_show_use_the_recorded_path_only() {
        let mut b = with_download();
        b.download_state(1, DownloadState::Done);
        assert_eq!(b.command("download-open\t1", 5), vec![Effect::OpenFile(FILE.into())]);
        assert_eq!(b.command("download-show\t1", 5), vec![Effect::ShowFile(FILE.into())]);
        // um "caminho" mandado pela barra no lugar do número não faz nada
        assert!(b.command("download-open\tC:\\Windows\\system32\\cmd.exe", 5).is_empty());
        assert!(b.command("download-open\t", 5).is_empty());
        assert!(b.command("download-open\t-1", 5).is_empty());
        assert!(b.command("download-open\t7", 5).is_empty());
    }

    #[test]
    fn clearing_the_list_keeps_what_is_still_downloading() {
        let mut b = with_download();
        b.download_started(2, 1, "https://x/b", "C:\\D\\b", 1);
        b.download_started(3, 1, "https://x/c", "C:\\D\\c", 1);
        b.download_state(1, DownloadState::Done);
        b.download_state(3, DownloadState::Failed);
        b.command("download-clear", 6);
        let left: Vec<u32> = b.downloads.iter().map(|d| d.id).collect();
        assert_eq!(left, vec![2]);
    }

    #[test]
    fn tabs_with_downloads_never_sleep_and_closing_interrupts_them() {
        let mut b = with_download();
        b.command("new", 10);
        b.tabs.iter_mut().for_each(|t| t.idle_since = 0);
        let limit = b.store.config.sleep_minutes * 60 + 1;
        assert!(b.sleep_candidates(limit).is_empty(), "aba 1 está baixando");
        assert!(b.put_to_sleep(1).is_empty());
        b.download_state(1, DownloadState::Done);
        assert_eq!(b.sleep_candidates(limit), vec![1]);

        // fechar a aba que baixa interrompe o download
        let mut b = with_download();
        b.command("new", 10);
        b.command("close\t1", 11);
        assert_eq!(b.downloads[0].state, DownloadState::Failed);
    }

    #[test]
    fn private_downloads_are_marked_and_names_are_escaped() {
        let mut b = started();
        b.command("private", 1);
        let tab = b.active;
        b.download_started(1, tab, "https://x/", "C:\\D\\<img src=x onerror=alert(1)>.zip", 9);
        assert!(b.downloads[0].private);
        let json = b.state_json();
        assert!(json.contains("\"private\":true"));
        assert!(!json.contains("<img"), "o nome do arquivo vem da internet");
        // sem nome, mostra algo legível
        b.download_started(2, tab, "https://x/", "C:\\D\\", 9);
        assert_eq!(b.downloads[1].name, "arquivo");
        // o endereço de origem não é enviado para a barra
        assert!(!json.contains("https://x/"));
    }

    #[test]
    fn downloads_panel_opens_like_the_others() {
        let mut b = started();
        b.command("panel\tdownloads", 1);
        assert_eq!(b.panel, Panel::Downloads);
        assert!(b.state_json().contains("\"panel\":\"downloads\""));
        let (bar, page) = b.layout(1000, 700, 1.0);
        assert!(bar.is_some() && page.is_none());
        b.command("panel\tdownloads", 2);
        assert_eq!(b.panel, Panel::Closed);
    }

    #[test]
    fn the_list_stays_short() {
        let mut b = started();
        for i in 1..=120 {
            b.download_started(i, 1, "https://x/", &format!("C:\\D\\{i}"), 1);
            b.download_state(i, DownloadState::Done);
        }
        assert_eq!(b.downloads.len(), 100);
        assert_eq!(b.downloads[0].id, 21, "saem os mais antigos");
        // download em andamento nunca sai para dar lugar a outro
        let mut b = started();
        for i in 1..=105 {
            b.download_started(i, 1, "https://x/", &format!("C:\\D\\{i}"), 1);
        }
        assert_eq!(b.downloads.len(), 105);
    }
    #[test]
    fn links_from_other_programs_open_in_a_tab() {
        let mut b = started();
        let blank = b.active;
        // aba em branco é aproveitada
        let fx = b.open_external("https://exemplo.com/a", 5);
        assert!(fx.contains(&Effect::Load { id: blank, url: "https://exemplo.com/a".into() }));
        assert_eq!(b.tabs.len(), 1);
        // com uma página aberta, vai para uma aba nova e ativa
        let fx = b.open_external("https://outro.com/", 6);
        assert_eq!(b.tabs.len(), 2);
        assert!(matches!(fx.first(), Some(Effect::Create { private: false, .. })));
        assert_eq!(b.tab(b.active).unwrap().url, "https://outro.com/");
        // página salva no computador também
        b.open_external("file:///C:/a/b.html", 7);
        assert_eq!(b.tab(b.active).unwrap().url, "file:///C:/a/b.html");
        // o que não é link da web é recusado, sem mudar nada
        let tabs = b.tabs.len();
        for bad in ["", "javascript:alert(1)", "data:text/html,oi", "about:blank", "gato fofo"] {
            assert!(b.open_external(bad, 8).is_empty(), "{bad}");
        }
        assert_eq!(b.tabs.len(), tabs);
        // com a tela cheia da janela ligada, o link aparece
        b.window_fullscreen = true;
        b.open_external("https://x.com/", 9);
        assert!(!b.window_fullscreen);
        // aba anônima em branco não é reaproveitada
        let mut c = started();
        c.command("private", 1);
        let private = c.active;
        c.open_external("https://x.com/", 2);
        assert_ne!(c.active, private);
        assert!(!c.tab(c.active).unwrap().private);
    }

    #[test]
    fn default_browser_button_and_status() {
        let mut b = started();
        assert!(b.state_json().contains("\"defaultState\":0"));
        let fx = b.command("make-default", 1);
        assert!(fx.contains(&Effect::MakeDefault));
        assert!(b.state_json().contains("\"defaultBusy\":true"));
        assert!(b.command("make-default", 2).is_empty(), "não repete enquanto registra");
        b.default_registered(true);
        let json = b.state_json();
        assert!(json.contains("\"defaultBusy\":false") && json.contains("Definir como padrão"));
        assert!(!b.default_status(false).is_empty());
        assert!(b.state_json().contains("\"defaultState\":1"));
        assert!(b.default_status(false).is_empty(), "sem novidade, sem redesenho");
        // quando o Windows confirma, o aviso some
        assert!(!b.default_status(true).is_empty());
        let json = b.state_json();
        assert!(json.contains("\"defaultState\":2") && json.contains("\"defaultNote\":\"\""));
        b.default_registered(false);
        assert!(b.state_json().contains("Não consegui registrar"));
    }

    #[test]
    fn notification_and_memory_settings_are_saved() {
        let mut b = started();
        assert!(b.store.config.block_notifications, "notificações de sites começam bloqueadas");
        assert!(!b.store.config.low_memory);
        let json = b.state_json();
        assert!(json.contains("\"blockNotifications\":true") && json.contains("\"lowMemory\":false"));
        b.command("notifications\t0", 1);
        b.command("low-memory\t1", 2);
        let json = b.state_json();
        assert!(json.contains("\"blockNotifications\":false") && json.contains("\"lowMemory\":true"));
        let saved = b.store.config.serialize();
        let again = crate::store::Config::parse(&saved);
        assert!(!again.block_notifications && again.low_memory);
        // arquivo antigo, sem as chaves novas: vale o padrão
        let old = crate::store::Config::parse("busca=google\n");
        assert!(old.block_notifications && !old.low_memory);
        assert_eq!(b.command("install-self", 3), vec![Effect::InstallSelf]);
    }

    // ----- "Bloquear elemento" -----

    /// Abre o endereço na aba ativa e liga o "Bloquear elemento". Devolve a senha da conversa.
    fn start_picking(b: &mut Browser, url: &str) -> String {
        let id = b.active;
        b.navigating(id, url);
        b.loaded(id);
        let fx = b.command("pick", 5);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::PickElement { id: i, .. } if *i == id)),
            "{fx:?}"
        );
        b.picking.clone().expect("em andamento").1
    }

    #[test]
    fn picked_element_becomes_a_rule_for_that_site() {
        let mut b = started();
        let id = b.active;
        let token = start_picking(&mut b, "https://www.jornal.com.br/materia/1");
        let Some(Effect::PickElement { script, .. }) = b.command("pick", 6).into_iter().next() else {
            panic!("segundo clique também liga");
        };
        // o botão apertado de novo troca a senha: a antiga deixa de valer
        let token2 = b.picking.clone().unwrap().1;
        assert_ne!(token, token2);
        assert!(script.contains(&token2) && !script.contains("__TOKEN__"));
        assert!(b.state_json().contains("\"picking\":true"));
        let good = format!("pluma-pick\t{token2}\t#banner");
        // quem não tem a senha, ou fala da aba errada, ou manda lixo, não consegue nada
        for bad in [
            format!("pluma-pick\t{token}\t#banner"),
            "pluma-pick\t\t#banner".to_string(),
            format!("pluma-pick\t{token2}"),
            format!("navigate\t{token2}\t#banner"),
            "lixo".to_string(),
        ] {
            assert!(b.page_message(id, &bad).is_empty(), "{bad:?}");
        }
        assert!(b.page_message(id + 7, &good).is_empty(), "aba errada");
        assert!(b.picking.is_some(), "tentativas erradas não cancelam");
        assert!(b.store.my_filters.is_empty());
        // a resposta certa vira regra, vale logo no site (com e sem www) e só nele
        assert!(b.page_message(id, &good).contains(&Effect::Render));
        assert_eq!(b.store.my_filters, vec!["jornal.com.br###banner".to_string()]);
        assert!(b.store.my_filters_changed);
        assert!(b.picking.is_none());
        let on = |b: &Browser, url: &str| b.shield.borrow().cosmetic_script(url).unwrap_or_default();
        assert!(on(&b, "https://www.jornal.com.br/outra").contains("#banner"));
        assert!(on(&b, "https://jornal.com.br/").contains("#banner"));
        assert!(!on(&b, "https://outro.com/").contains("#banner"));
        let json = b.state_json();
        assert!(json.contains("\"myFilters\":1") && json.contains("\"picking\":false"));
        // a mesma senha não serve duas vezes
        assert!(b.page_message(id, &good).is_empty());
        assert_eq!(b.store.my_filters.len(), 1);
    }

    #[test]
    fn a_dragged_area_is_one_rule_with_all_its_items_and_undoes_in_one_step() {
        let mut b = started();
        let id = b.active;
        // vários itens (cada um com o seu seletor) chegam numa regra só, separados por vírgula
        let area = "#topo, div.lateral > a:nth-of-type(2), iframe[src*=\"anuncios.net\"], p.promo";
        let token = start_picking(&mut b, "https://filmes.example/ver");
        assert!(b.page_message(id, &format!("pluma-pick\t{token}\t{area}")).contains(&Effect::Render));
        assert_eq!(b.store.my_filters, vec![format!("filmes.example##{area}")]);
        let css = b.shield.borrow().cosmetic_script("https://filmes.example/outra").unwrap();
        // (o script leva o CSS como texto JSON: o ">" e as aspas aparecem com escape)
        for part in ["#topo", "div.lateral", "a:nth-of-type(2)", "anuncios.net", "p.promo{display:none!important}"] {
            assert!(css.contains(part), "{part} em {css}");
        }
        // uma área grande ainda cabe (até 1000 letras), uma maior que isso é jogada fora
        let many = (0..30).map(|i| format!("div.caixa-{i} > span")).collect::<Vec<_>>().join(", ");
        assert!(many.len() > 400 && many.len() <= picker::MAX_SELECTOR);
        let token = start_picking(&mut b, "https://filmes.example/ver");
        b.page_message(id, &format!("pluma-pick\t{token}\t{many}"));
        assert_eq!(b.store.my_filters.len(), 2);
        // desfazer tira a área inteira de uma vez
        b.command("my-filters-undo", 9);
        assert_eq!(b.store.my_filters, vec![format!("filmes.example##{area}")]);
        let fx = b.command("my-filters-undo", 10);
        assert!(b.store.my_filters.is_empty());
        assert!(fx.contains(&Effect::ReloadEngine), "o bloqueador é refeito sem a regra");
    }

    #[test]
    fn element_rules_survive_a_restart_and_bad_lines_are_dropped() {
        let dir = std::env::temp_dir().join(format!("pluma-regras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let shield = || Shield::new(Engine::new());
        let mut b = Browser::new(Store::load(dir.clone()), shield());
        b.start(None, 0);
        let id = b.active;
        let token = start_picking(&mut b, "https://filmes.example/ver");
        b.page_message(id, &format!("pluma-pick\t{token}\tdiv.propaganda > span:nth-of-type(2)"));
        b.save();
        assert_eq!(
            std::fs::read_to_string(dir.join("meus-filtros.txt")).unwrap(),
            "filmes.example##div.propaganda > span:nth-of-type(2)\n"
        );
        let again = Browser::new(Store::load(dir.clone()), shield());
        assert_eq!(again.store.my_filters.len(), 1);
        assert!(again
            .shield
            .borrow()
            .cosmetic_script("https://filmes.example/outra")
            .unwrap()
            .contains("div.propaganda"));
        // linhas que o Pluma não escreveria (editadas à mão, estragadas) são ignoradas
        std::fs::write(
            dir.join("meus-filtros.txt"),
            "a.com###x\n||anuncios.com^\n\nb.com##div{color:red}\na.com###x\nc.com##body\n  d.com##.ok \n e.com##.bom\n",
        )
        .unwrap();
        let loaded = Store::load(dir.clone());
        assert_eq!(
            loaded.my_filters,
            vec!["a.com###x".to_string(), "d.com##.ok".to_string(), "e.com##.bom".to_string()],
            "espaços nas pontas não atrapalham; o resto é descartado"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn private_tabs_never_save_element_rules() {
        let mut b = started();
        b.command("private", 1);
        let id = b.active;
        let token = start_picking(&mut b, "https://segredo.example/");
        let fx = b.command("pick", 7);
        let Some(Effect::PickElement { script, .. }) = fx.into_iter().next() else {
            panic!()
        };
        assert!(script.trim_end().ends_with(", true);"), "a barra avisa que é aba anônima");
        let token = b.picking.clone().map_or(token, |p| p.1);
        assert!(b.page_message(id, &format!("pluma-pick\t{token}\t#x")).is_empty());
        assert!(b.store.my_filters.is_empty() && !b.store.my_filters_changed);
        assert!(b.picking.is_none());
        let css = b.shield.borrow().cosmetic_script("https://segredo.example/").unwrap_or_default();
        assert!(!css.contains("#x"));
    }

    #[test]
    fn element_picker_only_starts_on_web_pages_and_closes_panels() {
        let mut b = started();
        assert!(b.command("pick", 1).is_empty(), "aba nova não tem o que escolher");
        assert!(b.picking.is_none());
        let id = b.active;
        b.navigating(id, "https://exemplo.com/");
        b.loaded(id);
        b.command("panel\tsettings", 2);
        assert_eq!(b.panel, Panel::Settings);
        let fx = b.command("pick", 3);
        assert_eq!(b.panel, Panel::Closed);
        assert!(fx.contains(&Effect::Layout) && fx.contains(&Effect::Render));
        assert!(fx.iter().any(|e| matches!(e, Effect::PickElement { .. })));
        assert_eq!(fx.last(), Some(&Effect::FocusPage(id)));
        // arquivo local não tem site para guardar a regra
        let mut c = started();
        let id = c.active;
        c.navigating(id, "file:///C:/a/b.html");
        assert!(c.command("pick", 1).is_empty());
    }

    #[test]
    fn cancelling_or_leaving_the_page_ends_the_element_picker() {
        let mut b = started();
        let id = b.active;
        let token = start_picking(&mut b, "https://exemplo.com/");
        assert!(b.page_message(id, &format!("pluma-pick\t{token}\t")).is_empty());
        assert!(b.picking.is_none() && b.store.my_filters.is_empty());
        // sair da página também encerra
        let token = start_picking(&mut b, "https://exemplo.com/");
        b.navigating(id, "https://outro.com/");
        assert!(b.picking.is_none());
        assert!(b.page_message(id, &format!("pluma-pick\t{token}\t#x")).is_empty());
        assert!(b.store.my_filters.is_empty());
        // seletor que o Pluma não aceita gasta a senha, mas não vira regra
        for bad in ["body", "div{display:block}", "*", "a;b"] {
            let token = start_picking(&mut b, "https://exemplo.com/");
            b.page_message(id, &format!("pluma-pick\t{token}\t{bad}"));
            assert!(b.store.my_filters.is_empty(), "{bad}");
            assert!(b.picking.is_none());
        }
        // mensagem enorme é jogada fora sem nem olhar (e não encerra o que está em andamento)
        let token = start_picking(&mut b, "https://exemplo.com/");
        let huge = format!("pluma-pick\t{token}\t{}", "x".repeat(1100));
        assert!(b.page_message(id, &huge).is_empty());
        assert!(b.picking.is_some() && b.store.my_filters.is_empty());
    }

    #[test]
    fn element_rules_can_be_undone_and_cleared() {
        let mut b = started();
        let id = b.active;
        assert!(b.command("my-filters-undo", 1).is_empty(), "sem regras não há o que desfazer");
        for (i, sel) in ["#um", "#dois", "#tres"].iter().enumerate() {
            let token = start_picking(&mut b, "https://exemplo.com/");
            b.page_message(id, &format!("pluma-pick\t{token}\t{sel}"));
            assert_eq!(b.store.my_filters.len(), i + 1);
        }
        let fx = b.command("my-filters-undo", 9);
        assert_eq!(fx, vec![Effect::ReloadEngine, Effect::Reload(id), Effect::Render]);
        assert_eq!(
            b.store.my_filters,
            vec!["exemplo.com###um".to_string(), "exemplo.com###dois".to_string()]
        );
        // quem refaz o bloqueador devolve as regras que sobraram
        b.shield.borrow_mut().engine = Engine::new();
        b.apply_my_filters();
        let css = b.shield.borrow().cosmetic_script("https://exemplo.com/").unwrap();
        assert!(css.contains("#dois") && !css.contains("#tres"));
        let fx = b.command("my-filters-clear", 10);
        assert_eq!(fx, vec![Effect::ReloadEngine, Effect::Reload(id), Effect::Render]);
        assert!(b.store.my_filters.is_empty() && b.store.my_filters_changed);
        assert!(b.command("my-filters-clear", 11).is_empty());
        assert!(b.state_json().contains("\"myFilters\":0"));
    }

    #[test]
    fn element_rules_have_a_limit_and_no_duplicates() {
        let mut store = Store::in_memory();
        for i in 0..crate::picker::MAX_RULES + 5 {
            store.add_my_filter(format!("site.com##.a{i}"));
        }
        assert_eq!(store.my_filters.len(), crate::picker::MAX_RULES);
        assert!(!store.add_my_filter("site.com##.a0".into()), "repetida");
        assert!(!store.add_my_filter("site.com##body".into()), "inválida");
        assert_eq!(store.undo_my_filter().as_deref(), Some("site.com##.a499"));
        assert!(store.add_my_filter("site.com##.nova".into()));
    }

    // ----- extensões -----

    const EXT_MANIFEST: &str = r#"{"manifest_version":3,"name":"Tema escuro","version":"1.0",
        "options_page":"opcoes.html","action":{"default_popup":"janela.html"},
        "content_scripts":[{"matches":["<all_urls>"],"js":["c.js"]}]}"#;

    fn ext_browser(name: &str) -> (Browser, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("pluma-ext-b-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
        b.start(None, 0);
        (b, dir)
    }

    fn unpacked(base: &std::path::Path, name: &str) -> std::path::PathBuf {
        let folder = base.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), EXT_MANIFEST).unwrap();
        std::fs::write(folder.join("c.js"), "1").unwrap();
        folder
    }

    #[test]
    fn extensions_are_off_until_the_user_turns_them_on() {
        let (mut b, dir) = ext_browser("desligado");
        // uma extensão que já estava na pasta não pode ser mexida com o recurso desligado
        let source = unpacked(&dir.join("origem"), "tema");
        extensions::install_dir(&dir, &source, Some("tema-escuro")).unwrap();
        b.ext_list = extensions::scan(&dir);
        assert!(!b.store.config.extensions);
        let json = b.state_json();
        assert!(json.contains("\"extensions\":false"));
        // desligado, nada do que mexe em extensões faz efeito
        for cmd in ["ext-add-file", "ext-add-store\teimadpbcbfnmbkopoojfekhnkhdbieeh", "ext-folder", "ext-remove\tx", "ext-enable\tx\t0", "ext-open\tx\toptions"] {
            assert!(b.command(cmd, 1).is_empty(), "{cmd}");
        }
        assert!(b.extension_file_chosen("C:\\x\\manifest.json").is_empty());
        assert!(dir.join("extensoes/tema-escuro/manifest.json").is_file(), "nada foi apagado");
        assert!(b.store.config.extensions_off.is_empty());
        b.command("extensions\t1", 2);
        assert!(b.store.config.extensions);
        assert!(b.state_json().contains("\"extensions\":true"));
        b.save();
        let again = crate::store::Config::parse(&std::fs::read_to_string(dir.join("config.txt")).unwrap());
        assert!(again.extensions);
        assert!(!crate::store::Config::parse("busca=google\n").extensions, "arquivo antigo: desligado");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_tab_page_shows_bookmarks_with_an_initial_and_keeps_hostile_text_as_text() {
        let mut b = browser();
        b.store.toggle_bookmark("https://www.exemplo.com/", "");
        b.store.toggle_bookmark("https://jornal.com.br/", "ágora <b>x</b>");
        b.store.toggle_bookmark("https://3d.example.org/", "123 coisas");
        let page = b.new_tab_page(false);
        assert!(page.contains("<i>E</i><span>https://www.exemplo.com/</span>"), "{page}");
        assert!(page.contains("<i>Á</i><span>ágora &lt;b&gt;x&lt;/b&gt;</span>"), "{page}");
        assert!(page.contains("<i>1</i>"), "{page}");
        assert!(!page.contains("<b>x</b>"));
        assert!(b.new_tab_page(true).contains("class=\"private\""));
        assert!(!b.new_tab_page(true).contains("exemplo.com"));
    }

    #[test]
    fn own_title_bar_commands_reach_the_window() {
        let mut b = started();
        assert_eq!(b.command("win-minimize", 1), vec![Effect::Window(WindowAction::Minimize)]);
        assert_eq!(b.command("win-maximize", 1), vec![Effect::Window(WindowAction::ToggleMaximize)]);
        assert_eq!(b.command("win-drag", 1), vec![Effect::Window(WindowAction::Drag)]);
        assert_eq!(b.command("win-close", 1), vec![Effect::Quit]);
        for edge in ["n", "ne", "nw", "e", "w", "s", "se", "sw"] {
            let fx = b.command(&format!("win-resize\t{edge}"), 1);
            assert!(matches!(fx.as_slice(), [Effect::Window(WindowAction::Resize(e))] if *e == edge), "{edge}");
        }
        // direção inventada pela página/barra: nada acontece
        for bad in ["win-resize\tx", "win-resize\t", "win-resize\tN", "win-resize"] {
            assert!(b.command(bad, 1).is_empty(), "{bad}");
        }
        // a escolha da barra do Windows fica guardada e vale na próxima abertura
        assert!(b.state_json().contains("\"nativeTitlebar\":false"));
        b.command("native-titlebar\t1", 2);
        assert!(b.state_json().contains("\"nativeTitlebar\":true"));
        b.command("native-titlebar\t0", 3);
        assert!(b.state_json().contains("\"nativeTitlebar\":false"));
    }

    #[test]
    fn translate_goes_to_the_translator_and_back_to_the_original() {
        let mut b = started();
        let id = b.active;
        b.navigating(id, "https://www.exemplo.com.br/noticia?a=1");
        b.loaded(id);
        let fx = b.command("translate", 1);
        let want = "https://www-exemplo-com-br.translate.goog/noticia?a=1&_x_tr_sl=auto&_x_tr_tl=pt&_x_tr_hl=pt&_x_tr_pto=wapp";
        assert!(fx.iter().any(|e| matches!(e, Effect::Load { id: i, url } if *i == id && url == want)), "{fx:?}");
        assert!(b.state_json().contains("\"translated\":true"));
        // outro idioma, a partir da página já traduzida: parte do original, não empilha traduções
        let fx = b.command("translate\tja", 2);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Load { url, .. }
                if url.starts_with("https://www-exemplo-com-br.translate.goog/noticia?a=1&_x_tr_sl=auto&_x_tr_tl=ja"))),
            "{fx:?}"
        );
        // desfazer volta ao endereço original
        let fx = b.command("translate-undo", 3);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Load { url, .. } if url == "https://www.exemplo.com.br/noticia?a=1")),
            "{fx:?}"
        );
        assert!(b.state_json().contains("\"translated\":false"));
        // sem tradução para desfazer: nada acontece
        assert!(b.command("translate-undo", 4).is_empty());
    }

    #[test]
    fn translate_uses_the_language_from_the_settings_and_explains_when_it_cannot() {
        let mut b = started();
        let id = b.active;
        assert!(b.state_json().contains("\"translateLang\":\"pt\""));
        b.command("translate-lang\tes", 1);
        b.command("translate-lang\tinvalido", 1);
        assert!(b.state_json().contains("\"translateLang\":\"es\""));
        assert!(b.state_json().contains("[\"zh-CN\",\"Chinês (simplificado)\"]"));
        b.navigating(id, "https://exemplo.com/");
        b.loaded(id);
        let fx = b.command("translate", 2);
        assert!(fx.iter().any(|e| matches!(e, Effect::Load { url, .. } if url.contains("_x_tr_tl=es"))), "{fx:?}");
        // páginas que o tradutor não alcança: aviso na faixa e a aba não muda
        let mut c = started();
        let id = c.active;
        c.navigating(id, "http://exemplo.com/");
        c.loaded(id);
        let fx = c.command("translate", 3);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Load { .. })), "{fx:?}");
        assert!(c.state_json().contains("só dá para traduzir") || c.state_json().contains("Só dá para traduzir"));
        assert_eq!(c.tab(id).unwrap().url, "http://exemplo.com/");
    }

    #[test]
    fn searching_the_selected_text_opens_a_new_tab_with_the_chosen_engine() {
        let mut b = started();
        let tabs = b.tabs.len();
        let fx = b.command("search-selection\tcasa   de\npapel", 1);
        assert_eq!(b.tabs.len(), tabs + 1);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Load { url, .. } if url.contains("?q=casa%20de%20papel") || url.contains("?q=casa+de+papel"))),
            "{fx:?}"
        );
        assert!(b.command("search-selection\t  \t", 2).is_empty());
        assert_eq!(b.tabs.len(), tabs + 1);
    }

    #[test]
    fn toolbar_buttons_can_be_hidden_and_shown_again() {
        let mut b = browser();
        assert!(b.state_json().contains("\"hiddenButtons\":[]"));
        assert_eq!(b.command("toolbar-button\tpip\t0", 1), vec![Effect::Render]);
        b.command("toolbar-button\tdownloads\t0", 2);
        assert!(b.state_json().contains("\"hiddenButtons\":[\"downloads\",\"pip\"]"));
        // o que não pode sumir e o que nem existe: ignorado
        for line in ["toolbar-button\tsettings\t0", "toolbar-button\taddress\t0", "toolbar-button\t../x\t0", "toolbar-button\t\t0"] {
            assert!(b.command(line, 3).is_empty(), "{line}");
        }
        assert!(!b.state_json().contains("settings"));
        b.command("toolbar-button\tpip\t1", 4);
        assert!(b.state_json().contains("\"hiddenButtons\":[\"downloads\"]"));
    }

    #[test]
    fn extension_from_a_folder_is_copied_listed_toggled_and_removed() {
        let (mut b, dir) = ext_browser("pasta");
        b.command("extensions\t1", 1);
        assert_eq!(b.command("ext-add-file", 2), vec![Effect::ExtensionPickFile]);
        let outside = std::env::temp_dir().join(format!("pluma-ext-fora-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        let source = unpacked(&outside, "meu-tema");
        let manifest = source.join("manifest.json");
        let fx = b.extension_file_chosen(&manifest.to_string_lossy());
        assert_eq!(fx, vec![Effect::ExtensionAdd("tema-escuro".into()), Effect::Render]);
        assert!(b.ext_note.contains("Tema escuro"));
        assert_eq!(b.ext_list.len(), 1);
        // a cópia mora nos dados do Pluma: apagar a original não faz diferença
        std::fs::remove_dir_all(&outside).unwrap();
        assert!(dir.join("extensoes/tema-escuro/c.js").is_file());
        let listed = b.extension_dirs();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].0.as_str(), listed[0].2), ("tema-escuro", true));
        assert!(listed[0].1.ends_with("tema-escuro") && listed[0].1.contains("extensoes"));
        let json = b.state_json();
        assert!(json.contains("\"name\":\"Tema escuro\"") && json.contains("\"all\":true") && json.contains("\"options\":true") && json.contains("\"popup\":true"));
        // desligar e ligar
        let fx = b.command("ext-enable\ttema-escuro\t0", 3);
        assert_eq!(fx, vec![Effect::ExtensionEnable { dir: "tema-escuro".into(), on: false }, Effect::Render]);
        assert!(b.store.config.extensions_off.contains("tema-escuro"));
        assert!(b.state_json().contains("\"on\":false"));
        assert!(!b.extension_dirs()[0].2);
        assert!(b.command("ext-enable\tnao-existe\t0", 4).is_empty());
        assert!(b.command("ext-enable\t../x\t0", 4).is_empty());
        b.command("ext-enable\ttema-escuro\t1", 5);
        assert!(b.store.config.extensions_off.is_empty());
        // páginas da extensão
        let fx = b.command("ext-open\ttema-escuro\toptions", 6);
        assert_eq!(fx, vec![Effect::ExtensionOpen { dir: "tema-escuro".into(), page: "opcoes.html".into() }]);
        let fx = b.command("ext-open\ttema-escuro\tpopup", 6);
        assert_eq!(fx, vec![Effect::ExtensionOpen { dir: "tema-escuro".into(), page: "janela.html".into() }]);
        assert!(b.command("ext-open\tnao-existe\toptions", 6).is_empty());
        // reinstalar uma extensão desligada a liga de novo
        b.command("ext-enable\ttema-escuro\t0", 7);
        let source = unpacked(&outside, "outra-copia");
        let fx = b.extension_file_chosen(&source.join("manifest.json").to_string_lossy());
        assert_eq!(fx[0], Effect::ExtensionAdd("tema-escuro-2".into()));
        assert_eq!(b.ext_list.len(), 2);
        // remover apaga a pasta e avisa o WebView2
        let fx = b.command("ext-remove\ttema-escuro", 8);
        assert_eq!(fx, vec![Effect::ExtensionRemove("tema-escuro".into()), Effect::Render]);
        assert!(!dir.join("extensoes/tema-escuro").exists());
        assert_eq!(b.ext_list.len(), 1);
        assert!(b.store.config.extensions_off.is_empty(), "o liga/desliga da removida não fica para trás");
        assert!(b.command("ext-remove\ttema-escuro", 9).is_empty());
        assert!(b.command("ext-remove\t../..", 9).is_empty());
        // depois de reiniciar, a lista volta do disco
        b.save();
        let again = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
        assert_eq!(again.ext_list.len(), 1);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_files_and_store_links_are_checked_before_anything_runs() {
        let (mut b, dir) = ext_browser("arquivos");
        b.command("extensions\t1", 1);
        // outros arquivos são recusados com uma explicação
        let fx = b.extension_file_chosen("C:\\Users\\ana\\Downloads\\foto.png");
        assert_eq!(fx, vec![Effect::Render]);
        assert!(b.ext_note.contains("manifest.json"));
        // pasta sem extensão de verdade
        let empty = std::env::temp_dir().join(format!("pluma-ext-vazia-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(empty.join("manifest.json"), "{}").unwrap();
        let fx = b.extension_file_chosen(&empty.join("manifest.json").to_string_lossy());
        assert_eq!(fx, vec![Effect::Render]);
        assert!(b.ext_note.contains("manifest.json") && b.ext_list.is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        // pacote: quem abre é a parte do Windows
        let fx = b.extension_file_chosen("C:\\x\\tema.CRX");
        assert_eq!(fx, vec![Effect::ExtensionArchive("C:\\x\\tema.CRX".into()), Effect::Render]);
        assert!(b.ext_busy && b.state_json().contains("\"extBusy\":true"));
        assert!(b.command("ext-add-file", 2).is_empty(), "uma instalação por vez");
        assert!(b.extension_file_chosen("C:\\x\\outro.zip").is_empty());
        let fx = b.extension_installed(Err("O pacote está estragado.".into()));
        assert_eq!(fx, vec![Effect::Render]);
        assert!(!b.ext_busy && b.ext_note == "O pacote está estragado.");
        // loja do Chrome: só link da loja ou o número de 32 letras
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let fx = b.command(&format!("ext-add-store\thttps://chromewebstore.google.com/detail/dark-reader/{id}"), 3);
        assert_eq!(fx, vec![Effect::ExtensionDownload { id: id.into() }, Effect::Render]);
        assert!(b.ext_busy);
        b.extension_installed(Err("x".into()));
        for bad in ["", "dark reader", "https://evil.example/eimadpbcbfnmbkopoojfekhnkhdbieeh", "javascript:alert(1)"] {
            let fx = b.command(&format!("ext-add-store\t{bad}"), 4);
            assert_eq!(fx, vec![Effect::Render], "{bad}");
            assert!(b.ext_note.starts_with("Não entendi") && !b.ext_busy);
        }
        // páginas de extensão só abrem com número e caminho de verdade
        let tabs = b.tabs.len();
        assert!(b.open_extension_page("https://exemplo.com/", 5).is_empty());
        assert!(b.open_extension_page("chrome-extension://curto/a.html", 5).is_empty());
        assert!(b.open_extension_page(&format!("chrome-extension://{id}/../x"), 5).is_empty());
        assert_eq!(b.tabs.len(), tabs);
        let url = format!("chrome-extension://{id}/opcoes.html");
        let fx = b.open_extension_page(&url, 6);
        assert!(fx.contains(&Effect::Load { id: b.active, url: url.clone() }));
        assert_eq!(b.tab(b.active).unwrap().url, url);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ----- privacidade, janelas e painel de extensões -----

    fn loads(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Load { url, .. } => Some(url.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tracking_is_cleaned_from_typed_and_opened_addresses_unless_turned_off() {
        let mut b = started();
        let fx = b.command("go\thttps://loja.com/p?id=3&utm_source=x&fbclid=y", 1);
        assert_eq!(loads(&fx), vec!["https://loja.com/p?id=3"]);
        assert_eq!(b.tab(b.active).unwrap().url, "https://loja.com/p?id=3");
        // link vindo de outro programa, em aba nova
        let fx = b.open_external("https://loja.com/?gclid=1", 2);
        assert_eq!(loads(&fx), vec!["https://loja.com/"]);
        // desligado: o endereço fica como veio
        assert!(b.command("strip-tracking\t0", 3).contains(&Effect::RefreshScriptlets));
        assert!(!b.store.config.strip_tracking && !b.shield.borrow().strip_tracking);
        let fx = b.command("go\thttps://loja.com/p?utm_source=x", 4);
        assert_eq!(loads(&fx), vec!["https://loja.com/p?utm_source=x"]);
        assert!(b.state_json().contains("\"stripTracking\":false"));
    }

    #[test]
    fn https_only_upgrades_and_offers_the_plain_site_only_after_a_failure() {
        let mut b = started();
        let tab = b.active;
        // desligado (padrão): nada muda
        assert_eq!(loads(&b.command("go\thttp://exemplo.com.br/a", 1)), vec!["http://exemplo.com.br/a"]);
        b.command("https-only\t1", 2);
        assert!(b.state_json().contains("\"httpsOnly\":true"));
        let fx = b.command("go\thttp://exemplo.com.br/a?x=1", 3);
        assert_eq!(loads(&fx), vec!["https://exemplo.com.br/a?x=1"]);
        // a rede local nunca é trocada
        assert_eq!(loads(&b.command("go\thttp://localhost:3000/", 4)), vec!["http://localhost:3000/"]);
        assert_eq!(loads(&b.command("go\thttp://192.168.0.1/", 4)), vec!["http://192.168.0.1/"]);
        // deu certo: nada a mostrar
        b.command("go\thttp://exemplo.com.br/", 5);
        assert!(b.navigation_done(tab, true).is_empty());
        assert!(b.navigation_done(tab, false).is_empty(), "o registro foi apagado pelo sucesso");
        // falhou: aviso com o link para a versão sem segurança
        b.command("go\thttp://sem-https.com.br/p", 6);
        let fx = b.navigation_done(tab, false);
        let page = fx.iter().find_map(|e| match e {
            Effect::ShowPage { id, html } if *id == tab => Some(html.clone()),
            _ => None,
        });
        let page = page.expect("aviso");
        assert!(page.contains("http://sem-https.com.br/p#pluma-http"));
        assert!(!b.tab(tab).unwrap().loading);
        assert!(b.navigation_done(tab, false).is_empty(), "o aviso aparece uma vez");
        // outra navegação cancela a lembrança do aviso
        b.command("go\thttp://outro.com.br/", 7);
        b.navigating(tab, "https://novo.com.br/");
        assert!(b.navigation_done(tab, false).is_empty());
    }

    #[test]
    fn links_inside_pages_are_retargeted_only_in_https_only_mode() {
        let mut b = started();
        let tab = b.active;
        assert!(b.retarget(tab, "https://a.com/x").is_empty(), "modo desligado");
        b.command("https-only\t1", 1);
        assert!(b.retarget(tab, "http://a.com/x").is_empty(), "só endereços https");
        assert!(b.retarget(99, "https://a.com/x").is_empty(), "aba que não existe");
        let fx = b.retarget(tab, "https://a.com/x");
        assert_eq!(loads(&fx), vec!["https://a.com/x"]);
        assert_eq!(b.tab(tab).unwrap().url, "https://a.com/x");
        assert!(b.navigation_done(tab, false).iter().any(|e| matches!(e, Effect::ShowPage { .. })));
    }

    #[test]
    fn popup_and_privacy_switches_are_saved_and_refresh_the_page_scripts() {
        let mut b = started();
        assert!(b.store.config.popup_guard && b.store.config.strip_tracking && !b.store.config.https_only);
        assert!(b.command("popup-guard\t0", 1).contains(&Effect::RefreshScriptlets));
        assert!(!b.store.config.popup_guard && !b.shield.borrow().popups);
        assert!(b.command("notifications\t0", 2).contains(&Effect::RefreshScriptlets));
        assert!(!b.shield.borrow().notifications);
        b.command("clear-on-exit\t1", 3);
        b.command("auto-update\t0", 4);
        let json = b.state_json();
        for needle in ["\"popupGuard\":false", "\"clearOnExit\":true", "\"autoUpdate\":false", "\"extraLists\":false"] {
            assert!(json.contains(needle), "{needle}");
        }
        let saved = b.store.config.serialize();
        let again = crate::store::Config::parse(&saved);
        assert_eq!(again, b.store.config);
    }

    #[test]
    fn extra_lists_download_when_turned_on_and_just_reload_when_turned_off() {
        let mut b = started();
        let fx = b.command("extra-lists\t1", 1);
        assert_eq!(fx, vec![Effect::ReloadEngine, Effect::UpdateLists, Effect::Render]);
        assert!(b.store.config.extra_lists && b.lists_busy);
        assert!(b.lists_note.contains("extras"));
        b.lists_done(2, 0, 100, true);
        let fx = b.command("extra-lists\t0", 2);
        assert_eq!(fx, vec![Effect::ReloadEngine, Effect::Render]);
        assert!(!b.store.config.extra_lists);
    }

    #[test]
    fn history_is_wiped_on_start_when_clear_on_exit_is_on() {
        let mut store = Store::in_memory();
        store.add_history("https://a.com/", "A");
        let keep = Browser::new(store, Shield::new(Engine::new()));
        assert_eq!(keep.store.history.len(), 1);
        let mut store = Store::in_memory();
        store.add_history("https://a.com/", "A");
        store.config.clear_on_exit = true;
        let wiped = Browser::new(store, Shield::new(Engine::new()));
        assert!(wiped.store.history.is_empty() && wiped.store.history_changed);
    }

    #[test]
    fn extensions_have_their_own_panel_opened_from_the_toolbar() {
        let mut b = started();
        let fx = b.command("panel\textensions", 1);
        assert!(fx.contains(&Effect::Layout) && fx.contains(&Effect::Render));
        assert_eq!(b.panel, Panel::Extensions);
        let json = b.state_json();
        assert!(json.contains("\"panel\":\"extensions\"") && json.contains("\"extStarted\":false"));
        // o botão de novo fecha o painel
        b.command("panel\textensions", 2);
        assert_eq!(b.panel, Panel::Closed);
        // abrir configurações troca de painel sem passar pelo fechado
        b.command("panel\textensions", 3);
        b.command("panel\tsettings", 4);
        assert_eq!(b.panel, Panel::Settings);
    }
}
