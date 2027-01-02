//! Como as páginas ficam na janela: abas verticais e tela dividida (duas páginas lado a lado).

use super::groups::Context;
use super::{Area, Browser, Effect, Id, Panel};

/// Largura da coluna de abas, em pixels lógicos, quando as abas são verticais.
pub const SIDEBAR_WIDTH: f64 = 220.0;
/// Altura da barra de endereço (sem as abas) nesse modo.
pub const VERTICAL_BAR_HEIGHT: f64 = 46.0;
/// Altura da faixa do menu de contexto (grupos de abas).
pub const CONTEXT_HEIGHT: f64 = 40.0;
/// Espaço entre as duas páginas da tela dividida, em pixels da tela.
const SPLIT_GAP: u32 = 4;

/// A parte de `area` que a "Página para celular" usa: a largura de um celular, no meio (ou a área
/// toda, se ela for mais estreita que isso).
pub fn phone_area(area: Area, scale: f64) -> Area {
    let width = ((crate::mobile::PHONE_WIDTH * scale).round() as u32).clamp(1, area.width.max(1));
    Area {
        x: area.x + (area.width - width.min(area.width)) / 2,
        width: width.min(area.width),
        ..area
    }
}

impl Browser {
    /// A aba está numa das duas metades da tela dividida?
    pub fn in_split(&self, id: Id) -> bool {
        self.split.is_some_and(|(left, right)| id == left || id == right)
    }

    /// Abas que aparecem na janela agora.
    pub fn visible_tabs(&self) -> Vec<Id> {
        match self.split {
            Some((left, right)) => vec![left, right],
            None => vec![self.active],
        }
    }

    /// Onde fica cada página dentro da área `page`.
    pub fn panes(&self, page: Area) -> Vec<(Id, Area)> {
        let alone = self.video_fullscreen || self.window_fullscreen || self.panel != Panel::Closed;
        match self.split {
            Some((left, right)) if !alone && page.width > 2 * SPLIT_GAP => {
                let half = (page.width - SPLIT_GAP) / 2;
                vec![
                    (left, Area { width: half, ..page }),
                    (
                        right,
                        Area {
                            x: page.x + half + SPLIT_GAP,
                            width: page.width - half - SPLIT_GAP,
                            ..page
                        },
                    ),
                ]
            }
            _ => vec![(self.active, page)],
        }
    }

    pub(super) fn vertical_command(&mut self, arg: &str) -> Vec<Effect> {
        self.store.config.vertical_tabs = arg == "1";
        self.save_config();
        vec![Effect::Layout, Effect::Render]
    }

    /// Liga ou desliga a tela dividida. `partner` é a aba que vai ao lado da ativa; sem ela,
    /// vai a aba seguinte (ou uma aba nova, se não houver outra).
    pub(super) fn split_command(&mut self, partner: Option<Id>) -> Vec<Effect> {
        let active = self.active;
        if self.split.is_some() {
            self.split = None;
            return vec![
                Effect::Show(active),
                Effect::Layout,
                Effect::Render,
                Effect::FocusPage(active),
            ];
        }
        if self.panel != Panel::Closed || self.tab(active).is_none() {
            return Vec::new();
        }
        let mut fresh = false;
        let partner = match partner {
            Some(p) if p != active && self.tab(p).is_some() => p,
            Some(_) => return Vec::new(),
            None => {
                let next = self
                    .tabs
                    .iter()
                    .skip_while(|t| t.id != active)
                    .nth(1)
                    .or_else(|| self.tabs.iter().find(|t| t.id != active))
                    .map(|t| t.id);
                match next {
                    Some(id) => id,
                    None => {
                        fresh = true;
                        self.push_tab("", "", false)
                    }
                }
            }
        };
        let mut effects = Vec::new();
        if let Some(t) = self.tab_mut(partner) {
            if !t.awake {
                t.awake = true;
                t.zoom = 100;
                t.loading = !t.url.is_empty();
                effects.push(Effect::Create {
                    id: partner,
                    private: t.private,
                });
                effects.push(Effect::Load {
                    id: partner,
                    url: t.url.clone(),
                });
            }
        }
        self.expand_group_of(partner);
        self.context = Context::None;
        self.split = Some((active, partner));
        if fresh {
            // a metade nova está vazia: o cursor vai para o endereço dela
            self.active = partner;
            effects.push(Effect::FocusAddress);
        }
        effects.extend([Effect::Show(self.active), Effect::Layout, Effect::Render]);
        effects
    }

    /// O usuário clicou numa das páginas da tela dividida: é ela que a barra de endereço
    /// passa a controlar.
    pub fn pane_focused(&mut self, id: Id) -> Vec<Effect> {
        if !self.in_split(id) || id == self.active || self.panel != Panel::Closed {
            return Vec::new();
        }
        let mut effects = self.end_find(self.active);
        self.active = id;
        self.context = Context::None;
        self.video_fullscreen = false;
        effects.extend([Effect::Layout, Effect::Render]);
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adblock::Engine;
    use crate::shield::Shield;
    use crate::store::Store;

    fn browser(n: u32) -> Browser {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        b.command("go\texemplo1.com", 1);
        for i in 2..=n {
            b.command("new", 1);
            b.command(&format!("go\texemplo{i}.com"), 1);
        }
        b
    }

    const WINDOW: Area = Area {
        x: 0,
        y: 0,
        width: 1200,
        height: 800,
    };

    #[test]
    fn vertical_tabs_leave_the_toolbar_over_the_whole_window() {
        let mut b = browser(1);
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!((ui.unwrap().height, page.unwrap().x, page.unwrap().y), (84, 0, 84));
        b.command("vertical\t1", 2);
        assert!(b.store.config.vertical_tabs && b.state_json().contains("\"vertical\":true"));
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!(ui, Some(WINDOW), "a barra cobre tudo; as páginas ficam por cima");
        assert_eq!(page, Some(Area { x: 220, y: 46, width: 980, height: 754 }));
        // escala do Windows (150%) e faixas extras (busca + menu)
        b.command("find", 3);
        b.command("group-new\t1", 3);
        let (_, page) = b.layout(1200, 800, 1.5);
        let page = page.unwrap();
        assert_eq!((page.x, page.y), (330, ((46.0 + 40.0 + 40.0) * 1.5) as u32));
        assert_eq!(page.x + page.width, 1200);
        // painel aberto, tela cheia: iguais ao modo normal
        b.command("panel\thistory", 4);
        assert_eq!(b.layout(1200, 800, 1.0), (Some(WINDOW), None));
        b.command("panel\tnone", 4);
        b.command("vertical\t0", 5);
        assert!(!b.store.config.vertical_tabs);
        let (ui, _) = b.layout(1200, 800, 1.0);
        assert!(ui.unwrap().height < 800);
        // sobrevive ao reinício
        b.command("vertical\t1", 6);
        assert!(crate::store::Config::parse(&b.store.config.serialize()).vertical_tabs);
        assert!(!crate::store::Config::parse("busca=google\n").vertical_tabs);
        // janelas minúsculas não estouram
        let (ui, page) = b.layout(100, 50, 1.0);
        let page = page.unwrap();
        assert!(ui.is_some() && page.x <= 100 && page.y <= 50 && page.x + page.width <= 100 && page.y + page.height <= 50);
    }

    #[test]
    fn a_phone_page_is_phone_wide_in_the_middle_and_the_bar_paints_the_sides() {
        let mut b = browser(2);
        b.command("select\t1", 2);
        // desligada: tudo como sempre (barra só em cima)
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!((ui.unwrap().height, page.unwrap().width), (84, 1200));
        b.command("mobile", 3);
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!(ui, Some(WINDOW), "a barra cobre a janela para pintar o fundo dos lados");
        assert_eq!(page, Some(Area { x: 405, y: 84, width: 390, height: 716 }));
        // escala do Windows (150%): 390 pixels lógicos = 585 da tela
        let (_, page) = b.layout(1200, 800, 1.5);
        let page = page.unwrap();
        assert_eq!((page.width, page.x), (585, (1200 - 585) / 2));
        assert_eq!(page.x * 2 + page.width, 1200 - 1, "no meio (a sobra de um ponto vai para a direita)");
        // janela mais estreita que um celular: a página usa a largura toda
        let (_, page) = b.layout(300, 800, 1.0);
        assert_eq!((page.unwrap().x, page.unwrap().width), (0, 300));
        // só vale para a aba em que foi ligada
        b.command("select\t2", 4);
        assert_eq!(b.layout(1200, 800, 1.0).1.unwrap().width, 1200);
        assert!(b.state_json().contains("\"phone\":false"));
        b.command("select\t1", 5);
        assert!(b.state_json().contains("\"phone\":true"));
        // faixas extras (busca) empurram a página para baixo
        b.command("find", 6);
        assert_eq!(b.layout(1200, 800, 1.0).1.unwrap().y, 124);
        b.command("find-close", 7);
        // com as abas na vertical, o celular fica no meio do que sobra ao lado da coluna
        b.command("vertical\t1", 8);
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!(ui, Some(WINDOW));
        assert_eq!(page, Some(Area { x: 220 + (980 - 390) / 2, y: 46, width: 390, height: 754 }));
        b.command("vertical\t0", 9);
        // painel aberto e tela cheia continuam iguais ao modo normal
        b.command("panel\thistory", 10);
        assert_eq!(b.layout(1200, 800, 1.0), (Some(WINDOW), None));
        b.command("panel\tnone", 11);
        // na tela dividida as duas páginas ficam lado a lado, sem encolher
        b.command("split", 12);
        assert!(b.split.is_some());
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!(ui.unwrap().height, 84);
        assert_eq!(page.unwrap().width, 1200, "a área das duas páginas é a da janela");
        // desligar devolve a página à janela toda
        b.command("split", 13);
        b.command("mobile", 14);
        let (ui, page) = b.layout(1200, 800, 1.0);
        assert_eq!((ui.unwrap().height, page.unwrap().width), (84, 1200));
    }

    #[test]
    fn split_puts_two_tabs_side_by_side() {
        let mut b = browser(3);
        b.command("select\t1", 2);
        let fx = b.command("split", 3);
        assert_eq!(b.split, Some((1, 2)), "a aba seguinte vai ao lado");
        assert!(fx.contains(&Effect::Create { id: 2, private: false }) == false, "a aba 2 já estava acordada");
        assert!(fx.contains(&Effect::Layout) && b.state_json().contains("\"split\":[1,2]"));
        let panes = b.panes(Area { x: 0, y: 84, width: 1000, height: 600 });
        assert_eq!(
            panes,
            vec![
                (1, Area { x: 0, y: 84, width: 498, height: 600 }),
                (2, Area { x: 502, y: 84, width: 498, height: 600 }),
            ]
        );
        assert_eq!(b.visible_tabs(), [1, 2]);
        // clicar na página da direita passa o controle da barra para ela
        assert!(b.pane_focused(1).is_empty(), "já é a ativa");
        let fx = b.pane_focused(2);
        assert_eq!(b.active, 2);
        assert!(fx.contains(&Effect::Render) && b.split == Some((1, 2)));
        assert!(b.pane_focused(3).is_empty(), "aba fora da tela dividida não conta");
        // escolher uma das duas pelo tab mantém a tela dividida; outra aba sai dela
        b.command("select\t1", 4);
        assert_eq!(b.split, Some((1, 2)));
        b.command("select\t3", 5);
        assert_eq!(b.split, None);
        assert_eq!(b.panes(WINDOW), vec![(3, WINDOW)]);
        // desligar
        b.command("select\t1", 6);
        b.command("split", 6);
        assert!(b.split.is_some());
        let fx = b.command("split", 7);
        assert_eq!(b.split, None);
        assert!(fx.contains(&Effect::FocusPage(1)));
    }

    #[test]
    fn split_with_a_chosen_tab_wakes_it_and_new_tab_is_made_when_alone() {
        let mut b = browser(3);
        b.command("sleep\t2", 1);
        b.put_to_sleep(2);
        assert!(!b.tab(2).unwrap().awake);
        b.command("select\t1", 2);
        let fx = b.command("split-with\t2", 3);
        assert!(fx.contains(&Effect::Create { id: 2, private: false }));
        assert!(fx.contains(&Effect::Load { id: 2, url: "https://exemplo2.com".into() }) || fx.iter().any(|e| matches!(e, Effect::Load { id: 2, .. })));
        assert_eq!(b.split, Some((1, 2)));
        // a metade da direita nunca dorme enquanto está na tela
        assert!(b.put_to_sleep(2).is_empty());
        assert!(!b.sleep_candidates(u64::MAX).contains(&2));
        b.command("split", 4);
        // sem outra aba: abre uma nova e leva o cursor ao endereço
        let mut one = browser(1);
        let fx = one.command("split", 2);
        assert_eq!(one.tabs.len(), 2);
        assert_eq!(one.split, Some((1, 2)));
        assert_eq!(one.active, 2);
        assert!(fx.contains(&Effect::FocusAddress) && fx.contains(&Effect::Create { id: 2, private: false }));
        // pedidos inválidos
        assert!(browser(2).command("split-with\t2", 3).is_empty(), "consigo mesma");
        assert!(browser(2).command("split-with\t99", 3).is_empty());
        assert!(browser(2).command("split-with\tx", 3).is_empty());
    }

    #[test]
    fn split_ends_when_one_side_closes_or_the_view_changes() {
        let mut b = browser(3);
        b.command("select\t1", 1);
        b.command("split", 1);
        let fx = b.command("close\t2", 2);
        assert_eq!(b.split, None, "fechar a outra metade desfaz a divisão");
        assert!(fx.contains(&Effect::Layout));
        assert_eq!(b.active, 1);
        b.command("split", 3);
        assert_eq!(b.split, Some((1, 3)));
        b.command("close\t1", 4);
        assert_eq!(b.split, None);
        // painel, tela cheia: só a ativa aparece
        let mut c = browser(2);
        c.command("select\t1", 1);
        c.command("split", 1);
        assert_eq!(c.panes(WINDOW).len(), 2);
        c.command("fullscreen", 2);
        assert_eq!(c.panes(WINDOW), vec![(1, WINDOW)]);
        c.command("fullscreen", 3);
        c.command("panel\thistory", 3);
        assert_eq!(c.panes(WINDOW).len(), 1);
        assert!(c.pane_focused(2).is_empty(), "com painel aberto o foco da página não troca a aba");
        // faixa estreita demais não divide
        c.command("panel\tnone", 4);
        assert_eq!(c.panes(Area { x: 0, y: 0, width: 6, height: 10 }).len(), 1);
        // não dá para dividir com painel aberto
        c.command("split", 5);
        c.command("panel\tsettings", 5);
        assert!(c.command("split", 6).is_empty());
    }

    #[test]
    fn split_and_find_follow_the_focused_pane() {
        let mut b = browser(2);
        b.command("select\t1", 1);
        b.command("split", 1);
        b.command("find", 2);
        assert!(b.find.open);
        let fx = b.pane_focused(2);
        assert!(!b.find.open, "a busca é da página que perdeu o foco");
        assert!(fx.contains(&Effect::FindStop(1)));
    }
}
