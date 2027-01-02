//! Modo leitura (F9) e impressão (Ctrl+P): rodam um script na página da aba ativa. Também o F12.

use super::{is_web, Browser, Effect, Id, Panel};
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

    /// O botão "Página para celular" (ou Ctrl+Shift+M): liga ou desliga, na aba ativa, a simulação de
    /// celular. Quem faz o trabalho no motor é o Windows (`Effect::Mobile`); aqui ficam a escolha da
    /// aba e o tamanho da página (`Browser::layout` deixa a página com a largura de um celular).
    pub(super) fn mobile_toggle(&mut self) -> Vec<Effect> {
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        if !tab.awake {
            return Vec::new();
        }
        let (id, on) = (tab.id, !tab.mobile);
        if let Some(t) = self.tab_mut(id) {
            t.mobile = on;
        }
        // com um painel aberto (configurações, histórico…) a página nem aparece: fecha o painel
        self.panel = Panel::Closed;
        vec![
            Effect::Layout,
            Effect::Mobile {
                id,
                on,
                reload: true,
            },
            Effect::Render,
        ]
    }

    /// O motor não conseguiu trocar a simulação de celular desta página: a aba volta a ser normal
    /// (o botão se desliga e a página volta à largura da janela).
    pub fn mobile_failed(&mut self, id: Id) -> Vec<Effect> {
        match self.tab_mut(id) {
            Some(t) if t.mobile => {
                t.mobile = false;
                vec![Effect::Layout, Effect::Render]
            }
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
    fn page_for_phone_is_a_switch_on_the_active_tab() {
        let mut b = page();
        let id = b.active;
        assert!(!b.tab(id).unwrap().mobile && b.state_json().contains("\"phone\":false"));
        // ligar: ajusta o tamanho da página, pede ao motor (com recarga no fim) e redesenha a barra
        let fx = b.command("mobile", 1);
        assert_eq!(fx, vec![Effect::Layout, Effect::Mobile { id, on: true, reload: true }, Effect::Render]);
        assert!(b.tab(id).unwrap().mobile && b.state_json().contains("\"phone\":true"));
        // desligar
        let fx = b.command("mobile", 2);
        assert!(fx.contains(&Effect::Mobile { id, on: false, reload: true }) && fx.contains(&Effect::Layout));
        assert!(!b.tab(id).unwrap().mobile && b.state_json().contains("\"phone\":false"));
        // com um painel aberto, o painel fecha (a página precisa aparecer)
        b.command("panel\tsettings", 3);
        let fx = b.command("mobile", 4);
        assert_eq!(b.panel, Panel::Closed);
        assert!(fx.contains(&Effect::Mobile { id, on: true, reload: true }));
    }

    #[test]
    fn if_the_engine_refuses_the_phone_tab_goes_back_to_normal() {
        let mut b = page();
        let id = b.active;
        b.command("mobile", 1);
        assert!(b.mobile_failed(id + 9).is_empty(), "aba que não existe");
        assert_eq!(b.mobile_failed(id), vec![Effect::Layout, Effect::Render]);
        assert!(!b.tab(id).unwrap().mobile && b.state_json().contains("\"phone\":false"));
        assert!(b.mobile_failed(id).is_empty(), "já estava normal");
    }

    #[test]
    fn each_tab_has_its_own_phone_switch_and_the_navigation_keeps_it() {
        let mut b = page();
        let first = b.active;
        b.command("mobile", 1);
        b.command("new", 2);
        let second = b.active;
        assert!(!b.tab(second).unwrap().mobile, "aba nova começa normal");
        assert!(b.state_json().contains("\"phone\":false"));
        b.command("select\t1", 3);
        assert_eq!(b.active, first);
        assert!(b.state_json().contains("\"phone\":true"));
        // trocar de endereço na aba não desliga
        b.command("go\toutro.example", 4);
        assert!(b.tab(first).unwrap().mobile);
        // fechar a aba leva a escolha embora; a seguinte não herda
        b.command("close", 5);
        assert!(!b.state_json().contains("\"phone\":true"));
    }

    #[test]
    fn a_phone_tab_that_went_to_sleep_is_a_phone_again_before_its_page_loads() {
        let mut b = page();
        let first = b.active;
        b.command("mobile", 1);
        b.command("new", 2);
        assert!(b.put_to_sleep(first).contains(&Effect::Destroy(first)));
        assert!(b.tab(first).unwrap().mobile, "dormir não desliga");
        let fx = b.command(&format!("select\t{first}"), 3);
        let at = |want: &dyn Fn(&Effect) -> bool| fx.iter().position(want).expect("efeito");
        let create = at(&|e| matches!(e, Effect::Create { id, .. } if *id == first));
        let mobile = at(&|e| *e == Effect::Mobile { id: first, on: true, reload: false });
        let load = at(&|e| matches!(e, Effect::Load { id, .. } if *id == first));
        assert!(create < mobile && mobile < load, "{fx:?}");
    }

    #[test]
    fn page_for_phone_can_be_hidden_from_the_bar_and_has_a_shortcut() {
        let mut b = page();
        assert!(!b.state_json().contains("\"hiddenButtons\":[\"mobile\""));
        b.command("toolbar-button\tmobile\t0", 1);
        assert!(b.state_json().contains("\"hiddenButtons\":[\"mobile\"]"));
        b.command("toolbar-button\tmobile\t1", 2);
        assert!(b.state_json().contains("\"hiddenButtons\":[]"));
        assert_eq!(crate::shortcuts::command('M' as u32, true, true, false), Some("mobile"));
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
