//! O botão de imagem sobre imagem (PiP): acha os vídeos da página, deixa escolher quando há mais
//! de um e faz o vídeo escolhido flutuar.
//!
//! O Chromium só deixa um vídeo flutuar depois de um clique de verdade na página. Por isso o fluxo é:
//! a barra pede a lista de vídeos; com o vídeo escolhido, a página o traz para a tela e diz onde ele
//! está; o Pluma faz então um clique nesse ponto (pelo protocolo de depuração do WebView2). Se o clique
//! não chegar ao vídeo, aparece sobre ele o botão "Flutuar este vídeo", para a pessoa clicar.

use super::groups::Context;
use super::{is_web, Browser, Effect, Id, Panel};
use crate::pip::{self, Item, Message};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    /// Esperando a página contar quais vídeos tem.
    Scanning,
    /// Mais de um vídeo: a barra mostra a lista.
    Choosing,
    /// Vídeo escolhido: esperando a posição e o clique.
    Arming,
    /// Plano B: o botão sobre o vídeo está na tela, esperando o clique da pessoa.
    Fallback,
}

#[derive(Debug, Default)]
pub struct PipState {
    pub token: String,
    pub tab: Id,
    pub phase: Phase,
    pub items: Vec<Item>,
    pub chosen: Option<Item>,
    pub note: String,
}

impl PipState {
    /// O que a barra mostra (a faixa de vídeos ou o aviso).
    pub fn json(&self) -> String {
        let items: Vec<String> = self.items.iter().enumerate().map(|(n, i)| i.json(n)).collect();
        let phase = match self.phase {
            Phase::Scanning => "scan",
            Phase::Choosing => "choose",
            Phase::Arming => "busy",
            Phase::Fallback => "fallback",
            Phase::Idle => "idle",
        };
        format!(
            "{{\"phase\":\"{phase}\",\"items\":[{}],\"note\":{}}}",
            items.join(","),
            crate::text::json(&self.note)
        )
    }
}

const HINT_BUTTON: &str = "Clique no botão “Flutuar este vídeo” que apareceu sobre o vídeo.";

impl Browser {
    /// O botão da barra: procura os vídeos da página (ou fecha a faixa, se já estiver aberta).
    pub(super) fn pip_toggle(&mut self) -> Vec<Effect> {
        if self.context == Context::Pip {
            self.pip = PipState::default();
            self.context = Context::None;
            return vec![Effect::Layout, Effect::Render];
        }
        let Some(tab) = self.tab(self.active) else {
            return Vec::new();
        };
        if !is_web(&tab.url) || !tab.awake {
            return Vec::new();
        }
        let id = tab.id;
        let token = pip::new_token();
        let script = pip::scan_script(&token);
        self.pip = PipState {
            token,
            tab: id,
            phase: Phase::Scanning,
            ..PipState::default()
        };
        self.panel = Panel::Closed;
        self.context = Context::Pip;
        vec![Effect::Layout, Effect::Render, Effect::PipScript { id, script }]
    }

    /// Uma opção da faixa foi escolhida (`n` é a posição na lista).
    pub(super) fn pip_pick(&mut self, arg: &str) -> Vec<Effect> {
        if self.pip.phase != Phase::Choosing {
            return Vec::new();
        }
        let Some(item) = arg
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| self.pip.items.get(n))
            .cloned()
        else {
            return Vec::new();
        };
        self.pip_arm(item)
    }

    fn pip_arm(&mut self, item: Item) -> Vec<Effect> {
        let id = self.pip.tab;
        let script = pip::arm_script(&self.pip.token, &item);
        self.pip.phase = Phase::Arming;
        self.pip.chosen = Some(item);
        self.pip.note.clear();
        self.context = Context::None;
        vec![Effect::PipScript { id, script }, Effect::Layout, Effect::Render]
    }

    /// Termina a operação e fecha a faixa.
    fn pip_close(&mut self) -> Vec<Effect> {
        let was_open = self.context == Context::Pip;
        self.pip = PipState::default();
        if was_open {
            self.context = Context::None;
            vec![Effect::Layout, Effect::Render]
        } else {
            vec![Effect::Render]
        }
    }

    /// Termina com um aviso para a pessoa (a faixa fica aberta mostrando-o).
    pub(super) fn pip_fail(&mut self, note: &str) -> Vec<Effect> {
        self.pip.phase = Phase::Idle;
        self.pip.items.clear();
        self.pip.chosen = None;
        self.pip.note = note.to_string();
        self.context = Context::Pip;
        vec![Effect::Layout, Effect::Render]
    }

    /// Plano B: mostra o botão sobre o vídeo.
    fn pip_fallback(&mut self) -> Vec<Effect> {
        let Some(item) = self.pip.chosen.clone() else {
            return self.pip_fail(&pip::failure_note(""));
        };
        let script = pip::fallback_script(&self.pip.token, &item);
        let id = self.pip.tab;
        self.pip.phase = Phase::Fallback;
        self.pip.note = HINT_BUTTON.to_string();
        self.context = Context::Pip;
        vec![Effect::PipScript { id, script }, Effect::Layout, Effect::Render]
    }

    /// A janela não conseguiu fazer o clique no vídeo: segue para o plano B.
    pub fn pip_click_failed(&mut self, id: Id) -> Vec<Effect> {
        if self.pip.phase != Phase::Arming || self.pip.tab != id {
            return Vec::new();
        }
        self.pip_fallback()
    }

    /// Mensagem da página para o botão (`pluma-pip<TAB>senha<TAB>tipo<TAB>json`). Só vale se
    /// vier da aba certa, com a senha da operação em andamento.
    pub(super) fn pip_message(&mut self, id: Id, body: &str) -> Vec<Effect> {
        let Some((token, message)) = pip::parse(body) else {
            return Vec::new();
        };
        if self.pip.phase == Phase::Idle || self.pip.tab != id || self.pip.token != token {
            return Vec::new();
        }
        match (message, self.pip.phase) {
            (Message::Scan { items, blocked }, Phase::Scanning) => {
                if items.is_empty() {
                    let note = if blocked > 0 {
                        pip::failure_note("policy")
                    } else {
                        "Não achei nenhum vídeo nesta página.".to_string()
                    };
                    return self.pip_fail(&note);
                }
                // um só vídeo tocando (ou um só vídeo) é o que a pessoa quer: vai direto
                let mut playing = items.iter().filter(|i| i.playing);
                let only_playing = match (playing.next(), playing.next()) {
                    (Some(item), None) => Some(item.clone()),
                    _ => None,
                };
                if let Some(item) = only_playing.or_else(|| (items.len() == 1).then(|| items[0].clone())) {
                    return self.pip_arm(item);
                }
                self.pip.items = items;
                self.pip.phase = Phase::Choosing;
                vec![Effect::Render]
            }
            (Message::Ready { x, y, w, h }, Phase::Arming) => {
                if self.active != id {
                    return self.pip_close();
                }
                // a página mede em pixels do site; o clique é em pixels da janela (com o zoom da aba)
                let scale = self.tab(id).map_or(100, |t| t.zoom).max(25) as f64 / 100.0;
                vec![Effect::PipClick {
                    id,
                    x: ((x + w / 2.0) * scale).round(),
                    y: ((y + h / 2.0) * scale).round(),
                }]
            }
            (Message::Done { ok: true, .. }, Phase::Arming | Phase::Fallback) => self.pip_close(),
            (Message::Done { why, .. }, Phase::Arming) if pip::needs_fallback(&why) => self.pip_fallback(),
            // o botão do plano B só some sozinho depois de um tempo: sem aviso nenhum
            (Message::Done { why, .. }, Phase::Fallback) if why == "timeout" => self.pip_close(),
            (Message::Done { why, .. }, Phase::Arming | Phase::Fallback) => self.pip_fail(&pip::failure_note(&why)),
            _ => Vec::new(),
        }
    }

    /// A aba mudou de página ou foi trocada: a operação em andamento não vale mais.
    pub(super) fn pip_leave(&mut self, id: Id) {
        if self.pip.phase != Phase::Idle || self.context == Context::Pip {
            if self.pip.tab == id {
                self.pip = PipState::default();
                if self.context == Context::Pip {
                    self.context = Context::None;
                }
            }
        }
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
        b.navigating(id, "https://video.example/");
        b.loaded(id);
        b
    }

    fn scan_body(token: &str, items: &str) -> String {
        format!("pluma-pip\t{token}\tscan\t{{\"items\":[{items}],\"off\":0}}")
    }
    fn item(i: u32, on: bool, t: &str) -> String {
        format!(r#"{{"p":[],"i":{i},"w":640,"h":360,"on":{on},"mu":false,"pip":false,"t":"{t}","f":""}}"#)
    }
    fn script_of(fx: &[Effect]) -> String {
        fx.iter()
            .find_map(|e| match e {
                Effect::PipScript { script, .. } => Some(script.clone()),
                _ => None,
            })
            .expect("nenhum script para a página")
    }

    #[test]
    fn button_only_works_on_web_pages_and_toggles_the_strip() {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        assert!(b.command("pip", 1).is_empty(), "aba nova não tem vídeo");
        let mut b = page();
        b.command("panel\tsettings", 1);
        let fx = b.command("pip", 2);
        assert_eq!(b.panel, Panel::Closed, "o painel não pode esconder o vídeo");
        assert_eq!(b.context, Context::Pip);
        assert_eq!(b.pip.phase, Phase::Scanning);
        assert!(fx.contains(&Effect::Layout) && fx.contains(&Effect::Render));
        assert!(script_of(&fx).contains(&b.pip.token));
        let fx = b.command("pip", 3);
        assert_eq!(b.context, Context::None);
        assert_eq!(b.pip.phase, Phase::Idle);
        assert!(fx.contains(&Effect::Layout));
        // filme baixado, aberto do disco, também pode flutuar
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        let id = b.active;
        b.navigating(id, "file:///C:/filmes/aula.html");
        assert!(!b.command("pip", 2).is_empty());
    }

    #[test]
    fn one_playing_video_is_taken_straight_away() {
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        let body = scan_body(&token, &format!("{},{}", item(0, true, "Filme"), item(1, false, "Propaganda parada")));
        let fx = b.page_message(id, &body);
        assert_eq!(b.pip.phase, Phase::Arming, "só um está tocando: vai direto");
        assert_eq!(b.context, Context::None);
        assert!(script_of(&fx).contains("window.__plumaPip.arm(t,[],0)"));
        assert_eq!(b.pip.chosen.as_ref().map(|i| i.title.as_str()), Some("Filme"));
        // a página diz onde está: o clique cai no meio do vídeo
        let fx = b.page_message(id, &format!("pluma-pip\t{token}\tready\t{{\"x\":100,\"y\":50,\"w\":400,\"h\":200}}"));
        assert_eq!(fx, vec![Effect::PipClick { id, x: 300.0, y: 150.0 }]);
        // deu certo: tudo volta ao normal
        b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":true,\"why\":\"enter\"}}"));
        assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::None));
    }

    #[test]
    fn the_click_follows_the_zoom_of_the_tab() {
        let mut b = page();
        let id = b.active;
        b.tab_mut(id).unwrap().zoom = 150;
        b.command("pip", 1);
        let token = b.pip.token.clone();
        b.page_message(id, &scan_body(&token, &item(0, true, "Filme")));
        let fx = b.page_message(id, &format!("pluma-pip\t{token}\tready\t{{\"x\":100,\"y\":50,\"w\":400,\"h\":200}}"));
        assert_eq!(fx, vec![Effect::PipClick { id, x: 450.0, y: 225.0 }]);
    }

    #[test]
    fn a_single_paused_video_is_taken_too_and_several_make_a_list() {
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        b.page_message(id, &scan_body(&token, &item(3, false, "Único")));
        assert_eq!(b.pip.phase, Phase::Arming);

        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        let fx = b.page_message(id, &scan_body(&token, &format!("{},{},{}", item(0, true, "A"), item(1, true, "B"), item(2, false, "C"))));
        assert_eq!(fx, vec![Effect::Render]);
        assert_eq!((b.pip.phase, b.context), (Phase::Choosing, Context::Pip));
        assert_eq!(b.pip.items.len(), 3);
        assert!(b.state_json().contains("\"pip\":{\"phase\":\"choose\""));
        assert!(b.state_json().contains("\"kind\":\"pip\""));
        // escolher uma opção que não existe não faz nada
        assert!(b.command("pip-pick\t9", 2).is_empty());
        assert!(b.command("pip-pick\tabc", 2).is_empty());
        let fx = b.command("pip-pick\t1", 2);
        assert!(script_of(&fx).contains("window.__plumaPip.arm(t,[],1)"));
        assert_eq!((b.pip.phase, b.context), (Phase::Arming, Context::None));
        // escolher de novo (não está mais na lista) não faz nada
        assert!(b.command("pip-pick\t0", 3).is_empty());
    }

    #[test]
    fn no_videos_and_forbidden_videos_say_so() {
        for (off, expected) in [(0, "Não achei nenhum vídeo"), (2, "proibiu o modo flutuante")] {
            let mut b = page();
            b.command("pip", 1);
            let (id, token) = (b.active, b.pip.token.clone());
            b.page_message(id, &format!("pluma-pip\t{token}\tscan\t{{\"items\":[],\"off\":{off}}}"));
            assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::Pip));
            assert!(b.pip.note.contains(expected), "{}", b.pip.note);
            assert!(b.state_json().contains(expected));
            b.command("context-close", 2);
            assert_eq!((b.pip.note.as_str(), b.context), ("", Context::None));
        }
    }

    #[test]
    fn a_click_that_does_not_count_shows_the_button_over_the_video() {
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        b.page_message(id, &scan_body(&token, &item(0, true, "Filme")));
        // o Chromium não contou o clique
        let fx = b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":false,\"why\":\"NotAllowedError\"}}"));
        assert_eq!((b.pip.phase, b.context), (Phase::Fallback, Context::Pip));
        assert!(script_of(&fx).contains("window.__plumaPip.fallback(t,[],0)"));
        assert!(b.pip.note.contains("Flutuar este vídeo"));
        // a pessoa clicou no botão: deu certo
        b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":true,\"why\":\"enter\"}}"));
        assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::None));

        // o botão sumiu sozinho depois de um tempo: some também o aviso
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        b.page_message(id, &scan_body(&token, &item(0, true, "Filme")));
        b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":false,\"why\":\"timeout\"}}"));
        assert_eq!(b.pip.phase, Phase::Fallback);
        b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":false,\"why\":\"timeout\"}}"));
        assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::None));

        // a janela não conseguiu nem clicar
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        b.page_message(id, &scan_body(&token, &item(0, true, "Filme")));
        let fx = b.pip_click_failed(id);
        assert_eq!(b.pip.phase, Phase::Fallback);
        assert!(script_of(&fx).contains("fallback"));
        assert!(b.pip_click_failed(id).is_empty(), "só vale uma vez");
    }

    #[test]
    fn other_failures_are_explained_and_never_loop() {
        let mut b = page();
        b.command("pip", 1);
        let (id, token) = (b.active, b.pip.token.clone());
        b.page_message(id, &scan_body(&token, &item(0, true, "Filme")));
        b.page_message(id, &format!("pluma-pip\t{token}\tdone\t{{\"ok\":false,\"why\":\"InvalidStateError\"}}"));
        assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::Pip));
        assert!(b.pip.note.contains("não aceita ficar flutuando"));
        assert!(b.pip.items.is_empty() && b.pip.chosen.is_none());
        // depois disso, mensagens atrasadas não fazem nada
        assert!(b.page_message(id, &format!("pluma-pip\t{token}\tready\t{{\"x\":1,\"y\":1,\"w\":9,\"h\":9}}")).is_empty());
    }

    #[test]
    fn messages_with_the_wrong_token_tab_or_phase_are_ignored() {
        let mut b = page();
        let id = b.active;
        // sem operação em andamento
        assert!(b.page_message(id, &scan_body("qualquer", &item(0, true, "x"))).is_empty());
        b.command("pip", 1);
        let token = b.pip.token.clone();
        assert!(b.page_message(id, &scan_body("senha-errada", &item(0, true, "x"))).is_empty());
        assert!(b.page_message(id + 1, &scan_body(&token, &item(0, true, "x"))).is_empty());
        assert_eq!(b.pip.phase, Phase::Scanning);
        // a posição só vale depois de escolher o vídeo; "terminou" também
        let ready = format!("pluma-pip\t{token}\tready\t{{\"x\":1,\"y\":1,\"w\":9,\"h\":9}}");
        assert!(b.page_message(id, &ready).is_empty());
        let done = format!("pluma-pip\t{token}\tdone\t{{\"ok\":true,\"why\":\"enter\"}}");
        assert!(b.page_message(id, &done).is_empty());
        assert_eq!(b.pip.phase, Phase::Scanning);
        // a mesma senha não vale numa operação nova
        b.command("pip", 2);
        b.command("pip", 3);
        b.command("pip", 4);
        assert_ne!(b.pip.token, token);
        assert!(b.page_message(id, &scan_body(&token, &item(0, true, "x"))).is_empty());
    }

    #[test]
    fn leaving_the_page_or_the_tab_cancels_everything() {
        let mut b = page();
        let id = b.active;
        b.command("pip", 1);
        let token = b.pip.token.clone();
        b.navigating(id, "https://outro.example/");
        assert_eq!((b.pip.phase, b.context), (Phase::Idle, Context::None));
        assert!(b.page_message(id, &scan_body(&token, &item(0, true, "x"))).is_empty());

        // trocar de aba depois de escolher: a posição que chegar não vira clique
        let mut b = page();
        let first = b.active;
        b.command("pip", 1);
        let token = b.pip.token.clone();
        b.page_message(first, &scan_body(&token, &format!("{},{}", item(0, true, "A"), item(1, true, "B"))));
        b.command("pip-pick\t0", 2);
        b.command("new", 3);
        assert_ne!(b.active, first);
        let fx = b.page_message(first, &format!("pluma-pip\t{token}\tready\t{{\"x\":1,\"y\":1,\"w\":9,\"h\":9}}"));
        assert!(!fx.iter().any(|e| matches!(e, Effect::PipClick { .. })));

        // fechar a aba também
        let mut b = page();
        let first = b.active;
        b.command("new", 1);
        b.command(&format!("select\t{first}"), 2);
        b.command("pip", 3);
        b.command(&format!("close\t{first}"), 4);
        assert_eq!(b.context, Context::None);
    }
}
