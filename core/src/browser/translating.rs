//! Botão direito: traduzir a página inteira (pelo tradutor do Google) e procurar o texto escolhido.

use super::{Browser, Effect};
use crate::{translate, url};

/// O texto escolhido na página, limpo: uma linha só, sem controle, no máximo 200 letras.
fn clean_selection(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
}

impl Browser {
    /// Traduz a aba ativa para `language` (código da lista; vazio ou desconhecido usa o idioma
    /// das configurações). Se a página já é uma tradução, traduz de novo a partir do original.
    pub(super) fn translate_page(&mut self, language: &str) -> Vec<Effect> {
        let language = if translate::valid_language(language) {
            language.to_string()
        } else {
            self.store.config.translate_lang.clone()
        };
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        let current = tab.url.clone();
        let source = translate::original_url(&current).unwrap_or(current);
        match translate::translated_url(&source, &language) {
            Some(target) => self.navigate(target),
            None => self.pip_fail(
                "Só dá para traduzir páginas da internet com endereço https:// de um site comum (não vale para páginas do Pluma, arquivos nem endereços numéricos).",
            ),
        }
    }

    /// Volta da tradução para a página original.
    pub(super) fn translate_undo(&mut self) -> Vec<Effect> {
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        match translate::original_url(&tab.url) {
            Some(original) => self.navigate(original),
            None => Vec::new(),
        }
    }

    /// "Pesquisar «texto»": abre a busca do buscador escolhido numa aba nova.
    pub(super) fn search_selection(&mut self, text: &str, now: u64) -> Vec<Effect> {
        let text = clean_selection(text);
        if text.is_empty() {
            return Vec::new();
        }
        let private = self.tab(self.active).is_some_and(|t| t.private);
        let target = format!(
            "{}?q={}",
            url::search_action(&self.store.config.search),
            url::encode(&text)
        );
        self.open_tab(&target, private, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_is_flattened_and_cut() {
        assert_eq!(clean_selection("  olá \t mundo\n\nde novo \u{7} "), "olá mundo de novo");
        assert_eq!(clean_selection("\n\t "), "");
        assert_eq!(clean_selection(&"a".repeat(500)).chars().count(), 200);
    }
}
