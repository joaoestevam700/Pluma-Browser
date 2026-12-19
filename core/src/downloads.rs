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

/// Última parte de um caminho, com `\` ou `/`.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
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
