//! Grupos de abas (nome, cor, recolher) e o menu de contexto de uma aba ou de um grupo.
//!
//! As abas de um mesmo grupo ficam sempre juntas, uma ao lado da outra. Todas as operações
//! daqui mantêm isso, e o que vem de um arquivo salvo é conferido antes de ser usado.

use std::collections::HashSet;

use super::{Browser, Effect, Id};
use crate::text::one_line;

pub const COLORS: [&str; 8] = [
    "cinza", "azul", "vermelho", "amarelo", "verde", "rosa", "roxo", "ciano",
];
const MAX_NAME: usize = 40;
const MAX_GROUPS: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    /// Posição em `COLORS`.
    pub color: usize,
    pub collapsed: bool,
}

/// O que o menu de contexto (a faixa embaixo da barra de endereço) está mostrando.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Context {
    #[default]
    None,
    Tab(Id),
    Group(u32),
    /// A faixa do botão de imagem sobre imagem (vídeos achados ou aviso).
    Pip,
    /// A faixa que avisa de uma versão nova do Pluma.
    Update,
}

impl Context {
    pub fn json(self) -> String {
        match self {
            Context::None => "{\"kind\":\"\",\"id\":0}".to_string(),
            Context::Tab(id) => format!("{{\"kind\":\"tab\",\"id\":{id}}}"),
            Context::Group(id) => format!("{{\"kind\":\"group\",\"id\":{id}}}"),
            Context::Pip => "{\"kind\":\"pip\",\"id\":0}".to_string(),
            Context::Update => "{\"kind\":\"update\",\"id\":0}".to_string(),
        }
    }
}

fn clean_name(raw: &str) -> String {
    let name: String = one_line(raw).trim().chars().take(MAX_NAME).collect();
    if name.is_empty() {
        "Grupo".to_string()
    } else {
        name
    }
}

pub fn group_json(g: &Group, count: usize) -> String {
    format!(
        "{{\"id\":{},\"name\":{},\"color\":{},\"collapsed\":{},\"count\":{count}}}",
        g.id,
        crate::text::json(&g.name),
        crate::text::json(COLORS[g.color.min(COLORS.len() - 1)]),
        g.collapsed
    )
}

impl Browser {
    fn group_pos(&self, group: u32) -> Option<usize> {
        self.groups.iter().position(|g| g.id == group)
    }

    pub fn tabs_in_group(&self, group: u32) -> Vec<Id> {
        self.tabs
            .iter()
            .filter(|t| t.group == group)
            .map(|t| t.id)
            .collect()
    }

    /// Põe a aba logo depois da última aba do grupo (menos ela mesma).
    fn move_to_end_of_group(&mut self, tab: Id, group: u32) {
        let Some(from) = self.tabs.iter().position(|t| t.id == tab) else {
            return;
        };
        let moved = self.tabs.remove(from);
        let at = self
            .tabs
            .iter()
            .rposition(|t| t.group == group)
            .map_or(from.min(self.tabs.len()), |i| i + 1);
        self.tabs.insert(at, moved);
    }

    /// Tira a aba do meio do grupo `old` pondo-a logo depois da última aba que sobrou nele,
    /// para as outras abas do grupo continuarem juntas.
    fn pull_out_of_group(&mut self, tab: Id, old: u32) {
        let Some(from) = self.tabs.iter().position(|t| t.id == tab) else {
            return;
        };
        let moved = self.tabs.remove(from);
        let at = self
            .tabs
            .iter()
            .rposition(|t| t.group == old)
            .map_or(from.min(self.tabs.len()), |i| i + 1);
        self.tabs.insert(at, moved);
    }

    /// Grupos sem nenhuma aba deixam de existir.
    pub(super) fn drop_empty_groups(&mut self) {
        let used: HashSet<u32> = self.tabs.iter().map(|t| t.group).collect();
        self.groups.retain(|g| used.contains(&g.id));
    }

    /// O menu de contexto de uma aba ou grupo que sumiu se fecha. `true` se mudou.
    pub(super) fn fix_context(&mut self) -> bool {
        let gone = match self.context {
            Context::None => false,
            Context::Tab(id) => self.tab(id).is_none(),
            Context::Group(g) => self.group_pos(g).is_none(),
            Context::Pip => self.tab(self.pip.tab).is_none(),
            Context::Update => false,
        };
        if gone {
            self.context = Context::None;
            if self.tab(self.pip.tab).is_none() {
                self.pip = super::floating::PipState::default();
            }
        }
        gone
    }

    /// Uma aba que vai ser mostrada não pode ficar escondida num grupo recolhido.
    pub(super) fn expand_group_of(&mut self, tab: Id) {
        let group = self.tab(tab).map_or(0, |t| t.group);
        if let Some(i) = self.group_pos(group) {
            self.groups[i].collapsed = false;
        }
    }

    /// Nova aba aberta a partir de outra (link em nova aba): fica no mesmo grupo.
    pub(super) fn join_group_of(&mut self, opener: Id, tab: Id) {
        let group = self.tab(opener).map_or(0, |t| t.group);
        if group == 0 || self.group_pos(group).is_none() {
            return;
        }
        if let Some(t) = self.tab_mut(tab) {
            t.group = group;
        }
        self.move_to_end_of_group(tab, group);
        // quem abriu pode estar numa aba de grupo recolhido; a aba nova está na tela
        if tab == self.active {
            self.expand_group_of(tab);
        }
    }

    pub(super) fn group_command(&mut self, name: &str, arg: &str, now: u64) -> Vec<Effect> {
        let (first, rest) = arg.split_once('\t').unwrap_or((arg, ""));
        let number = first.parse::<u32>().ok();
        let before = self.context;
        let tab_ok = number.filter(|id| self.tab(*id).is_some());
        let group_ok = number.filter(|id| self.group_pos(*id).is_some());
        let mut effects = Vec::new();
        match name {
            "tab-menu" => {
                let Some(id) = tab_ok else {
                    return Vec::new();
                };
                self.context = if before == Context::Tab(id) {
                    Context::None
                } else {
                    Context::Tab(id)
                };
            }
            "group-menu" => {
                let Some(id) = group_ok else {
                    return Vec::new();
                };
                self.context = if before == Context::Group(id) {
                    Context::None
                } else {
                    Context::Group(id)
                };
            }
            "context-close" => {
                self.update_strip_closed();
                self.context = Context::None;
                self.pip = super::floating::PipState::default();
            }
            "group-new" => {
                let Some(tab) = tab_ok else {
                    return Vec::new();
                };
                if self.groups.len() >= MAX_GROUPS {
                    return Vec::new();
                }
                let id = self.next_group;
                self.next_group += 1;
                let old = self.tab(tab).map_or(0, |t| t.group);
                if let Some(t) = self.tab_mut(tab) {
                    t.group = id;
                }
                self.groups.push(Group {
                    id,
                    name: format!("Grupo {id}"),
                    color: id as usize % COLORS.len(),
                    collapsed: false,
                });
                if old != 0 {
                    self.pull_out_of_group(tab, old);
                    self.drop_empty_groups();
                }
                // o menu do grupo novo já abre, para dar o nome
                self.context = Context::Group(id);
            }
            "group-add" => {
                let (Some(tab), Some(group)) = (tab_ok, rest.parse::<u32>().ok()) else {
                    return Vec::new();
                };
                if self.group_pos(group).is_none() || self.tab(tab).map_or(0, |t| t.group) == group {
                    return Vec::new();
                }
                let old = self.tab(tab).map_or(0, |t| t.group);
                if let Some(t) = self.tab_mut(tab) {
                    t.group = group;
                }
                self.move_to_end_of_group(tab, group);
                if old != 0 {
                    self.drop_empty_groups();
                }
                if tab == self.active {
                    self.expand_group_of(tab);
                }
                self.context = Context::None;
            }
            "group-remove" => {
                let Some(tab) = tab_ok else {
                    return Vec::new();
                };
                let old = self.tab(tab).map_or(0, |t| t.group);
                if old == 0 {
                    return Vec::new();
                }
                if let Some(t) = self.tab_mut(tab) {
                    t.group = 0;
                }
                // sai pela ponta do grupo, para as outras abas continuarem juntas
                self.pull_out_of_group(tab, old);
                self.drop_empty_groups();
                self.context = Context::None;
            }
            "group-rename" => {
                let Some(i) = group_ok.and_then(|g| self.group_pos(g)) else {
                    return Vec::new();
                };
                self.groups[i].name = clean_name(rest);
            }
            "group-color" => {
                let (Some(i), Some(color)) = (
                    group_ok.and_then(|g| self.group_pos(g)),
                    COLORS.iter().position(|c| *c == rest),
                ) else {
                    return Vec::new();
                };
                self.groups[i].color = color;
            }
            "group-toggle" => {
                let Some(group) = group_ok else {
                    return Vec::new();
                };
                let i = self.group_pos(group).unwrap_or(0);
                if self.groups[i].collapsed {
                    self.groups[i].collapsed = false;
                } else {
                    // a aba ativa não pode sumir: vai para a aba visível mais próxima
                    if self.tab(self.active).is_some_and(|t| t.group == group) {
                        let hidden = |b: &Browser, t: &super::Tab| {
                            t.group == group
                                || b.groups.iter().any(|g| g.id == t.group && g.collapsed)
                        };
                        let at = self.active_index();
                        let next = self.tabs[at..]
                            .iter()
                            .chain(self.tabs[..at].iter().rev())
                            .find(|t| !hidden(self, t))
                            .map(|t| t.id);
                        let Some(next) = next else {
                            return Vec::new();
                        };
                        self.groups[i].collapsed = true;
                        effects.extend(self.activate(next, now));
                    } else {
                        self.groups[i].collapsed = true;
                    }
                }
            }
            "group-ungroup" => {
                let Some(group) = group_ok else {
                    return Vec::new();
                };
                for t in self.tabs.iter_mut().filter(|t| t.group == group) {
                    t.group = 0;
                }
                self.drop_empty_groups();
                self.context = Context::None;
            }
            "group-close" => {
                let Some(group) = group_ok else {
                    return Vec::new();
                };
                self.context = Context::None;
                for id in self.tabs_in_group(group) {
                    effects.extend(self.close(id, now));
                }
            }
            _ => return Vec::new(),
        }
        if self.context != before {
            effects.push(Effect::Layout);
        }
        if !effects.contains(&Effect::Render) {
            effects.push(Effect::Render);
        }
        effects
    }

    // ----- guardar e restaurar -----

    /// O que vai para o disco: os grupos e, para cada aba salva (as mesmas de `sessao.tsv`),
    /// o número do grupo dela (0 = nenhum).
    pub(super) fn groups_text(&self) -> String {
        let mut out = String::new();
        for g in &self.groups {
            out.push_str(&format!(
                "G\t{}\t{}\t{}\t{}\n",
                g.id,
                g.color,
                u8::from(g.collapsed),
                g.name
            ));
        }
        let per_tab: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| !t.private && !t.url.is_empty())
            .map(|t| t.group.to_string())
            .collect();
        out.push_str(&format!("T\t{}\n", per_tab.join(",")));
        out
    }

    /// Aplica os grupos salvos às abas recém restauradas. Se o arquivo não combina com as abas
    /// (outro número de abas, grupo que não existe, abas de um grupo separadas), é ignorado.
    pub(super) fn restore_groups(&mut self, text: &str) {
        let mut groups: Vec<Group> = Vec::new();
        let mut per_tab: Option<Vec<u32>> = None;
        for line in text.lines() {
            let fields: Vec<&str> = line.splitn(5, '\t').collect();
            match fields.as_slice() {
                ["G", id, color, collapsed, name] => {
                    let (Ok(id), Ok(color)) = (id.parse::<u32>(), color.parse::<usize>()) else {
                        return;
                    };
                    if id == 0 || color >= COLORS.len() || groups.iter().any(|g| g.id == id) {
                        return;
                    }
                    groups.push(Group {
                        id,
                        name: clean_name(name),
                        color,
                        collapsed: *collapsed == "1",
                    });
                }
                ["T", list] => {
                    let parsed: Result<Vec<u32>, _> = list
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::parse)
                        .collect();
                    let Ok(parsed) = parsed else {
                        return;
                    };
                    per_tab = Some(parsed);
                }
                _ => {}
            }
        }
        let Some(per_tab) = per_tab else {
            return;
        };
        if per_tab.len() != self.tabs.len() || groups.len() > MAX_GROUPS {
            return;
        }
        // cada grupo existe e suas abas estão juntas
        let mut finished: HashSet<u32> = HashSet::new();
        let mut current = 0;
        for &g in &per_tab {
            if g != current {
                if current != 0 {
                    finished.insert(current);
                }
                if g != 0 && (finished.contains(&g) || !groups.iter().any(|x| x.id == g)) {
                    return;
                }
                current = g;
            }
        }
        for (tab, &g) in self.tabs.iter_mut().zip(&per_tab) {
            tab.group = g;
        }
        self.next_group = groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        self.groups = groups;
        self.drop_empty_groups();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adblock::Engine;
    use crate::shield::Shield;
    use crate::store::Store;

    /// Abas com endereço, para poderem ser salvas: ids 1..=n, nesta ordem.
    fn tabs(n: u32) -> Browser {
        let mut b = Browser::new(Store::in_memory(), Shield::new(Engine::new()));
        b.start(None, 0);
        b.command("go\texemplo1.com", 1);
        for i in 2..=n {
            b.command("new", 1);
            b.command(&format!("go\texemplo{i}.com"), 1);
        }
        b
    }

    fn order(b: &Browser) -> Vec<(Id, u32)> {
        b.tabs.iter().map(|t| (t.id, t.group)).collect()
    }

    /// As abas de cada grupo estão juntas e todo grupo existente tem abas.
    fn assert_sound(b: &Browser) {
        let mut seen: HashSet<u32> = HashSet::new();
        let mut current = 0;
        for t in &b.tabs {
            if t.group != current {
                assert!(t.group == 0 || seen.insert(t.group), "grupo {} separado: {:?}", t.group, order(b));
                current = t.group;
            }
        }
        for g in &b.groups {
            assert!(b.tabs.iter().any(|t| t.group == g.id), "grupo {} vazio", g.id);
        }
        for t in &b.tabs {
            assert!(t.group == 0 || b.groups.iter().any(|g| g.id == t.group));
        }
        if let Some((l, r)) = b.split {
            assert!(l != r && (b.active == l || b.active == r), "ativa fora da divisão {:?} {}", b.split, b.active);
            for id in [l, r] {
                assert!(b.tab(id).is_some_and(|t| t.awake), "metade {id} sem página");
            }
        }
        match b.context {
            Context::Tab(id) => assert!(b.tab(id).is_some()),
            Context::Group(g) => assert!(b.groups.iter().any(|x| x.id == g)),
            Context::Pip => assert!(b.tab(b.pip.tab).is_some()),
            Context::Update => {}
            Context::None => {}
        }
    }

    #[test]
    fn creating_adding_and_removing() {
        let mut b = tabs(4);
        // grupo novo com a aba 2: o menu do grupo abre para dar o nome
        let fx = b.command("group-new\t2", 5);
        assert!(fx.contains(&Effect::Layout) && fx.contains(&Effect::Render));
        assert_eq!(b.groups.len(), 1);
        assert_eq!(b.context, Context::Group(1));
        assert_eq!(b.groups[0].name, "Grupo 1");
        assert_eq!(order(&b), [(1, 0), (2, 1), (3, 0), (4, 0)]);
        // a aba 4 entra no grupo e vem para junto da 2
        b.command("group-add\t4\t1", 6);
        assert_eq!(order(&b), [(1, 0), (2, 1), (4, 1), (3, 0)]);
        // a aba 1 também
        b.command("group-add\t1\t1", 6);
        assert_eq!(order(&b), [(2, 1), (4, 1), (1, 1), (3, 0)]);
        // tirar do grupo: a aba sai pela ponta e as outras continuam juntas
        b.command("group-remove\t2", 7);
        assert_eq!(order(&b), [(4, 1), (1, 1), (2, 0), (3, 0)]);
        // repetir não faz nada
        assert!(b.command("group-remove\t2", 7).is_empty());
        assert!(b.command("group-add\t4\t1", 7).is_empty());
        // tirar a última aba apaga o grupo
        b.command("group-remove\t4", 8);
        b.command("group-remove\t1", 8);
        assert!(b.groups.is_empty());
        assert_sound(&b);
        // ids que não existem não fazem nada
        for bad in ["group-new\t99", "group-add\t1\t7", "group-add\t99\t1", "group-remove\t99", "group-toggle\t9", "group-menu\t9", "tab-menu\t99", "group-new\tx", "group-color\t1\tazul"] {
            assert!(b.command(bad, 9).is_empty(), "{bad}");
        }
    }

    #[test]
    fn moving_a_tab_to_a_new_group_does_not_split_the_old_one() {
        let mut b = tabs(4);
        b.command("group-new\t1", 1);
        b.command("group-add\t2\t1", 1);
        b.command("group-add\t3\t1", 1);
        // a aba do meio vira outro grupo: o grupo velho continua inteiro
        b.command("group-new\t2", 2);
        assert_eq!(order(&b), [(1, 1), (3, 1), (2, 2), (4, 0)]);
        assert_sound(&b);
        // e se a única aba do grupo velho sai, ele deixa de existir
        let mut c = tabs(2);
        c.command("group-new\t1", 1);
        c.command("group-new\t1", 1);
        assert_eq!(c.groups.len(), 1);
        assert_sound(&c);
    }

    #[test]
    fn rename_recolor_and_hostile_names() {
        let mut b = tabs(2);
        b.command("group-new\t1", 1);
        b.command("group-rename\t1\tNotícias", 1);
        assert_eq!(b.groups[0].name, "Notícias");
        b.command("group-rename\t1\t   ", 1);
        assert_eq!(b.groups[0].name, "Grupo", "nome vazio vira o padrão");
        b.command(&format!("group-rename\t1\t{}", "x".repeat(200)), 1);
        assert_eq!(b.groups[0].name.chars().count(), 40);
        b.command("group-rename\t1\ta\tb\nc</script>\"", 1);
        let name = b.groups[0].name.clone();
        assert!(!name.contains(['\t', '\n']), "{name:?}");
        let state = b.state_json();
        assert!(!state.contains("</script>") && state.contains("\\u003c/script\\u003e"));
        b.command("group-color\t1\tverde", 1);
        assert_eq!(COLORS[b.groups[0].color], "verde");
        b.command("group-color\t1\troxo\" onload=", 1);
        assert_eq!(COLORS[b.groups[0].color], "verde", "cor desconhecida é ignorada");
        assert!(b.state_json().contains("\"color\":\"verde\""));
    }

    #[test]
    fn collapsing_never_hides_the_active_tab() {
        let mut b = tabs(4);
        b.command("group-new\t2", 1);
        b.command("group-add\t3\t1", 1);
        // abas 1 | 2 3 (grupo) | 4 ; a ativa é a 4 (a última aberta)
        assert_eq!(b.active, 4);
        b.command("group-toggle\t1", 2);
        assert!(b.groups[0].collapsed);
        assert_eq!(b.active, 4);
        // selecionar uma aba escondida abre o grupo
        b.command("select\t3", 3);
        assert!(!b.groups[0].collapsed, "mostrar a aba abre o grupo");
        // recolher com a aba ativa dentro: a ativa passa para uma aba visível
        let fx = b.command("group-toggle\t1", 4);
        assert!(b.groups[0].collapsed);
        assert_eq!(b.active, 4, "vai para a aba visível mais próxima");
        assert!(fx.contains(&Effect::Show(4)));
        // se todas as abas são do grupo, não dá para recolher
        let mut only = tabs(2);
        only.command("group-new\t1", 1);
        only.command("group-add\t2\t1", 1);
        assert!(only.command("group-toggle\t1", 2).is_empty());
        assert!(!only.groups[0].collapsed);
        // Ctrl+Tab também mostra a aba de um grupo recolhido
        b.command("select\t1", 5);
        assert!(b.groups[0].collapsed);
        b.command("next", 6);
        assert_eq!(b.active, 2);
        assert!(!b.groups[0].collapsed);
    }

    #[test]
    fn ungroup_and_close_group() {
        let mut b = tabs(4);
        b.command("group-new\t1", 1);
        b.command("group-add\t3\t1", 1);
        b.command("group-new\t2", 1);
        assert_eq!(b.groups.len(), 2);
        b.command("group-ungroup\t2", 2);
        assert_eq!(b.groups.len(), 1);
        assert_eq!(b.tab(2).unwrap().group, 0);
        assert_eq!(b.context, Context::None);
        let fx = b.command("group-close\t1", 3);
        assert!(fx.contains(&Effect::Destroy(1)) && fx.contains(&Effect::Destroy(3)));
        assert_eq!(order(&b), [(2, 0), (4, 0)]);
        assert!(b.groups.is_empty());
        assert_sound(&b);
        // fechar o último grupo que tem todas as abas fecha o navegador, como fechar abas uma a uma
        b.command("group-new\t2", 4);
        let last = b.groups[0].id;
        b.command(&format!("group-add\t4\t{last}"), 4);
        assert!(b.command(&format!("group-close\t{last}"), 5).contains(&Effect::Quit));
    }

    #[test]
    fn closing_tabs_updates_groups_and_menu() {
        let mut b = tabs(3);
        b.command("group-new\t2", 1);
        b.command("tab-menu\t2", 1);
        assert_eq!(b.context, Context::Tab(2));
        // clicar de novo no mesmo menu fecha
        b.command("tab-menu\t2", 1);
        assert_eq!(b.context, Context::None);
        b.command("tab-menu\t2", 1);
        let fx = b.command("close\t2", 2);
        assert!(b.groups.is_empty(), "grupo sem abas deixa de existir");
        assert_eq!(b.context, Context::None);
        assert!(fx.contains(&Effect::Layout), "a faixa do menu some");
        assert_sound(&b);
        // menu de grupo
        b.command("group-new\t1", 3);
        let created = b.groups[0].id;
        assert_eq!(b.context, Context::Group(created));
        b.command("context-close", 3);
        assert_eq!(b.context, Context::None);
        // trocar de aba fecha o menu
        b.command("tab-menu\t1", 4);
        b.command("select\t3", 4);
        assert_eq!(b.context, Context::None);
    }

    #[test]
    fn link_opened_from_a_grouped_tab_stays_in_the_group() {
        let mut b = tabs(3);
        b.command("group-new\t1", 1);
        b.command("group-add\t2\t1", 1);
        b.new_window(1, "https://novo.com/", 2);
        let id = b.active;
        assert_eq!(b.tab(id).unwrap().group, 1);
        assert_eq!(order(&b), [(1, 1), (2, 1), (id, 1), (3, 0)]);
        // de uma aba sem grupo, não
        b.new_window(3, "https://outro.com/", 3);
        assert_eq!(b.tab(b.active).unwrap().group, 0);
        assert_sound(&b);
    }

    #[test]
    fn groups_survive_restarts_and_bad_files_are_ignored() {
        let dir = std::env::temp_dir().join(format!("pluma-grupos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let open = || {
            let mut b = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
            b.start(None, 0);
            b
        };
        let mut b = Browser::new(Store::load(dir.clone()), Shield::new(Engine::new()));
        b.start(None, 0);
        b.command("go\ta.com", 1);
        for site in ["b.com", "c.com", "d.com"] {
            b.command("new", 1);
            b.command(&format!("go\t{site}"), 1);
        }
        b.command("group-new\t2", 1);
        b.command("group-add\t3\t1", 1);
        b.command("group-rename\t1\tTrabalho, \"importante\"", 1);
        b.command("group-color\t1\tvermelho", 1);
        b.command("group-new\t4", 1);
        b.command("group-toggle\t2", 1);
        b.save();
        assert!(dir.join("grupos.tsv").exists());

        let again = open();
        assert_eq!(again.tabs.len(), 4);
        assert_eq!(again.groups.len(), 2);
        assert_eq!(again.groups[0].name, "Trabalho, \"importante\"");
        assert_eq!(COLORS[again.groups[0].color], "vermelho");
        assert!(again.groups[1].collapsed && !again.groups[0].collapsed);
        let urls: Vec<(&str, u32)> = again.tabs.iter().map(|t| (t.url.as_str(), t.group)).collect();
        assert_eq!(urls.iter().map(|x| x.1).collect::<Vec<_>>(), [0, 1, 1, 2]);
        assert_eq!(again.next_group, 3);
        assert_sound(&again);

        // arquivo que não combina com as abas (outro número de abas) é ignorado inteiro
        for bad in [
            "G\t1\t1\t0\tA\nT\t0,1,1\n",
            "G\t1\t1\t0\tA\nT\t0,1,0,1\n",
            "G\t1\t1\t0\tA\nT\t0,5,1,0\n",
            "G\t1\t99\t0\tA\nT\t0,1,1,0\n",
            "G\t0\t1\t0\tA\nT\t0,0,0,0\n",
            "G\t1\t1\t0\tA\nG\t1\t2\t0\tB\nT\t0,1,1,0\n",
            "G\t1\t1\t0\tA\nT\t0,x,1,0\n",
            "lixo\n",
            "",
        ] {
            std::fs::write(dir.join("grupos.tsv"), bad).unwrap();
            let b = open();
            assert!(b.groups.is_empty() && b.tabs.iter().all(|t| t.group == 0), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Operações aleatórias nunca podem separar as abas de um grupo nem deixar grupo vazio.
    #[test]
    fn random_operations_keep_groups_together() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let (mut with_split, mut with_group) = (0, 0);
        for _round in 0..60 {
            let mut b = tabs(6);
            for step in 0..120 {
                let ids: Vec<Id> = b.tabs.iter().map(|t| t.id).collect();
                let groups: Vec<u32> = b.groups.iter().map(|g| g.id).collect();
                let tab = ids[random(ids.len())];
                let group = if groups.is_empty() { 1 } else { groups[random(groups.len())] };
                let command = match random(16) {
                    12 => "split".to_string(),
                    13 => format!("split-with\t{tab}"),
                    14 => {
                        b.pane_focused(tab);
                        "ready".to_string()
                    }
                    15 => {
                        b.put_to_sleep(tab);
                        "ready".to_string()
                    }
                    0 | 1 => format!("group-new\t{tab}"),
                    2 | 3 => format!("group-add\t{tab}\t{group}"),
                    4 => format!("group-remove\t{tab}"),
                    5 => format!("group-toggle\t{group}"),
                    6 => format!("group-ungroup\t{group}"),
                    7 => format!("close\t{tab}"),
                    8 => "new".to_string(),
                    9 => format!("select\t{tab}"),
                    10 => "next".to_string(),
                    _ => format!("tab-menu\t{tab}"),
                };
                if b.command(&command, step).contains(&Effect::Quit) {
                    break;
                }
                if random(15) == 0 {
                    b.new_window(tab, "https://x.com/", step);
                }
                assert_sound(&b);
                with_split += usize::from(b.split.is_some());
                with_group += usize::from(!b.groups.is_empty());
                let shown = b.tab(b.active).map(|t| t.group);
                if let Some(g) = shown.filter(|g| *g != 0) {
                    assert!(!b.groups.iter().find(|x| x.id == g).unwrap().collapsed, "aba ativa escondida");
                }
            }
        }
        assert!(with_split > 300 && with_group > 300, "o teste precisa exercitar os dois ({with_split}, {with_group})");
    }
}
