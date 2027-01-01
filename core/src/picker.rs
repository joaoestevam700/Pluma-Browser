//! "Bloquear elemento": o usuário clica num pedaço da página e o Pluma guarda uma regra
//! `site##seletor` para escondê-lo nas próximas vezes.
//!
//! O trabalho dentro da página é do `picker.js`. Aqui ficam só as partes que precisam de
//! cuidado: a senha da conversa (para que um site não consiga ditar regras ao navegador),
//! a conferência do que volta da página e o formato da regra.

use crate::adblock;

/// Tamanho máximo de um seletor guardado. Uma área escolhida arrastando o mouse vira uma regra só,
/// com os seletores dos itens separados por vírgula (desfazer volta a área inteira de uma vez).
pub const MAX_SELECTOR: usize = 1000;
/// Quantas regras do usuário o Pluma guarda.
pub const MAX_RULES: usize = 500;

const PREFIX: &str = "pluma-pick\t";

/// Senha nova de 128 bits para cada vez que o botão é apertado.
pub fn new_token() -> String {
    crate::instance::random_token()
}

/// O script que vai para a página, com a senha e o aviso de aba anônima preenchidos.
pub fn script(token: &str, private: bool) -> String {
    include_str!("picker.js")
        .replace("__TOKEN__", token)
        .replace("__PRIVATE__", if private { "true" } else { "false" })
}

/// Mensagem vinda da página: `pluma-pick<TAB>senha<TAB>seletor`. Seletor vazio = cancelou.
/// Devolve `None` para qualquer outra coisa (as páginas podem mandar o que quiserem).
pub fn parse_message(body: &str) -> Option<(&str, &str)> {
    if !is_candidate(body) {
        return None;
    }
    body.strip_prefix(PREFIX)?.split_once('\t')
}

/// Primeira peneira, feita na janela antes de qualquer evento: só segue adiante o que tem o
/// jeito de uma mensagem do "Bloquear elemento" (as páginas podem mandar o que quiserem).
pub fn is_candidate(body: &str) -> bool {
    body.len() <= MAX_SELECTOR + 128 && body.starts_with(PREFIX)
}

/// Um seletor CSS que o Pluma aceita guardar: curto, de uma linha só, sem nada que feche o
/// bloco de estilo e sem os truques de listas de bloqueio que o Pluma não entende.
pub fn valid_selector(selector: &str) -> bool {
    let trimmed = selector.trim();
    if trimmed.is_empty() || selector.len() > MAX_SELECTOR || trimmed != selector {
        return false;
    }
    if selector.chars().any(|c| c.is_control() || matches!(c, '{' | '}' | ';' | '<')) {
        return false;
    }
    if selector.contains("##") || selector.contains("#@#") {
        return false;
    }
    // a página inteira nunca
    if ["html", "body", "head", "*"]
        .iter()
        .any(|w| selector.eq_ignore_ascii_case(w))
    {
        return false;
    }
    adblock::safe_selector(selector)
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'))
}

/// `site##seletor`, ou `None` se algo não servir. O "www." não entra, para a regra valer
/// também sem ele.
pub fn rule(host: &str, selector: &str) -> Option<String> {
    let host = host.strip_prefix("www.").unwrap_or(host);
    (valid_host(host) && valid_selector(selector)).then(|| format!("{host}##{selector}"))
}

/// Confere uma linha lida do arquivo de regras do usuário.
pub fn valid_rule(line: &str) -> bool {
    line.split_once("##")
        .is_some_and(|(host, selector)| valid_host(host) && valid_selector(selector))
}

/// O site de uma regra (para mostrar ao usuário).
pub fn rule_host(line: &str) -> &str {
    line.split_once("##").map_or("", |(host, _)| host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_gets_the_token_and_private_flag() {
        let a = script("abc123", false);
        assert!(a.trim_end().ends_with("('abc123', false);"));
        assert!(!a.contains("__TOKEN__") && !a.contains("__PRIVATE__"));
        assert!(script("t", true).trim_end().ends_with("('t', true);"));
    }

    #[test]
    fn tokens_are_new_every_time() {
        assert_ne!(new_token(), new_token());
        assert_eq!(new_token().len(), 32);
    }

    #[test]
    fn messages_from_the_page_are_checked() {
        assert_eq!(
            parse_message("pluma-pick\tsenha\t#banner > div.x"),
            Some(("senha", "#banner > div.x"))
        );
        assert_eq!(parse_message("pluma-pick\tsenha\t"), Some(("senha", "")));
        assert_eq!(parse_message("pluma-pick\tsenha"), None);
        assert_eq!(parse_message("outra coisa\tsenha\tx"), None);
        assert_eq!(parse_message("navigate\thttps://x"), None);
        let huge = format!("pluma-pick\tsenha\t{}", "a".repeat(MAX_SELECTOR + 200));
        assert_eq!(parse_message(&huge), None);
        assert!(is_candidate("pluma-pick\tx\t#a") && is_candidate("pluma-pick\t"));
        assert!(!is_candidate("new") && !is_candidate("pluma-pick") && !is_candidate(&huge));
    }

    #[test]
    fn selectors_must_be_safe() {
        for ok in ["#banner", "div.ad-box", "#site > div.row:nth-of-type(3)", "a[href^=\"https://x\"]"] {
            assert!(valid_selector(ok), "{ok}");
        }
        for bad in [
            "",
            " #a",
            "#a ",
            "body",
            "HTML",
            "*",
            "head",
            "div{color:red}",
            "div;x",
            "a</style><script>",
            "div\nspan",
            "div\t.x",
            "#a##b",
            "#a#@#b",
            "+js(set, a, b)",
            "div:has-text(x)",
            "div:remove()",
            "div:xpath(//a)",
            "^script",
        ] {
            assert!(!valid_selector(bad), "{bad:?}");
        }
        assert!(!valid_selector(&"a".repeat(MAX_SELECTOR + 1)));
        assert!(valid_selector(&"a".repeat(MAX_SELECTOR)));
    }

    #[test]
    fn rules_name_the_site_and_never_include_www() {
        assert_eq!(rule("www.site.com", "#ad").as_deref(), Some("site.com###ad"));
        assert_eq!(rule("site.com.br", "div.x").as_deref(), Some("site.com.br##div.x"));
        assert_eq!(rule("", "#ad"), None);
        assert_eq!(rule("Site.com", "#ad"), None, "só minúsculas");
        assert_eq!(rule("a b.com", "#ad"), None);
        assert_eq!(rule("[::1]", "#ad"), None, "endereços IPv6 não entram");
        assert_eq!(rule("-a.com", "#ad"), None);
        assert_eq!(rule("site.com", "body"), None);
        assert!(valid_rule("site.com###ad"));
        assert!(valid_rule("a.b.com##div.x > span"));
        assert!(!valid_rule("##div"));
        assert!(!valid_rule("site.com"));
        assert!(!valid_rule("||ads.com^"));
        assert!(!valid_rule("site.com##div{x}"));
        assert_eq!(rule_host("a.b.com##div"), "a.b.com");
    }
}
