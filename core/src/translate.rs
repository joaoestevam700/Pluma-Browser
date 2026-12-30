//! Tradução da página inteira pelo tradutor do Google (`translate.goog`).
//!
//! O Pluma não traduz nada sozinho: ele só troca o endereço da aba pelo endereço equivalente no
//! tradutor do Google e, para voltar, faz o caminho inverso. Quem abre uma página traduzida
//! mostra ao Google o endereço dela (e o Google busca a página no site): é dito nas configurações.

/// Idiomas oferecidos: código do Google e nome em português.
pub const LANGUAGES: [(&str, &str); 16] = [
    ("pt", "Português"),
    ("en", "Inglês"),
    ("es", "Espanhol"),
    ("fr", "Francês"),
    ("de", "Alemão"),
    ("it", "Italiano"),
    ("ja", "Japonês"),
    ("ko", "Coreano"),
    ("zh-CN", "Chinês (simplificado)"),
    ("ru", "Russo"),
    ("ar", "Árabe"),
    ("hi", "Hindi"),
    ("tr", "Turco"),
    ("nl", "Holandês"),
    ("pl", "Polonês"),
    ("uk", "Ucraniano"),
];

pub const DEFAULT_LANGUAGE: &str = "pt";
const SUFFIX: &str = ".translate.goog";

pub fn valid_language(code: &str) -> bool {
    LANGUAGES.iter().any(|(c, _)| *c == code)
}

/// Nome do idioma em português (o código desconhecido volta como veio, sem enfeite).
pub fn language_name(code: &str) -> &str {
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, name)| *name)
}

/// `scheme`, `host`, `resto` (caminho, consulta e fragmento) de um endereço `http(s)` simples.
fn split(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(end);
    if host.is_empty() || host.contains(['@', ' ']) {
        return None;
    }
    Some((scheme, host, tail))
}

fn plain_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 200
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host.contains('.')
        && host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        // nomes internacionais (xn--) e endereços numéricos o tradutor trata de outro jeito
        && !host.split('.').any(|label| label.starts_with("xn--") || label.len() > 60)
        && !host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// `exemplo.com.br` → `exemplo-com-br`; um hífen de verdade vira dois (`a-b.com` → `a--b-com`).
fn mangle(host: &str) -> String {
    host.chars()
        .map(|c| match c {
            '.' => "-".to_string(),
            '-' => "--".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// O contrário de `mangle`.
fn unmangle(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '-' {
            if chars.peek() == Some(&'-') {
                chars.next();
                out.push('-');
            } else {
                out.push('.');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// O endereço desta página dentro do tradutor, para o idioma `language` (código da lista).
/// `None` quando não dá: idioma desconhecido, página que não é `https://` com nome de site comum,
/// porta diferente da padrão, ou página que já é uma tradução.
pub fn translated_url(url: &str, language: &str) -> Option<String> {
    if !valid_language(language) || url.len() > 2000 {
        return None;
    }
    let (scheme, host, tail) = split(url)?;
    if scheme != "https" {
        return None;
    }
    let host = host.to_ascii_lowercase();
    if !plain_host(&host) || host.ends_with(SUFFIX) {
        return None;
    }
    let (path, rest) = match tail.find(['?', '#']) {
        Some(i) => tail.split_at(i),
        None => (tail, ""),
    };
    let (query, fragment) = match rest.find('#') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let query = query.trim_start_matches('?');
    let mut out = format!("https://{}{SUFFIX}{}", mangle(&host), if path.is_empty() { "/" } else { path });
    out.push('?');
    if !query.is_empty() {
        out.push_str(query);
        out.push('&');
    }
    out.push_str(&format!("_x_tr_sl=auto&_x_tr_tl={language}&_x_tr_hl={language}&_x_tr_pto=wapp"));
    out.push_str(fragment);
    Some(out)
}

/// Esta página é uma tradução feita pelo tradutor?
pub fn is_translated(url: &str) -> bool {
    original_url(url).is_some()
}

/// O endereço original de uma página traduzida (tira o `translate.goog` e os `_x_tr_*`).
pub fn original_url(url: &str) -> Option<String> {
    let (scheme, host, tail) = split(url)?;
    if scheme != "https" {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let label = host.strip_suffix(SUFFIX)?;
    if label.is_empty() || !label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return None;
    }
    // endereços com nomes internacionais ou prefixos especiais (`_x_tr_enc`, `_x_tr_hp`): não sabemos desfazer
    if tail.contains("_x_tr_enc=") || tail.contains("_x_tr_hp=") {
        return None;
    }
    let original = unmangle(label);
    let (before_fragment, fragment) = match tail.find('#') {
        Some(i) => (&tail[..i], &tail[i..]),
        None => (tail, ""),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((p, q)) => (p, q),
        None => (before_fragment, ""),
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair.starts_with("_x_tr_"))
        .collect();
    let mut out = format!("https://{original}{}", if path.is_empty() { "/" } else { path });
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    out.push_str(fragment);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_names_are_mangled_the_way_google_does() {
        assert_eq!(mangle("example.com"), "example-com");
        assert_eq!(mangle("foo.example.com"), "foo-example-com");
        assert_eq!(mangle("foo-example.com"), "foo--example-com");
        assert_eq!(unmangle("example-com"), "example.com");
        assert_eq!(unmangle("foo-example-com"), "foo.example.com");
        assert_eq!(unmangle("foo--example-com"), "foo-example.com");
        assert_eq!(unmangle("www-uol-com-br"), "www.uol.com.br");
    }

    #[test]
    fn a_page_gets_the_translator_address() {
        assert_eq!(
            translated_url("https://www.exemplo.com.br/noticia/1?a=b#fim", "pt").unwrap(),
            "https://www-exemplo-com-br.translate.goog/noticia/1?a=b&_x_tr_sl=auto&_x_tr_tl=pt&_x_tr_hl=pt&_x_tr_pto=wapp#fim"
        );
        assert_eq!(
            translated_url("https://Example.com", "ja").unwrap(),
            "https://example-com.translate.goog/?_x_tr_sl=auto&_x_tr_tl=ja&_x_tr_hl=ja&_x_tr_pto=wapp"
        );
        assert_eq!(
            translated_url("https://a-b.example.com/x?y", "zh-CN").unwrap(),
            "https://a--b-example-com.translate.goog/x?y&_x_tr_sl=auto&_x_tr_tl=zh-CN&_x_tr_hl=zh-CN&_x_tr_pto=wapp"
        );
    }

    #[test]
    fn translating_and_undoing_come_back_to_the_same_page() {
        for original in [
            "https://www.exemplo.com.br/noticia/1?a=b&c=d#fim",
            "https://exemplo.com/",
            "https://a-b.exemplo.org/p/q?x=1",
            "https://exemplo.com/?q=a%20b",
        ] {
            let translated = translated_url(original, "en").unwrap();
            assert!(is_translated(&translated), "{translated}");
            assert_eq!(original_url(&translated).as_deref(), Some(original));
        }
        // sem barra no fim, o endereço volta com a barra (é o mesmo endereço)
        let t = translated_url("https://exemplo.com", "pt").unwrap();
        assert_eq!(original_url(&t).as_deref(), Some("https://exemplo.com/"));
    }

    #[test]
    fn what_cannot_be_translated_is_refused() {
        for url in [
            "http://exemplo.com/",
            "https://localhost/",
            "https://192.168.0.1/",
            "https://xn--57hw060o.com/",
            "https://usuario@exemplo.com/",
            "file:///C:/a.html",
            "javascript:alert(1)",
            "about:blank",
            "",
            "https://exemplo-com.translate.goog/?_x_tr_sl=auto",
        ] {
            assert_eq!(translated_url(url, "pt"), None, "{url}");
        }
        assert_eq!(translated_url("https://exemplo.com/", "xx"), None);
        assert_eq!(translated_url("https://exemplo.com/", "pt\t1"), None);
        assert_eq!(translated_url(&format!("https://exemplo.com/{}", "a".repeat(2100)), "pt"), None);
    }

    #[test]
    fn only_real_translations_count_as_translated() {
        assert!(!is_translated("https://exemplo.com/"));
        assert!(!is_translated("https://translate.goog/"));
        assert!(!is_translated("https://exemplo.com.translate.goog.evil.com/"));
        assert!(!is_translated("http://exemplo-com.translate.goog/"));
        assert!(!is_translated("https://exemplo-com.translate.goog/?_x_tr_enc=1"));
        assert!(is_translated("https://exemplo-com.translate.goog/a?_x_tr_sl=auto"));
        assert_eq!(
            original_url("https://exemplo-com.translate.goog/a?x=1&_x_tr_sl=auto&_x_tr_tl=pt&y=2#z").as_deref(),
            Some("https://exemplo.com/a?x=1&y=2#z")
        );
    }

    #[test]
    fn language_list_is_consistent() {
        assert!(valid_language(DEFAULT_LANGUAGE));
        assert_eq!(language_name("pt"), "Português");
        assert_eq!(language_name("zz"), "zz");
        let mut codes: Vec<&str> = LANGUAGES.iter().map(|(c, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LANGUAGES.len(), "sem códigos repetidos");
        assert!(LANGUAGES
            .iter()
            .all(|(c, n)| !n.is_empty() && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')));
    }
}
