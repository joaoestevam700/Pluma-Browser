//! As listas de bloqueio que o Pluma baixa e atualiza sozinho.
//!
//! Aqui fica só a parte que não depende do Windows: quais são as listas, quando uma lista
//! está velha e como saber se o arquivo baixado parece mesmo uma lista (e não uma página de
//! erro). Quem baixa de verdade é `app/src/updater.rs`.

pub struct Source {
    /// Nome do arquivo na pasta "listas".
    pub file: &'static str,
    pub url: &'static str,
}

/// EasyList e EasyPrivacy (as maiores), a EasyList Portuguesa (sites brasileiros e
/// portugueses) e as listas do uBlock Origin (remendos de YouTube, correções e golpes).
pub const SOURCES: [Source; 7] = [
    Source {
        file: "easylist.txt",
        url: "https://easylist.to/easylist/easylist.txt",
    },
    Source {
        file: "easyprivacy.txt",
        url: "https://easylist.to/easylist/easyprivacy.txt",
    },
    Source {
        file: "easylist-portuguese.txt",
        url: "https://easylist-downloads.adblockplus.org/easylistportuguese.txt",
    },
    Source {
        file: "ublock-filters.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
    },
    Source {
        file: "ublock-quick-fixes.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
    },
    Source {
        file: "ublock-unbreak.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/unbreak.txt",
    },
    Source {
        file: "ublock-badware.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/badware.txt",
    },
];

/// Uma lista com mais de 3 dias é baixada de novo.
pub const MAX_AGE_SECS: u64 = 3 * 24 * 60 * 60;
/// Menor e maior tamanho aceitos para um arquivo baixado.
pub const MIN_BYTES: u64 = 300;
pub const MAX_BYTES: u64 = 45_000_000;

/// `age` é há quantos segundos o arquivo foi gravado (`None`: não existe ou não dá para saber).
pub fn needs_update(age: Option<u64>, force: bool) -> bool {
    force || age.is_none_or(|secs| secs >= MAX_AGE_SECS)
}

/// O começo do arquivo (alguns centenas de bytes bastam) parece uma lista de bloqueio?
/// As listas começam com `[Adblock Plus 2.0]` ou com um comentário `! Title: ...`.
pub fn looks_like_list(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&head[..head.len().min(1024)]);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let lower = text.to_ascii_lowercase();
    if lower.contains("<html") || lower.contains("<!doctype") || lower.contains("<body") {
        return false;
    }
    lower.starts_with("[adblock") || lower.starts_with('!')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staleness() {
        assert!(needs_update(None, false));
        assert!(!needs_update(Some(60), false));
        assert!(!needs_update(Some(MAX_AGE_SECS - 1), false));
        assert!(needs_update(Some(MAX_AGE_SECS), false));
        assert!(needs_update(Some(0), true), "forçar ignora a idade");
    }

    #[test]
    fn recognizes_lists_and_rejects_error_pages() {
        assert!(looks_like_list(b"[Adblock Plus 2.0]\n! Title: EasyList\n||ads.com^"));
        assert!(looks_like_list(b"\xef\xbb\xbf! Title: uBlock filters\n"));
        assert!(looks_like_list(b"\n  ! Checksum: x\n"));
        assert!(!looks_like_list(b"<!DOCTYPE html><title>404</title>"));
        assert!(!looks_like_list(b"! Title\n<html><body>Not found</body></html>"));
        assert!(!looks_like_list(b"{\"erro\":true}"));
        assert!(!looks_like_list(b""));
    }

    #[test]
    fn sources_are_https_and_unique() {
        let mut files = std::collections::HashSet::new();
        for s in SOURCES {
            assert!(s.url.starts_with("https://"), "{}", s.url);
            assert!(s.file.ends_with(".txt") && !s.file.contains(['/', '\\']));
            assert!(files.insert(s.file), "{} repetido", s.file);
        }
        // o nome não pode colidir com o da lista que já vem dentro do programa
        assert!(!files.contains("basico.txt"));
    }
}
