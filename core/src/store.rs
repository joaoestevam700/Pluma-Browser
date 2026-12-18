//! Configurações, favoritos, histórico e sessão, em arquivos de texto simples.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::PathBuf;

use crate::text::one_line;

const HISTORY_LIMIT: usize = 3000;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub url: String,
    pub title: String,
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
}

impl Default for Config {
    fn default() -> Config {
        Config {
            search: "duckduckgo".into(),
            adblock: true,
            allowed: BTreeSet::new(),
            restore: true,
            sleep_minutes: 15,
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
        format!(
            "busca={}\nbloqueador={}\nrestaurar_sessao={}\ndormir_minutos={}\npermitidos={}\n",
            self.search,
            u8::from(self.adblock),
            u8::from(self.restore),
            self.sleep_minutes,
            allowed.join(",")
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
    pub config_changed: bool,
    pub bookmarks_changed: bool,
    pub history_changed: bool,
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
            dir: Some(dir),
            ..Store::default()
        }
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
        if self.history_changed
            && self
                .write("historico.tsv", &serialize_entries(&self.history))
                .is_ok()
        {
            self.history_changed = false;
        }
    }

    pub fn save_session(&self, tabs: &[Entry], active: usize) {
        let content = format!("{active}\n{}", serialize_entries(tabs));
        let _ = self.write("sessao.tsv", &content);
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
    fn history_is_limited() {
        let mut store = Store::in_memory();
        for i in 0..HISTORY_LIMIT + 10 {
            store.add_history(&format!("https://a.com/{i}"), "");
        }
        assert_eq!(store.history.len(), HISTORY_LIMIT);
        assert_eq!(store.history[0].url, "https://a.com/10");
    }
}
