//! Modo leitura (F9) e impressão (Ctrl+P): rodam um script na página da aba ativa. Também o F12.

use super::{is_web, Browser, Effect, Panel};
use crate::reader;

impl Browser {
    /// Roda `script` na página da aba ativa, se for uma página da internet (ou arquivo) acordada.
    fn run_on_page(&mut self, script: &str) -> Vec<Effect> {
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        if !is_web(&tab.url) || !tab.awake {
            return Vec::new();
        }
        let id = tab.id;
        let mut effects = Vec::new();
        // com um painel aberto (configurações, histórico…) a página nem aparece: fecha o painel
        if self.panel != Panel::Closed {
            self.panel = Panel::Closed;
            effects.extend([Effect::Layout, Effect::Render]);
        }
        effects.push(Effect::PageScript {
            id,
            script: script.to_string(),
        });
        effects
    }

    /// O botão (ou F9): abre a página em modo leitura; apertar de novo fecha.
    pub(super) fn reader_toggle(&mut self) -> Vec<Effect> {
        self.run_on_page(reader::script())
    }

    /// F12 (ou Ctrl+Shift+I / Ctrl+Shift+C): abre as ferramentas do desenvolvedor da aba ativa. Só
    /// existe página para inspecionar se a aba não está em repouso.
    pub(super) fn devtools(&mut self) -> Vec<Effect> {
        match self.tab(self.active) {
            Some(tab) if tab.awake => vec![Effect::DevTools(tab.id)],
            _ => Vec::new(),
        }
    }

    /// Ctrl+P: janela de impressão (a impressora "Salvar como PDF" faz o PDF).
    pub(super) fn print_page(&mut self) -> Vec<Effect> {
        self.run_on_page(reader::PRINT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adblock::Engine;
    use crate::shield::Shield;
    use crate::store::Store;

    fn page() -> Browser {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        let id = b.active;
        b.navigating(id, "https://blog.example/post");
        b.loaded(id);
        b
    }

    fn script_of(fx: &[Effect]) -> Option<(usize, String)> {
        fx.iter().find_map(|e| match e {
            Effect::PageScript { id, script } => Some((*id as usize, script.clone())),
            _ => None,
        })
    }

    #[test]
    fn reader_and_print_run_on_the_active_web_page() {
        let mut b = page();
        let active = b.active as usize;
        let (id, script) = script_of(&b.command("reader", 1)).expect("leitura");
        assert_eq!(id, active);
        assert_eq!(script, reader::script());
        let (_, script) = script_of(&b.command("print", 2)).expect("impressão");
        assert_eq!(script, "window.print()");
    }

    #[test]
    fn nothing_runs_on_new_tabs_or_internal_pages() {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        assert!(b.command("reader", 1).is_empty(), "aba nova não tem texto");
        assert!(b.command("print", 1).is_empty());
        let id = b.active;
        b.navigating(id, "about:blank");
        assert!(b.command("reader", 2).is_empty());
    }

    #[test]
    fn an_open_panel_is_closed_first_so_the_page_is_visible() {
        let mut b = page();
        b.command("panel\tsettings", 3);
        assert_eq!(b.panel, Panel::Settings);
        let fx = b.command("reader", 4);
        assert_eq!(b.panel, Panel::Closed);
        assert!(fx.iter().any(|e| matches!(e, Effect::Layout)));
        assert!(script_of(&fx).is_some());
    }

    #[test]
    fn devtools_open_for_the_active_tab_only_when_it_has_a_page() {
        let mut b = page();
        let active = b.active;
        assert_eq!(b.command("devtools", 1), vec![Effect::DevTools(active)]);
        // também numa aba nova (a página "Nova aba" é uma página como as outras)
        b.command("new", 2);
        let fresh = b.active;
        assert_eq!(b.command("devtools", 3), vec![Effect::DevTools(fresh)]);
        // com um painel aberto nada muda na tela: só pede as ferramentas
        b.command("panel\tsettings", 4);
        assert_eq!(b.command("devtools", 5), vec![Effect::DevTools(fresh)]);
        assert_eq!(b.panel, Panel::Settings);
        // aba em repouso não tem página para inspecionar
        b.tab_mut(fresh).unwrap().awake = false;
        assert!(b.command("devtools", 6).is_empty());
    }

    #[test]
    fn devtools_shortcuts_are_f12_and_ctrl_shift_i_or_c() {
        assert_eq!(crate::shortcuts::command(0x7B, false, false, false), Some("devtools"));
        assert_eq!(crate::shortcuts::command('I' as u32, true, true, false), Some("devtools"));
        assert_eq!(crate::shortcuts::command('C' as u32, true, true, false), Some("devtools"));
        assert_eq!(crate::shortcuts::command('I' as u32, true, false, false), None);
    }

    #[test]
    fn shortcuts_are_f9_and_ctrl_p() {
        assert_eq!(crate::shortcuts::command(0x78, false, false, false), Some("reader"));
        assert_eq!(crate::shortcuts::command('P' as u32, true, false, false), Some("print"));
        // Ctrl+Shift+P e Alt+P não são da impressão
        assert_eq!(crate::shortcuts::command('P' as u32, true, true, false), None);
    }
}
