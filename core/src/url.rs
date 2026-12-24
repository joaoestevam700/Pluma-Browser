//! Funções pequenas para lidar com endereços.

use std::net::{IpAddr, Ipv4Addr};

/// Posição (início, fim) do nome do site dentro de uma URL http, https, ws ou wss.
pub fn host_range(url: &str) -> Option<(usize, usize)> {
    let (scheme, rest) = url.split_once("://")?;
    if !["http", "https", "ws", "wss"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
    {
        return None;
    }
    let after = scheme.len() + 3;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let at = authority.rfind('@').map_or(0, |i| i + 1);
    let host_port = &authority[at..];
    let len = if host_port.starts_with('[') {
        host_port.find(']').map_or(host_port.len(), |i| i + 1)
    } else {
        host_port.find(':').unwrap_or(host_port.len())
    };
    if len == 0 {
        return None;
    }
    Some((after + at, after + at + len))
}

/// Nome do site em minúsculas, ou vazio se não houver.
pub fn host(url: &str) -> String {
    host_range(url)
        .map(|(a, b)| url[a..b].trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default()
}

/// Aproximação do "domínio registrável": `a.b.globo.com.br` vira `globo.com.br`.
pub fn site(host: &str) -> &str {
    if host.starts_with('[') || host.parse::<IpAddr>().is_ok() {
        return host;
    }
    let parts: Vec<&str> = host.rsplitn(4, '.').collect();
    let keep = if parts.len() >= 3
        && parts[0].len() == 2
        && matches!(
            parts[1],
            "com" | "co" | "net" | "org" | "gov" | "edu" | "jus" | "leg" | "mp"
        ) {
        3
    } else {
        2
    };
    if parts.len() <= keep {
        return host;
    }
    let len: usize = parts[..keep].iter().map(|p| p.len()).sum::<usize>() + keep - 1;
    &host[host.len() - len..]
}

pub const SEARCH_ENGINES: [(&str, &str, &str); 4] = [
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/"),
    ("google", "Google", "https://www.google.com/search"),
    ("bing", "Bing", "https://www.bing.com/search"),
    ("brave", "Brave Search", "https://search.brave.com/search"),
];

pub fn search_action(engine: &str) -> &'static str {
    SEARCH_ENGINES
        .iter()
        .find(|e| e.0 == engine)
        .unwrap_or(&SEARCH_ENGINES[0])
        .2
}

/// Codifica texto para uso em uma busca.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn looks_like_domain(host: &str) -> bool {
    let valid_label =
        |l: &str| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    host.split('.').all(valid_label) && tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
}

/// Decide se o que foi digitado é um endereço ou uma busca.
///
/// `javascript:` e `data:` viram busca de propósito, para evitar golpes de "cole isto aqui".
pub fn omnibox(input: &str, engine: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return String::new();
    }
    let lower = text.to_ascii_lowercase();
    if ["http://", "https://", "file:///"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return text.to_string();
    }
    if !text.contains(char::is_whitespace) {
        let host_port = text.split(['/', '?', '#']).next().unwrap_or(text);
        let host = match host_port.rsplit_once(':') {
            Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
            _ => host_port,
        };
        if host.eq_ignore_ascii_case("localhost") || host.parse::<Ipv4Addr>().is_ok() {
            return format!("http://{text}");
        }
        if looks_like_domain(host) {
            return format!("https://{text}");
        }
    }
    format!("{}?q={}", search_action(engine), encode(text))
}

/// O que o Windows entrega ao Pluma na linha de comando quando ele é o navegador padrão: um
/// link (`http`/`https`) ou o caminho de uma página salva (`.htm`, `.html`, `.xhtml`). O caminho
/// vira um endereço `file://`; qualquer outra coisa segue como veio (a barra de endereço decide
/// se é endereço ou busca).
pub fn from_launch_argument(arg: &str) -> String {
    let text = arg.trim().trim_matches('"');
    let lower = text.to_ascii_lowercase();
    let is_page = [".htm", ".html", ".xhtml", ".shtml"]
        .iter()
        .any(|e| lower.ends_with(e));
    if !is_page || lower.starts_with("http://") || lower.starts_with("https://") {
        return text.to_string();
    }
    let slashed = text.replace('\\', "/");
    let bytes = slashed.as_bytes();
    if bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/' {
        return format!("file:///{}:{}", &slashed[..1], encode_path(&slashed[2..]));
    }
    if let Some(unc) = slashed.strip_prefix("//") {
        // \\servidor\pasta\a.html
        if let Some((server, rest)) = unc.split_once('/') {
            if !server.is_empty() {
                return format!("file://{}/{}", encode_path(server), encode_path(rest));
            }
        }
    }
    text.to_string()
}

/// Codifica um caminho para endereço `file://`: só letras, números, `-._~` e `/` ficam como estão.
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_host() {
        assert_eq!(host("https://user:pw@WWW.Exemplo.com:8080/a?b"), "www.exemplo.com");
        assert_eq!(host("http://[::1]:3000/"), "[::1]");
        assert_eq!(host("data:text/html,oi"), "");
        assert_eq!(host("about:blank"), "");
        // barra invertida não pode esconder o site verdadeiro
        assert_eq!(host("https://mal.com\\@bom.com/"), "mal.com");
    }

    #[test]
    fn registrable_domain() {
        assert_eq!(site("g1.globo.com.br"), "globo.com.br");
        assert_eq!(site("a.b.example.com"), "example.com");
        assert_eq!(site("example.com"), "example.com");
        assert_eq!(site("192.168.0.1"), "192.168.0.1");
    }

    #[test]
    fn omnibox_urls_and_searches() {
        let go = |s| omnibox(s, "duckduckgo");
        assert_eq!(go("globo.com"), "https://globo.com");
        assert_eq!(go("  https://a.b/c  "), "https://a.b/c");
        assert_eq!(go("localhost:3000/x"), "http://localhost:3000/x");
        assert_eq!(go("192.168.0.1"), "http://192.168.0.1");
        assert_eq!(go("receita de bolo"), "https://duckduckgo.com/?q=receita+de+bolo");
        assert_eq!(go("3.14"), "https://duckduckgo.com/?q=3.14");
        assert_eq!(go("ação"), "https://duckduckgo.com/?q=a%C3%A7%C3%A3o");
        assert!(go("javascript:alert(1)").starts_with("https://duckduckgo.com/?q=javascript"));
        assert!(go("data:text/html,x").starts_with("https://duckduckgo.com/"));
        assert_eq!(
            omnibox("oi", "google"),
            "https://www.google.com/search?q=oi"
        );
    }
    #[test]
    fn launch_arguments_become_addresses() {
        assert_eq!(from_launch_argument("https://exemplo.com/a?b=1"), "https://exemplo.com/a?b=1");
        assert_eq!(from_launch_argument("  \"https://exemplo.com/\"  "), "https://exemplo.com/");
        assert_eq!(
            from_launch_argument(r"C:\Users\Ana Maria\Downloads\página #1.html"),
            "file:///C:/Users/Ana%20Maria/Downloads/p%C3%A1gina%20%231.html"
        );
        assert_eq!(from_launch_argument(r"d:/x/y.HTM"), "file:///d:/x/y.HTM");
        assert_eq!(
            from_launch_argument(r"\\servidor\compartilhado\a b.xhtml"),
            "file://servidor/compartilhado/a%20b.xhtml"
        );
        // um link que termina em .html continua sendo link
        assert_eq!(from_launch_argument("http://x.com/a.html"), "http://x.com/a.html");
        // o que não é página salva passa direto
        assert_eq!(from_launch_argument("gato fofo"), "gato fofo");
        assert_eq!(from_launch_argument(r"C:\Users\ana\foto.png"), r"C:\Users\ana\foto.png");
        assert_eq!(from_launch_argument("relativo.html"), "relativo.html");
        // o resultado é aceito pela barra de endereço como está
        assert_eq!(
            omnibox(&from_launch_argument(r"C:\a\b.html"), "duckduckgo"),
            "file:///C:/a/b.html"
        );
    }
}
