//! Downloads: o estado de cada arquivo baixado e a escolha de um nome que ainda não existe.

use crate::browser::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadState {
    Active,
    Paused,
    Done,
    /// Interrompido por erro de rede, de disco ou porque a aba foi fechada.
    Failed,
    Cancelled,
}

impl DownloadState {
    /// Concluído, falhou ou foi cancelado: não muda mais.
    pub fn finished(self) -> bool {
        matches!(
            self,
            DownloadState::Done | DownloadState::Failed | DownloadState::Cancelled
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            DownloadState::Active => "active",
            DownloadState::Paused => "paused",
            DownloadState::Done => "done",
            DownloadState::Failed => "failed",
            DownloadState::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Download {
    pub id: u32,
    /// Aba que iniciou o download. Fechar a aba interrompe o download.
    pub tab: Id,
    pub name: String,
    pub path: String,
    pub url: String,
    pub received: u64,
    /// Zero quando o servidor não informa o tamanho.
    pub total: u64,
    pub state: DownloadState,
    pub private: bool,
    /// Por que falhou, em português (vazio quando não se sabe ou não falhou).
    pub note: String,
}

/// O que fica guardado de um download concluído para a lista do próximo dia.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub path: String,
    pub size: u64,
}

pub fn serialize_saved(items: &[Saved]) -> String {
    items
        .iter()
        .map(|i| {
            format!(
                "{}\t{}\t{}\n",
                crate::text::one_line(&i.name),
                crate::text::one_line(&i.path),
                i.size
            )
        })
        .collect()
}

pub fn parse_saved(text: &str) -> Vec<Saved> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let (name, path) = (parts.next()?, parts.next()?);
            let size = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            (!path.is_empty()).then(|| Saved {
                name: name.to_string(),
                path: path.to_string(),
                size,
            })
        })
        .collect()
}

/// Última parte de um caminho, com `\` ou `/`.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// A pasta de um caminho, sem a barra final ("" quando o caminho não tem pasta).
pub fn folder(path: &str) -> &str {
    path.rfind(['\\', '/']).map_or("", |i| &path[..i])
}

/// Texto do filtro da janela "Salvar como" e a extensão padrão (sem o ponto, ou vazia).
/// O filtro usa o caractere nulo como separador, como o Windows exige, e termina com dois.
/// Só extensões simples (letras e números) viram filtro: o nome vem da internet.
pub fn dialog_filter(name: &str) -> (String, String) {
    let ext = match name.rfind('.') {
        Some(i) if i > 0 => &name[i + 1..],
        _ => "",
    };
    let simple = !ext.is_empty() && ext.len() <= 10 && ext.chars().all(|c| c.is_ascii_alphanumeric());
    let all = "Todos os arquivos (*.*)\0*.*\0\0";
    if simple {
        let ext = ext.to_ascii_lowercase();
        (format!("Arquivos {} (*.{ext})\0*.{ext}\0{all}", ext.to_ascii_uppercase()), ext)
    } else {
        (all.to_string(), String::new())
    }
}

/// `proposed` se o arquivo ainda não existe; senão `nome (1).ext`, `nome (2).ext`...
/// `exists` diz se um caminho já está ocupado (separado para poder ser testado).
pub fn free_path(proposed: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(proposed) {
        return proposed.to_string();
    }
    let cut = proposed.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (dir, file) = proposed.split_at(cut);
    let (stem, ext) = match file.rfind('.') {
        Some(i) if i > 0 => file.split_at(i),
        _ => (file, ""),
    };
    (1..1000)
        .map(|n| format!("{dir}{stem} ({n}){ext}"))
        .find(|candidate| !exists(candidate))
        .unwrap_or_else(|| proposed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_paths() {
        assert_eq!(file_name("C:\\Users\\ana\\Downloads\\relatório.pdf"), "relatório.pdf");
        assert_eq!(file_name("/home/ana/a.zip"), "a.zip");
        assert_eq!(file_name("sem-pasta.txt"), "sem-pasta.txt");
        assert_eq!(file_name(""), "");
    }

    #[test]
    fn picks_a_free_name() {
        let taken = ["C:\\D\\a.pdf", "C:\\D\\a (1).pdf", "C:\\D\\LEIA", "C:\\D\\.config"];
        let exists = |p: &str| taken.contains(&p);
        assert_eq!(free_path("C:\\D\\novo.pdf", exists), "C:\\D\\novo.pdf");
        assert_eq!(free_path("C:\\D\\a.pdf", exists), "C:\\D\\a (2).pdf");
        // sem extensão e arquivos que começam com ponto não são divididos
        assert_eq!(free_path("C:\\D\\LEIA", exists), "C:\\D\\LEIA (1)");
        assert_eq!(free_path("C:\\D\\.config", exists), "C:\\D\\.config (1)");
        // só com o nome do arquivo, sem pasta
        assert_eq!(free_path("a.pdf", |p| p == "a.pdf"), "a (1).pdf");
    }

    #[test]
    fn saved_downloads_round_trip_and_ignore_junk() {
        let items = vec![
            Saved { name: "a\tb.pdf".into(), path: "C:\\D\\a b.pdf".into(), size: 10 },
            Saved { name: "c.zip".into(), path: "C:\\D\\c.zip".into(), size: 0 },
        ];
        let text = serialize_saved(&items);
        let loaded = parse_saved(&text);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "a b.pdf");
        assert_eq!(loaded[1], items[1]);
        // linhas quebradas ou sem caminho são ignoradas
        assert_eq!(parse_saved("so-nome\n\t\t5\nx\t\t1\n\nok\tC:\\ok\tabc\n").len(), 1);
        assert_eq!(parse_saved("ok\tC:\\ok\tabc\n")[0].size, 0);
    }

    #[test]
    fn folders_from_paths() {
        assert_eq!(folder("C:\\Users\\ana\\Downloads\\a.pdf"), "C:\\Users\\ana\\Downloads");
        assert_eq!(folder("/home/ana/a.zip"), "/home/ana");
        assert_eq!(folder("sem-pasta.txt"), "");
    }

    #[test]
    fn dialog_filter_only_trusts_plain_extensions() {
        let (filter, ext) = dialog_filter("relatório.PDF");
        assert_eq!(ext, "pdf");
        assert_eq!(
            filter,
            "Arquivos PDF (*.pdf)\0*.pdf\0Todos os arquivos (*.*)\0*.*\0\0"
        );
        // sem extensão, extensão estranha ou comprida demais: só "todos os arquivos"
        for name in ["LEIA", ".config", "a.", "a.p*f", "a.pdf;exe", "a.abcdefghijkl", "a.p\0df"] {
            let (filter, ext) = dialog_filter(name);
            assert_eq!(ext, "", "{name}");
            assert_eq!(filter, "Todos os arquivos (*.*)\0*.*\0\0", "{name}");
        }
        // o filtro sempre termina com dois nulos
        assert!(dialog_filter("a.zip").0.ends_with("\0\0"));
    }

    #[test]
    fn gives_up_without_looping_forever() {
        assert_eq!(free_path("x.bin", |_| true), "x.bin");
    }

    #[test]
    fn states() {
        assert!(!DownloadState::Active.finished() && !DownloadState::Paused.finished());
        assert!(DownloadState::Done.finished());
        assert!(DownloadState::Failed.finished());
        assert!(DownloadState::Cancelled.finished());
    }
}
