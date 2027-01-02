//! Configurações, favoritos, histórico e sessão, em arquivos de texto simples.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::downloads::{parse_saved, serialize_saved, Saved};
use crate::text::one_line;

const HISTORY_LIMIT: usize = 3000;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub url: String,
    pub title: String,
}

/// Botões da barra que a pessoa pode esconder. Voltar, avançar, recarregar, o endereço e as
/// configurações ficam sempre (sem eles não dá para usar nem desfazer a escolha).
pub const TOOLBAR_BUTTONS: [&str; 12] = [
    "home", "star", "shield", "pick", "reader", "pip", "mobile", "split", "history", "bookmarks", "extensions", "downloads",
];

pub fn valid_toolbar_button(name: &str) -> bool {
    TOOLBAR_BUTTONS.contains(&name)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub search: String,
    pub adblock: bool,
    /// Sites em que o usuário desligou o bloqueador.
    pub allowed: BTreeSet<String>,
    pub restore: bool,
    /// Minutos até uma aba em segundo plano dormir. 0 = nunca.
    pub sleep_minutes: u64,
    /// Perguntar onde salvar a cada download (janela "Salvar como").
    pub ask_download: bool,
    /// Baixar as listas de bloqueio de novo a cada poucos dias.
    pub auto_lists: bool,
    /// Abas numa coluna à esquerda, em vez de em cima.
    pub vertical_tabs: bool,
    /// Recusar sozinho os pedidos de sites para enviar notificações (a fonte de boa parte dos
    /// anúncios "falsos" e dos golpes de "clique em Permitir").
    pub block_notifications: bool,
    /// Argumentos que fazem o motor das páginas gastar menos memória (vale na próxima abertura).
    pub low_memory: bool,
    /// Carregar extensões do Chrome (vale na próxima abertura).
    pub extensions: bool,
    /// Pastas (dentro de `extensoes`) das extensões que o usuário deixou desligadas.
    pub extensions_off: BTreeSet<String>,
    /// Não deixar o site abrir janelas sem um clique de verdade do usuário.
    pub popup_guard: bool,
    /// Usar também as listas de incômodos (avisos de cookies, janelas de "assine", etc.).
    pub extra_lists: bool,
    /// Tirar `utm_`, `fbclid` e semelhantes dos endereços.
    pub strip_tracking: bool,
    /// Esconder as caixas de "Publicidade" e os quadros do tamanho de anúncio que as listas não pegam.
    pub ad_slots: bool,
    /// Botões da barra que a pessoa escondeu (nomes de `TOOLBAR_BUTTONS`).
    pub hidden_buttons: BTreeSet<String>,
    /// Usar a barra de título do Windows em vez dos botões do Pluma na linha das abas
    /// (vale na próxima vez que o Pluma abrir).
    pub native_titlebar: bool,
    /// Idioma para onde "Traduzir esta página" traduz (código de `translate::LANGUAGES`).
    pub translate_lang: String,
    /// Abrir sempre a versão segura (https) dos sites e avisar quando ela não existe.
    pub https_only: bool,
    /// Apagar cookies e dados dos sites quando o Pluma abrir de novo.
    pub clear_on_exit: bool,
    /// Procurar versão nova do Pluma sozinho.
    pub auto_update: bool,
    /// A versão do Pluma que estava aberta da última vez (para mostrar as novidades).
    pub last_version: String,
    /// Quando (em segundos desde 1970) foi a última procura por versão nova.
    pub update_checked: u64,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            search: "duckduckgo".into(),
            adblock: true,
            allowed: BTreeSet::new(),
            restore: true,
            sleep_minutes: 10,
            ask_download: false,
            auto_lists: true,
            vertical_tabs: false,
            block_notifications: true,
            low_memory: false,
            extensions: false,
            extensions_off: BTreeSet::new(),
            popup_guard: true,
            extra_lists: false,
            strip_tracking: true,
            ad_slots: true,
            hidden_buttons: BTreeSet::new(),
            native_titlebar: false,
            translate_lang: crate::translate::DEFAULT_LANGUAGE.to_string(),
            https_only: false,
            clear_on_exit: false,
            auto_update: true,
            last_version: String::new(),
            update_checked: 0,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "busca" => c.search = value.to_string(),
                "bloqueador" => c.adblock = value != "0",
                "restaurar_sessao" => c.restore = value != "0",
                "dormir_minutos" => c.sleep_minutes = value.parse().unwrap_or(c.sleep_minutes),
                "perguntar_download" => c.ask_download = value == "1",
                "atualizar_listas" => c.auto_lists = value != "0",
                "abas_verticais" => c.vertical_tabs = value == "1",
                "bloquear_notificacoes" => c.block_notifications = value != "0",
                "economia_memoria" => c.low_memory = value == "1",
                "extensoes" => c.extensions = value == "1",
                "bloquear_janelas" => c.popup_guard = value != "0",
                "listas_extras" => c.extra_lists = value == "1",
                "limpar_rastreio" => c.strip_tracking = value != "0",
                "caixas_publicidade" => c.ad_slots = value != "0",
                "barra_do_windows" => c.native_titlebar = value == "1",
                "idioma_traducao" if crate::translate::valid_language(value) => c.translate_lang = value.to_string(),
                "botoes_ocultos" => {
                    c.hidden_buttons = value
                        .split(',')
                        .filter(|s| valid_toolbar_button(s))
                        .map(str::to_string)
                        .collect()
                }
                "somente_https" => c.https_only = value == "1",
                "apagar_ao_fechar" => c.clear_on_exit = value == "1",
                "atualizar_pluma" => c.auto_update = value != "0",
                "ultima_versao" => c.last_version = value.chars().take(32).collect(),
                "checagem_atualizacao" => c.update_checked = value.parse().unwrap_or(0),
                "extensoes_desligadas" => {
                    c.extensions_off = value
                        .split(',')
                        .filter(|s| crate::extensions::valid_dir_name(s))
                        .map(str::to_string)
                        .collect()
                }
                "permitidos" => {
                    c.allowed = value
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                }
                _ => {}
            }
        }
        c
    }

    pub fn serialize(&self) -> String {
        let allowed: Vec<&str> = self.allowed.iter().map(String::as_str).collect();
        let off: Vec<&str> = self.extensions_off.iter().map(String::as_str).collect();
        let hidden: Vec<&str> = self.hidden_buttons.iter().map(String::as_str).collect();
        format!(
            "busca={}\nbloqueador={}\nrestaurar_sessao={}\ndormir_minutos={}\nperguntar_download={}\natualizar_listas={}\nabas_verticais={}\nbloquear_notificacoes={}\neconomia_memoria={}\npermitidos={}\nextensoes={}\nextensoes_desligadas={}\nbloquear_janelas={}\nlistas_extras={}\nlimpar_rastreio={}\ncaixas_publicidade={}\nbotoes_ocultos={}\nidioma_traducao={}\nbarra_do_windows={}\nsomente_https={}\napagar_ao_fechar={}\natualizar_pluma={}\nultima_versao={}\nchecagem_atualizacao={}\n",
            self.search,
            u8::from(self.adblock),
            u8::from(self.restore),
            self.sleep_minutes,
            u8::from(self.ask_download),
            u8::from(self.auto_lists),
            u8::from(self.vertical_tabs),
            u8::from(self.block_notifications),
            u8::from(self.low_memory),
            allowed.join(","),
            u8::from(self.extensions),
            off.join(","),
            u8::from(self.popup_guard),
            u8::from(self.extra_lists),
            u8::from(self.strip_tracking),
            u8::from(self.ad_slots),
            hidden.join(","),
            self.translate_lang,
            u8::from(self.native_titlebar),
            u8::from(self.https_only),
            u8::from(self.clear_on_exit),
            u8::from(self.auto_update),
            one_line(&self.last_version),
            self.update_checked
        )
    }
}

fn parse_entries(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let (url, title) = line.split_once('\t').unwrap_or((line, ""));
            (!url.is_empty()).then(|| Entry {
                url: url.to_string(),
                title: title.to_string(),
            })
        })
        .collect()
}

fn serialize_entries(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(|e| format!("{}\t{}\n", one_line(&e.url), one_line(&e.title)))
        .collect()
}

#[derive(Default)]
pub struct Store {
    dir: Option<PathBuf>,
    pub config: Config,
    pub bookmarks: Vec<Entry>,
    /// Do mais antigo para o mais novo.
    pub history: Vec<Entry>,
    /// Zoom de cada site, em porcentagem (só os que não são 100).
    pub zoom: BTreeMap<String, u32>,
    /// Regras feitas pelo "Bloquear elemento" (`site##seletor`), da mais antiga para a mais nova.
    pub my_filters: Vec<String>,
    pub config_changed: bool,
    pub bookmarks_changed: bool,
    pub history_changed: bool,
    pub zoom_changed: bool,
    pub my_filters_changed: bool,
}

fn parse_zoom(text: &str) -> BTreeMap<String, u32> {
    text.lines()
        .filter_map(|line| {
            let (host, percent) = line.split_once('\t')?;
            let percent: u32 = percent.trim().parse().ok()?;
            (!host.is_empty() && percent != 100 && (crate::zoom::MIN..=crate::zoom::MAX).contains(&percent))
                .then(|| (host.to_string(), percent))
        })
        .collect()
}

fn serialize_zoom(zoom: &BTreeMap<String, u32>) -> String {
    zoom.iter().map(|(h, p)| format!("{}\t{p}\n", one_line(h))).collect()
}

/// Só entram linhas que o próprio Pluma teria escrito: o arquivo vai para o bloqueador.
fn parse_my_filters(text: &str) -> Vec<String> {
    let mut rules: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        if crate::picker::valid_rule(line)
            && rules.len() < crate::picker::MAX_RULES
            && !rules.iter().any(|r| r == line)
        {
            rules.push(line.to_string());
        }
    }
    rules
}

impl Store {
    /// Sem disco, para testes.
    pub fn in_memory() -> Store {
        Store::default()
    }

    pub fn load(dir: PathBuf) -> Store {
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
        Store {
            config: Config::parse(&read("config.txt")),
            bookmarks: parse_entries(&read("favoritos.tsv")),
            history: parse_entries(&read("historico.tsv")),
            zoom: parse_zoom(&read("zoom.tsv")),
            my_filters: parse_my_filters(&read("meus-filtros.txt")),
            dir: Some(dir),
            ..Store::default()
        }
    }

    /// A pasta de dados (`None` nos testes sem disco).
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Grava em um arquivo temporário e renomeia, para nunca deixar um arquivo pela metade.
    fn write(&self, name: &str, content: &str) -> io::Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        fs::create_dir_all(dir)?;
        let temp = dir.join(format!("{name}.tmp"));
        fs::write(&temp, content)?;
        fs::rename(&temp, dir.join(name))
    }

    /// As regras do "Bloquear elemento", uma por linha (também é o formato do arquivo).
    pub fn my_filters_text(&self) -> String {
        self.my_filters.iter().map(|r| format!("{r}\n")).collect()
    }

    /// `true` se a regra é nova e coube.
    pub fn add_my_filter(&mut self, rule: String) -> bool {
        if self.my_filters.len() >= crate::picker::MAX_RULES
            || !crate::picker::valid_rule(&rule)
            || self.my_filters.contains(&rule)
        {
            return false;
        }
        self.my_filters.push(rule);
        self.my_filters_changed = true;
        true
    }

    /// Tira a última regra criada e devolve qual era.
    pub fn undo_my_filter(&mut self) -> Option<String> {
        let rule = self.my_filters.pop()?;
        self.my_filters_changed = true;
        Some(rule)
    }

    pub fn clear_my_filters(&mut self) {
        if !self.my_filters.is_empty() {
            self.my_filters.clear();
            self.my_filters_changed = true;
        }
    }

    /// Salva só o que mudou. Falha de disco não derruba o navegador.
    pub fn flush(&mut self) {
        if self.config_changed && self.write("config.txt", &self.config.serialize()).is_ok() {
            self.config_changed = false;
        }
        if self.bookmarks_changed
            && self
                .write("favoritos.tsv", &serialize_entries(&self.bookmarks))
                .is_ok()
        {
            self.bookmarks_changed = false;
        }
        if self.zoom_changed && self.write("zoom.tsv", &serialize_zoom(&self.zoom)).is_ok() {
            self.zoom_changed = false;
        }
        if self.my_filters_changed
            && self
                .write("meus-filtros.txt", &self.my_filters_text())
                .is_ok()
        {
            self.my_filters_changed = false;
        }
        if self.history_changed
            && self
                .write("historico.tsv", &serialize_entries(&self.history))
                .is_ok()
        {
            self.history_changed = false;
        }
    }

    pub fn zoom_for(&self, host: &str) -> u32 {
        self.zoom.get(host).copied().unwrap_or(100)
    }

    /// 100% não precisa ser guardado: é o padrão.
    pub fn set_zoom(&mut self, host: &str, percent: u32) {
        if host.is_empty() || self.zoom_for(host) == percent {
            return;
        }
        if percent == 100 {
            self.zoom.remove(host);
        } else {
            self.zoom.insert(host.to_string(), crate::zoom::clamp(percent));
        }
        self.zoom_changed = true;
    }

    pub fn load_downloads(&self) -> Vec<Saved> {
        let text = self
            .dir
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join("downloads.tsv")).ok())
            .unwrap_or_default();
        parse_saved(&text)
    }

    pub fn save_downloads(&self, items: &[Saved]) {
        let _ = self.write("downloads.tsv", &serialize_saved(items));
    }

    pub fn save_session(&self, tabs: &[Entry], active: usize) {
        let content = format!("{active}\n{}", serialize_entries(tabs));
        let _ = self.write("sessao.tsv", &content);
    }

    /// Grupos de abas (texto do `browser::groups`, guardado em `grupos.tsv`).
    pub fn save_groups(&self, text: &str) {
        let _ = self.write("grupos.tsv", text);
    }

    pub fn load_groups(&self) -> String {
        self.dir
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join("grupos.tsv")).ok())
            .unwrap_or_default()
    }

    pub fn load_session(&self) -> (Vec<Entry>, usize) {
        let text = self
            .dir
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join("sessao.tsv")).ok())
            .unwrap_or_default();
        let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
        (parse_entries(rest), first.parse().unwrap_or(0))
    }

    pub fn add_history(&mut self, url: &str, title: &str) {
        self.history.retain(|e| e.url != url);
        self.history.push(Entry {
            url: url.to_string(),
            title: title.to_string(),
        });
        if self.history.len() > HISTORY_LIMIT {
            let extra = self.history.len() - HISTORY_LIMIT;
            self.history.drain(..extra);
        }
        self.history_changed = true;
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|e| e.url == url)
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) {
        if self.is_bookmarked(url) {
            self.bookmarks.retain(|e| e.url != url);
        } else {
            self.bookmarks.push(Entry {
                url: url.to_string(),
                title: title.to_string(),
            });
        }
        self.bookmarks_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_toolbar_buttons_are_kept_and_junk_is_dropped() {
        let mut c = Config::default();
        assert!(c.hidden_buttons.is_empty(), "por padrão todos aparecem");
        c.hidden_buttons.insert("pip".into());
        c.hidden_buttons.insert("reader".into());
        let again = Config::parse(&c.serialize());
        assert_eq!(again.hidden_buttons, c.hidden_buttons);
        // arquivo editado à mão: só nomes de botões que existem e podem ser escondidos
        let text = "botoes_ocultos=pip,settings,back,../x,,downloads,address\n";
        let parsed = Config::parse(text);
        let names: Vec<&str> = parsed.hidden_buttons.iter().map(String::as_str).collect();
        assert_eq!(names, ["downloads", "pip"]);
        // idioma da tradução: só os da lista; qualquer outro volta ao padrão
        assert_eq!(c.translate_lang, "pt");
        assert!(!c.native_titlebar, "por padrão a barra de título é a do Pluma");
        let mut c = Config::default();
        c.native_titlebar = true;
        assert!(Config::parse(&c.serialize()).native_titlebar);
        let mut c = Config::default();
        c.translate_lang = "ja".into();
        assert_eq!(Config::parse(&c.serialize()).translate_lang, "ja");
        assert_eq!(Config::parse("idioma_traducao=xx\n").translate_lang, "pt");
        assert_eq!(Config::parse("idioma_traducao=pt\ntbc\n").translate_lang, "pt");
        for always in ["back", "forward", "reload", "address", "settings"] {
            assert!(!valid_toolbar_button(always), "{always} não pode ser escondido");
        }
    }

    #[test]
    fn saves_and_loads_from_disk() {
        let dir = std::env::temp_dir().join(format!("pluma-teste-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = Store::load(dir.clone());
        store.config.search = "google".into();
        store.config.allowed.insert("a.com".into());
        store.config_changed = true;
        store.toggle_bookmark("https://a.com/", "A\tcom\ntab");
        store.add_history("https://b.com/", "B");
        store.add_history("https://c.com/", "C");
        store.add_history("https://b.com/", "B de novo");
        store.flush();
        store.save_session(
            &[Entry {
                url: "https://a.com/".into(),
                title: "A".into(),
            }],
            0,
        );

        let loaded = Store::load(dir.clone());
        assert_eq!(loaded.config, store.config);
        assert_eq!(loaded.bookmarks[0].title, "A com tab");
        assert_eq!(loaded.history.len(), 2);
        assert_eq!(loaded.history[1].title, "B de novo");
        assert_eq!(loaded.load_session().0.len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn zoom_is_remembered_per_site_and_100_is_not_stored() {
        let dir = std::env::temp_dir().join(format!("pluma-zoom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = Store::load(dir.clone());
        assert_eq!(store.zoom_for("a.com"), 100);
        store.set_zoom("a.com", 150);
        store.set_zoom("b.com", 80);
        store.set_zoom("", 120);
        store.set_zoom("c.com", 100);
        store.flush();
        let mut loaded = Store::load(dir.clone());
        assert_eq!(loaded.zoom_for("a.com"), 150);
        assert_eq!(loaded.zoom_for("b.com"), 80);
        assert_eq!(loaded.zoom.len(), 2);
        // voltar para 100% apaga a entrada
        loaded.set_zoom("a.com", 100);
        assert_eq!(loaded.zoom_for("a.com"), 100);
        loaded.flush();
        assert_eq!(Store::load(dir.clone()).zoom.len(), 1);
        // arquivo com lixo ou valores fora do limite é ignorado
        assert_eq!(parse_zoom("a.com\tabc\n\t120\nb.com\t5\nc.com\t9000\nd.com\t100\nok.com\t125\n").len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn download_list_is_saved_and_loaded() {
        let dir = std::env::temp_dir().join(format!("pluma-dl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::load(dir.clone());
        assert!(store.load_downloads().is_empty());
        store.save_downloads(&[Saved { name: "a.pdf".into(), path: "C:\\D\\a.pdf".into(), size: 7 }]);
        assert_eq!(Store::load(dir.clone()).load_downloads()[0].size, 7);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn history_is_limited() {
        let mut store = Store::in_memory();
        for i in 0..HISTORY_LIMIT + 10 {
            store.add_history(&format!("https://a.com/{i}"), "");
        }
        assert_eq!(store.history.len(), HISTORY_LIMIT);
        assert_eq!(store.history[0].url, "https://a.com/10");
    }
}
