//! Atualização do próprio Pluma: procurar versão nova no GitHub, baixar, avisar o que mudou e
//! mostrar as novidades depois de cada atualização.
//!
//! A rede e a troca do programa são da parte do Windows; aqui só se decide o que fazer em cada
//! etapa e o que mostrar para a pessoa.

use super::groups::Context;
use super::{Browser, Effect, Id};
use crate::text::json;
use crate::update::{self, Release};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    /// Há uma versão nova, ainda não baixada.
    Available,
    Downloading,
    /// A versão nova já está baixada e conferida, esperando a reinicialização.
    Ready,
}

#[derive(Debug, Default)]
pub struct UpdateState {
    pub phase: Phase,
    pub release: Option<Release>,
    /// Frase de situação (aparece nas configurações e, se houver falha, na faixa).
    pub note: String,
    /// A pessoa fechou a faixa ("Depois"): não volta até a próxima versão.
    pub dismissed: Option<String>,
}

const NOTES_PREVIEW: usize = 500;

impl UpdateState {
    pub fn json(&self) -> String {
        let phase = match self.phase {
            Phase::Idle => "idle",
            Phase::Checking => "checking",
            Phase::Available => "available",
            Phase::Downloading => "downloading",
            Phase::Ready => "ready",
        };
        let (version, preview) = self.release.as_ref().map_or((String::new(), String::new()), |r| {
            (r.version.clone(), preview(&r.notes))
        });
        format!(
            "{{\"phase\":\"{phase}\",\"current\":{},\"version\":{},\"note\":{},\"preview\":{}}}",
            json(update::version()),
            json(&version),
            json(&self.note),
            json(&preview)
        )
    }
}

/// Começo do texto de novidades, sem marcas de Markdown, para a faixa e as configurações.
fn preview(notes: &str) -> String {
    let plain: Vec<String> = notes
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']).replace("**", "").replace('`', ""))
        .filter(|l| !l.is_empty())
        .collect();
    let mut text = plain.join(" · ");
    if text.chars().count() > NOTES_PREVIEW {
        text = text.chars().take(NOTES_PREVIEW).collect::<String>() + "…";
    }
    text
}

impl Browser {
    /// `true` quando deve procurar versão nova sozinho agora (ligado, parado e já passou o tempo).
    pub fn update_due(&self, wall_clock: u64) -> bool {
        self.store.config.auto_update
            && self.update.phase == Phase::Idle
            && update::due(self.store.config.update_checked, wall_clock)
    }

    /// A parte do Windows chama de tempos em tempos: procura versão nova quando for a hora.
    pub fn update_poll(&mut self, wall_clock: u64) -> Vec<Effect> {
        if !self.update_due(wall_clock) {
            return Vec::new();
        }
        // marca já, para não repetir a checagem enquanto a primeira não voltou (nem se ela falhar)
        self.store.config.update_checked = wall_clock;
        self.store.config_changed = true;
        self.update.phase = Phase::Checking;
        self.update.note.clear();
        vec![Effect::UpdateCheck { manual: false }, Effect::Render]
    }

    /// O botão "Procurar agora".
    pub(super) fn update_check_now(&mut self) -> Vec<Effect> {
        if matches!(self.update.phase, Phase::Checking | Phase::Downloading) {
            return Vec::new();
        }
        if self.update.phase == Phase::Ready {
            return self.update_show(Vec::new());
        }
        self.update.phase = Phase::Checking;
        self.update.note.clear();
        vec![Effect::UpdateCheck { manual: true }, Effect::Render]
    }

    /// Resultado da procura (feita em outro fio).
    pub fn update_checked(&mut self, result: Result<Release, String>, manual: bool, wall_clock: u64) -> Vec<Effect> {
        if self.update.phase != Phase::Checking {
            return Vec::new();
        }
        self.store.config.update_checked = wall_clock;
        self.store.config_changed = true;
        self.update.phase = Phase::Idle;
        match result {
            Ok(release) if update::is_newer(&release.version, update::version()) => {
                self.update.note = format!("Há uma versão nova do Pluma: {}.", release.version);
                self.update.release = Some(release.clone());
                self.update.phase = Phase::Available;
                // com a opção ligada, já baixa para deixar tudo pronto
                if self.store.config.auto_update {
                    return self.update_download();
                }
                self.update_show(Vec::new())
            }
            Ok(_) => {
                self.update.release = None;
                self.update.note = format!("Você já está na versão mais recente ({}).", update::version());
                vec![Effect::Render]
            }
            Err(error) => {
                self.update.release = None;
                self.update.note = if manual {
                    format!("Não consegui procurar versões novas: {error}")
                } else {
                    format!("A última procura automática de versões novas não funcionou: {error}")
                };
                vec![Effect::Render]
            }
        }
    }

    /// "Atualizar agora": baixa a versão que está à espera.
    pub(super) fn update_download(&mut self) -> Vec<Effect> {
        let Some(release) = self.update.release.clone() else {
            return Vec::new();
        };
        if self.update.phase != Phase::Available {
            return Vec::new();
        }
        self.update.phase = Phase::Downloading;
        self.update.note = format!("Baixando a versão {}…", release.version);
        let mut effects = vec![Effect::UpdateDownload(release)];
        effects.extend(self.update_show(Vec::new()));
        effects
    }

    /// A versão nova foi baixada e conferida (ou deu errado).
    pub fn update_downloaded(&mut self, result: Result<(), String>) -> Vec<Effect> {
        if self.update.phase != Phase::Downloading {
            return Vec::new();
        }
        let version = self.update.release.as_ref().map_or(String::new(), |r| r.version.clone());
        match result {
            Ok(()) => {
                self.update.phase = Phase::Ready;
                self.update.note = format!("A versão {version} está pronta. Ela entra quando você reiniciar o Pluma.");
            }
            Err(error) => {
                self.update.phase = Phase::Available;
                self.update.note = format!("Não consegui baixar a versão {version}: {error}");
            }
        }
        self.update_show(Vec::new())
    }

    /// "Reiniciar agora".
    pub(super) fn update_restart(&mut self) -> Vec<Effect> {
        if self.update.phase != Phase::Ready {
            return Vec::new();
        }
        vec![Effect::UpdateRestart]
    }

    /// O reinício não deu certo (por exemplo, sem permissão para trocar o programa).
    pub fn update_install_failed(&mut self, error: &str) -> Vec<Effect> {
        self.update.note = format!("Não consegui trocar o programa: {error}");
        self.update.phase = Phase::Available;
        self.update_show(Vec::new())
    }

    /// Mostra a faixa de aviso quando há o que dizer (e a pessoa não a fechou).
    fn update_show(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        let version = self.update.release.as_ref().map(|r| r.version.clone());
        let hidden = version.is_some() && self.update.dismissed == version;
        let wants = matches!(self.update.phase, Phase::Available | Phase::Downloading | Phase::Ready) && !hidden;
        if wants && matches!(self.context, Context::None | Context::Update) {
            if self.context != Context::Update {
                self.context = Context::Update;
                effects.push(Effect::Layout);
            }
        } else if !wants && self.context == Context::Update {
            self.context = Context::None;
            effects.push(Effect::Layout);
        }
        effects.push(Effect::Render);
        effects
    }

    /// "Depois": fecha a faixa e só volta quando sair outra versão.
    pub(super) fn update_later(&mut self) -> Vec<Effect> {
        self.update.dismissed = self.update.release.as_ref().map(|r| r.version.clone());
        self.update_show(Vec::new())
    }

    /// Fechar a faixa pelo "x" ou pelo Esc vale como "Depois".
    pub(super) fn update_strip_closed(&mut self) {
        if self.context == Context::Update {
            self.update.dismissed = self.update.release.as_ref().map(|r| r.version.clone());
        }
    }

    fn page_tab(&mut self, html: String, now: u64) -> Vec<Effect> {
        let mut effects = self.open_tab("", false, now);
        let id: Id = self.active;
        effects.push(Effect::ShowPage { id, html });
        effects
    }

    /// "Ver novidades": o histórico de mudanças do programa.
    pub(super) fn update_news(&mut self, now: u64) -> Vec<Effect> {
        self.page_tab(update::changelog_page(), now)
    }

    /// "O que muda": o texto de novidades da versão que está à espera.
    pub(super) fn update_notes(&mut self, now: u64) -> Vec<Effect> {
        let Some(release) = self.update.release.clone() else {
            return Vec::new();
        };
        self.page_tab(update::release_page(&release), now)
    }

    /// Depois de cada atualização (e na primeira vez), abre uma aba com as novidades.
    pub fn whats_new(&mut self, now: u64) -> Vec<Effect> {
        if self.store.config.last_version == update::version() {
            return Vec::new();
        }
        self.store.config.last_version = update::version().to_string();
        self.store.config_changed = true;
        self.update_news(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adblock::Engine;
    use crate::shield::Shield;
    use crate::store::Store;

    fn browser() -> Browser {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        b
    }

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "## Novo\n- **Botão** de vídeo\n- Menos anúncios".into(),
            page: String::new(),
            exe_url: format!("https://github.com/a/b/releases/download/v{version}/pluma.exe"),
            exe_size: 5_000_000,
            hash_url: None,
        }
    }

    #[test]
    fn the_first_run_of_each_version_shows_the_news_once() {
        let mut b = browser();
        assert_eq!(b.store.config.last_version, "");
        let fx = b.whats_new(1);
        assert!(fx.iter().any(|e| matches!(e, Effect::ShowPage { html, .. } if html.contains("Novidades do Pluma"))));
        assert_eq!(b.store.config.last_version, update::version());
        assert!(b.store.config_changed);
        assert!(b.whats_new(2).is_empty(), "só uma vez");
        // a nova aba é a ativa e recebe a página
        let shown = fx.iter().find_map(|e| match e {
            Effect::ShowPage { id, .. } => Some(*id),
            _ => None,
        });
        assert_eq!(shown, Some(b.active));
        assert!(b.tabs.len() == 2);
        // depois de atualizar de verdade (versão salva é outra), mostra de novo
        b.store.config.last_version = "0.0.1".into();
        assert!(!b.whats_new(3).is_empty());
    }

    #[test]
    fn automatic_checks_run_only_when_on_idle_and_due() {
        let mut b = browser();
        assert!(b.update_due(1_000));
        let fx = b.update_poll(1_000);
        assert_eq!(fx, vec![Effect::UpdateCheck { manual: false }, Effect::Render]);
        assert_eq!(b.store.config.update_checked, 1_000);
        assert!(b.update_poll(1_001).is_empty(), "uma checagem por vez");
        b.update.phase = Phase::Idle;
        assert!(b.update_poll(1_000 + update::CHECK_EVERY - 1).is_empty());
        assert!(!b.update_poll(1_000 + update::CHECK_EVERY).is_empty());
        // desligado: nunca sozinho
        let mut off = browser();
        off.store.config.auto_update = false;
        assert!(off.update_poll(1_000).is_empty());
    }

    #[test]
    fn a_newer_version_is_downloaded_when_automatic_and_offered_when_not() {
        let mut b = browser();
        b.update_poll(10);
        let fx = b.update_checked(Ok(release("99.0.0")), false, 11);
        assert_eq!(b.update.phase, Phase::Downloading);
        assert!(fx.iter().any(|e| matches!(e, Effect::UpdateDownload(r) if r.version == "99.0.0")));
        assert_eq!(b.context, Context::Update, "a faixa aparece enquanto baixa");
        let fx = b.update_downloaded(Ok(()));
        assert_eq!((b.update.phase, b.context), (Phase::Ready, Context::Update));
        assert!(fx.contains(&Effect::Render));
        assert!(b.state_json().contains("\"update\":{\"phase\":\"ready\""));
        // reiniciar só depois de pronto
        assert_eq!(b.command("update-restart", 1), vec![Effect::UpdateRestart]);

        // com a opção desligada, só avisa; a pessoa decide
        let mut manual = browser();
        manual.store.config.auto_update = false;
        manual.command("update-check", 1);
        assert_eq!(manual.update.phase, Phase::Checking);
        let fx = manual.update_checked(Ok(release("99.0.0")), true, 11);
        assert_eq!((manual.update.phase, manual.context), (Phase::Available, Context::Update));
        assert!(!fx.iter().any(|e| matches!(e, Effect::UpdateDownload(_))));
        assert!(manual.command("update-restart", 2).is_empty(), "ainda não baixou");
        let fx = manual.command("update-now", 3);
        assert!(fx.iter().any(|e| matches!(e, Effect::UpdateDownload(_))));
        assert_eq!(manual.update.phase, Phase::Downloading);
        assert!(manual.command("update-now", 4).is_empty(), "não baixa duas vezes");
    }

    #[test]
    fn same_or_older_versions_and_failures_only_leave_a_note() {
        for (result, manual, expected) in [
            (Ok(release(update::version())), true, "mais recente"),
            (Ok(release("0.0.1")), true, "mais recente"),
            (Err("sem rede".to_string()), true, "Não consegui procurar"),
            (Err("sem rede".to_string()), false, "automática"),
        ] {
            let mut b = browser();
            b.command("update-check", 1);
            let fx = b.update_checked(result, manual, 50);
            assert_eq!(fx, vec![Effect::Render]);
            assert_eq!((b.update.phase, b.context), (Phase::Idle, Context::None));
            assert!(b.update.note.contains(expected), "{}", b.update.note);
            assert_eq!(b.store.config.update_checked, 50);
        }
        // um resultado que ninguém pediu não faz nada
        let mut b = browser();
        assert!(b.update_checked(Ok(release("99.0.0")), true, 1).is_empty());
        assert!(b.update_downloaded(Ok(())).is_empty());
    }

    #[test]
    fn a_failed_download_goes_back_to_offering_it() {
        let mut b = browser();
        b.update_poll(1);
        b.update_checked(Ok(release("99.0.0")), false, 2);
        b.update_downloaded(Err("o arquivo veio incompleto".into()));
        assert_eq!(b.update.phase, Phase::Available);
        assert!(b.update.note.contains("incompleto"));
        assert!(!b.command("update-now", 5).is_empty(), "dá para tentar de novo");
        // trocar o programa falhou depois de baixar
        b.update_downloaded(Ok(()));
        let fx = b.update_install_failed("sem permissão");
        assert_eq!(b.update.phase, Phase::Available);
        assert!(b.update.note.contains("sem permissão") && fx.contains(&Effect::Render));
    }

    #[test]
    fn later_hides_the_strip_until_another_version_comes() {
        let mut b = browser();
        b.store.config.auto_update = false;
        b.command("update-check", 1);
        b.update_checked(Ok(release("99.0.0")), true, 2);
        assert_eq!(b.context, Context::Update);
        let fx = b.command("update-later", 3);
        assert_eq!(b.context, Context::None);
        assert!(fx.contains(&Effect::Layout));
        // continua disponível nas configurações
        assert_eq!(b.update.phase, Phase::Available);
        assert!(b.state_json().contains("\"version\":\"99.0.0\""));
        // procurar de novo a mesma versão não reabre a faixa
        b.update.phase = Phase::Idle;
        b.command("update-check", 4);
        b.update_checked(Ok(release("99.0.0")), true, 5);
        assert_eq!(b.context, Context::None);
        b.update.phase = Phase::Idle;
        b.command("update-check", 6);
        b.update_checked(Ok(release("99.1.0")), true, 7);
        assert_eq!(b.context, Context::Update, "outra versão, a faixa volta");
    }

    #[test]
    fn the_strip_never_steals_another_menu_and_news_pages_open_in_a_tab() {
        let mut b = browser();
        b.store.config.auto_update = false;
        b.command("new", 1);
        let tab = b.active;
        b.command(&format!("tab-menu\t{tab}"), 2);
        assert_eq!(b.context, Context::Tab(tab));
        b.command("update-check", 3);
        b.update_checked(Ok(release("99.0.0")), true, 4);
        assert_eq!(b.context, Context::Tab(tab), "o menu aberto fica");
        // notas da versão e histórico abrem numa aba
        let before = b.tabs.len();
        let fx = b.command("update-notes", 5);
        assert_eq!(b.tabs.len(), before + 1);
        assert!(fx.iter().any(|e| matches!(e, Effect::ShowPage { html, .. } if html.contains("99.0.0"))));
        let fx = b.command("update-news", 6);
        assert!(fx.iter().any(|e| matches!(e, Effect::ShowPage { html, .. } if html.contains("Novidades"))));
        // sem versão à espera, "o que muda" não faz nada
        let mut c = browser();
        assert!(c.command("update-notes", 1).is_empty());
    }

    #[test]
    fn the_state_carries_a_plain_text_preview_of_the_notes() {
        let mut b = browser();
        b.store.config.auto_update = false;
        b.command("update-check", 1);
        b.update_checked(Ok(Release { notes: "<b>x</b>\n- **Item** um\n- `dois`".into(), ..release("99.0.0") }), true, 2);
        let state = b.state_json();
        assert!(state.contains("\"preview\":\"\\u003cb\\u003ex\\u003c/b\\u003e · Item um · dois\""), "{state}");
        let long = Release { notes: "palavra ".repeat(200), ..release("99.0.0") };
        assert!(preview(&long.notes).chars().count() <= NOTES_PREVIEW + 1);
    }
}
