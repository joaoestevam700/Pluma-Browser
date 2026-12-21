//! O "escudo": o bloqueador mais as preferências do usuário.

use std::collections::BTreeSet;

use crate::adblock::{self, Engine};
use crate::text::json;
use crate::url;

pub struct Shield {
    pub engine: Engine,
    pub enabled: bool,
    pub allowed: BTreeSet<String>,
}

impl Shield {
    pub fn new(engine: Engine) -> Shield {
        Shield {
            engine,
            enabled: true,
            allowed: BTreeSet::new(),
        }
    }

    pub fn active_for(&self, page: &str) -> bool {
        self.enabled && !self.allowed.contains(&url::host(page))
    }

    pub fn blocks(&self, page: &str, request: &str, kind: u16) -> bool {
        self.active_for(page) && self.engine.should_block(request, page, kind)
    }

    /// Pop-up: bloqueado por regra de pop-up ou por apontar para um servidor de anúncios.
    pub fn blocks_popup(&self, page: &str, target: &str) -> bool {
        self.blocks(page, target, adblock::POPUP) || self.blocks(page, target, adblock::SUBDOCUMENT)
    }

    /// JavaScript dos "remendos" (anúncios de vídeo, avisos de anti-bloqueador), que roda no
    /// começo de *toda* página e quadro. Vale para todos os sites de uma vez: a própria
    /// tabela diz em quais sites cada remendo age. Os sites em que o usuário desligou o
    /// bloqueador vão numa lista à parte, e `None` quer dizer que não há nada a fazer.
    pub fn scriptlet_script(&self) -> Option<String> {
        if !self.enabled || self.engine.scriptlet_count() == 0 {
            return None;
        }
        let off: Vec<String> = self.allowed.iter().map(|host| json(host)).collect();
        Some(format!(
            "{}({},[{}]);",
            include_str!("scriptlets.js").trim_end(),
            json(&self.engine.scriptlet_table()),
            off.join(",")
        ))
    }

    /// JavaScript que esconde os espaços de anúncio.
    ///
    /// Usa uma folha de estilo "construída", que a política de segurança (CSP) do site
    /// não bloqueia, ao contrário de uma tag `<style>`.
    pub fn cosmetic_script(&self, page: &str) -> Option<String> {
        if !self.active_for(page) {
            return None;
        }
        let css = self.engine.cosmetic_css(page);
        if css.is_empty() {
            return None;
        }
        Some(format!(
            "(function(css){{try{{if(document.__pluma)return;var s=new CSSStyleSheet();\
             s.replaceSync(css);document.adoptedStyleSheets=[...document.adoptedStyleSheets,s];\
             document.__pluma=true}}catch(e){{}}}})({});",
            json(&css)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shield(list: &str) -> Shield {
        let mut engine = Engine::new();
        engine.add_list(list, false);
        Shield::new(engine)
    }

    #[test]
    fn scriptlet_script_follows_the_switches() {
        let mut s = shield("a.com##+js(set, x, 1)");
        let script = s.scriptlet_script().unwrap();
        assert!(script.contains("\\na.com\\t[\\\"set-constant\\\",\\\"x\\\",\\\"1\\\"]\\n"));
        assert!(script.trim_end().ends_with(",[]);"));
        s.allowed.insert("a.com".into());
        s.allowed.insert("b.com".into());
        assert!(s.scriptlet_script().unwrap().trim_end().ends_with(",[\"a.com\",\"b.com\"]);"));
        s.enabled = false;
        assert!(s.scriptlet_script().is_none());
        assert!(shield("||ads.com^").scriptlet_script().is_none());
    }

    #[test]
    fn built_in_list_covers_youtube() {
        let s = shield(include_str!("../../listas/basico.txt"));
        let script = s.scriptlet_script().expect("a lista básica traz remendos do YouTube");
        for needle in ["ytInitialPlayerResponse.adPlacements", "json-prune-fetch-response", "/youtubei/v1/player"] {
            assert!(script.contains(needle), "{needle}");
        }
        assert!(script.contains("youtube-nocookie.com"));
        assert_eq!(s.engine.ignored_count(), 0, "nenhuma linha da lista básica pode ser ignorada");
    }
}
