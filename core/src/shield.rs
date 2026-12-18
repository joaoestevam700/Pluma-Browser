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
