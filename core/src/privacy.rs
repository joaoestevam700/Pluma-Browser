//! Privacidade dos endereços: tirar os "rastros" de campanha (`utm_`, `fbclid`...) e abrir a
//! versão segura (https) dos sites quando o usuário pede.

use crate::text::{html, json};

/// Fim do endereço que o aviso "sem https" usa no link "Abrir mesmo assim": esse endereço
/// `http://` não é trocado por `https://` de novo.
pub const HTTP_OK: &str = "#pluma-http";

/// Nomes exatos que só servem para rastrear de onde o clique veio. Nada aqui muda o que o site
/// mostra. Em minúsculas.
pub const TRACKING_EXACT: [&str; 26] = [
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid",
    "ttclid", "li_fat_id", "igshid", "igsh", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok",
    "vero_id", "oly_enc_id", "oly_anon_id", "wickedid", "s_cid", "_openstat", "ref_src",
    "ref_url",
];

/// Começos de nome: `utm_source`, `utm_campaign`, `pk_campaign`...
pub const TRACKING_PREFIXES: [&str; 3] = ["utm_", "pk_", "mtm_"];

fn is_tracking(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    TRACKING_EXACT.contains(&name.as_str()) || TRACKING_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// O mesmo endereço sem os parâmetros de rastreio, ou `None` se não havia nenhum (ou se não
/// é um endereço da web).
pub fn strip_tracking(address: &str) -> Option<String> {
    if !(address.starts_with("http://") || address.starts_with("https://")) {
        return None;
    }
    let (before_fragment, fragment) = match address.split_once('#') {
        Some((a, f)) => (a, Some(f)),
        None => (address, None),
    };
    let (path, query) = before_fragment.split_once('?')?;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or("");
            !is_tracking(name)
        })
        .collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mut clean = path.to_string();
    let kept: Vec<&str> = kept.into_iter().filter(|p| !p.is_empty()).collect();
    if !kept.is_empty() {
        clean.push('?');
        clean.push_str(&kept.join("&"));
    }
    if let Some(fragment) = fragment {
        clean.push('#');
        clean.push_str(fragment);
    }
    Some(clean)
}

/// Endereços que nunca ganham "https" sozinhos: o próprio computador, a rede de casa e
/// qualquer nome sem ponto (roteadores, impressoras, servidores internos).
fn is_private_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host.is_empty()
        || host == "localhost"
        || host.starts_with('[')
        || !host.contains('.')
        || host.parse::<std::net::Ipv4Addr>().is_ok()
        || [".localhost", ".local", ".lan", ".home", ".internal", ".intranet", ".test"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

/// `http://site.com/a` -> `https://site.com/a`. `None` quando o endereço já é seguro, não é da
/// web, usa uma porta própria ou é de uma rede local.
pub fn upgrade_https(address: &str) -> Option<String> {
    if address.ends_with(HTTP_OK) {
        return None;
    }
    let rest = address.strip_prefix("http://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return None;
    }
    let host = match authority.rsplit_once(':') {
        Some((host, "80")) => host,
        Some(_) if !authority.starts_with('[') => return None,
        _ => authority,
    };
    if is_private_host(host) {
        return None;
    }
    Some(format!("https://{host}{}", &rest[end..]))
}

/// A página de aviso quando a versão segura (https) de um site não abriu. O link leva à versão
/// sem segurança, só se o usuário clicar. `http` vem do próprio navegador, mas é escapado mesmo assim.
pub fn insecure_notice(http: &str, host: &str) -> String {
    let link = format!("{http}{HTTP_OK}");
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><title>Sem conexão segura</title>\
         <style>body{{font:16px/1.5 system-ui,sans-serif;max-width:560px;margin:12vh auto;padding:0 24px;color:#22201c;background:#f6f2ea}}\
         h1{{font-size:22px}}a.open{{display:inline-block;margin-top:12px;padding:8px 16px;border:1px solid #b45309;border-radius:8px;color:#b45309;text-decoration:none}}\
         @media(prefers-color-scheme:dark){{body{{color:#ecebe6;background:#111214}}}}</style></head><body>\
         <h1>Não consegui abrir a versão segura de {}</h1>\
         <p>O modo \"só HTTPS\" está ligado, e este site não respondeu pela conexão segura (https). Ele pode não ter uma, ou o endereço pode estar errado.</p>\
         <p>Se abrir mesmo assim, o que você enviar para esse site (senhas, por exemplo) pode ser lido por quem estiver na mesma rede.</p>\
         <a class=\"open\" href=\"{}\">Abrir mesmo assim (sem segurança)</a></body></html>",
        html(host),
        html(&link)
    )
}

/// Pastas de dados de sites que ficam dentro de `EBWebView/Default`, na pasta do perfil. Senhas
/// salvas, preferências e extensões não estão aqui, de propósito.
pub const SITE_DATA: [&str; 10] = [
    "Network",
    "Local Storage",
    "Session Storage",
    "IndexedDB",
    "Service Worker",
    "File System",
    "WebStorage",
    "Cache",
    "Code Cache",
    "GPUCache",
];

/// Apaga os cookies e os dados dos sites do perfil do WebView2. Só pode rodar com o navegador
/// ainda sem páginas abertas (os arquivos ficam em uso depois). Devolve quantas pastas foram
/// apagadas. Nunca segue atalhos (links simbólicos) para fora do perfil.
pub fn clear_site_data(profile: &std::path::Path) -> usize {
    let default = profile.join("EBWebView").join("Default");
    let mut removed = 0;
    for name in SITE_DATA {
        let path = default.join(name);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() && std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Os nomes de rastreio em JSON, para o `guard.js` limpar o endereço que a página enxerga.
pub fn tracking_json() -> String {
    let list = |items: &[&str]| items.iter().map(|s| json(s)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"exact\":[{}],\"prefix\":[{}]}}",
        list(&TRACKING_EXACT),
        list(&TRACKING_PREFIXES)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_parameters_go_and_the_rest_stays() {
        assert_eq!(
            strip_tracking("https://a.com/p?id=7&utm_source=x&fbclid=abc&q=a+b#top").as_deref(),
            Some("https://a.com/p?id=7&q=a+b#top")
        );
        assert_eq!(strip_tracking("https://a.com/p?utm_medium=m&gclid=1").as_deref(), Some("https://a.com/p"));
        assert_eq!(strip_tracking("https://a.com/p?UTM_Source=x#f").as_deref(), Some("https://a.com/p#f"));
        assert_eq!(strip_tracking("https://a.com/?a=1&&utm_x=2&b").as_deref(), Some("https://a.com/?a=1&b"));
    }

    #[test]
    fn clean_or_foreign_addresses_are_left_alone() {
        for url in [
            "https://a.com/p?id=7",
            "https://a.com/p",
            "https://a.com/p#utm_source=x",
            "https://a.com/p?utmost=1&refer=2&id=utm_source",
            "mailto:a@b.com?utm_source=x",
            "file:///c:/x.html?utm_source=1",
            "about:blank",
        ] {
            assert_eq!(strip_tracking(url), None, "{url}");
        }
    }

    #[test]
    fn https_upgrade_only_for_public_sites_on_the_default_port() {
        assert_eq!(upgrade_https("http://exemplo.com.br/a?b=1#c").as_deref(), Some("https://exemplo.com.br/a?b=1#c"));
        assert_eq!(upgrade_https("http://exemplo.com").as_deref(), Some("https://exemplo.com"));
        assert_eq!(upgrade_https("http://exemplo.com:80/x").as_deref(), Some("https://exemplo.com/x"));
        for url in [
            "https://exemplo.com/",
            "http://exemplo.com:8080/",
            "http://localhost/",
            "http://localhost:3000/",
            "http://192.168.0.1/",
            "http://roteador/",
            "http://nas.local/",
            "http://[::1]/",
            "http://user:pass@exemplo.com/",
            "ftp://exemplo.com/",
            "http://",
        ] {
            assert_eq!(upgrade_https(url), None, "{url}");
        }
    }

    #[test]
    fn the_notice_link_is_not_upgraded_again_and_text_is_escaped() {
        let page = insecure_notice("http://a.com/p?q=\"><script>1</script>", "<b>a.com</b>");
        assert!(page.contains("a.com/p?q=&quot;&gt;&lt;script&gt;1&lt;/script&gt;#pluma-http"));
        assert!(!page.contains("<script>1"));
        assert!(page.contains("&lt;b&gt;a.com&lt;/b&gt;"));
        assert_eq!(upgrade_https("http://a.com/p#pluma-http"), None);
        assert_eq!(upgrade_https("http://a.com/p").as_deref(), Some("https://a.com/p"));
    }

    #[test]
    fn site_data_is_cleared_but_passwords_and_preferences_stay() {
        let base = std::env::temp_dir().join(format!("pluma-privacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let default = base.join("EBWebView").join("Default");
        for name in ["Network", "Local Storage", "IndexedDB", "Cache"] {
            std::fs::create_dir_all(default.join(name)).unwrap();
            std::fs::write(default.join(name).join("dado"), "x").unwrap();
        }
        std::fs::create_dir_all(default.join("Extensions")).unwrap();
        std::fs::write(default.join("Login Data"), "senhas").unwrap();
        std::fs::write(default.join("Preferences"), "{}").unwrap();
        assert_eq!(clear_site_data(&base), 4);
        for gone in ["Network", "Local Storage", "IndexedDB", "Cache"] {
            assert!(!default.join(gone).exists(), "{gone}");
        }
        for kept in ["Extensions", "Login Data", "Preferences"] {
            assert!(default.join(kept).exists(), "{kept}");
        }
        assert_eq!(clear_site_data(&base), 0);
        assert_eq!(clear_site_data(&base.join("nao-existe")), 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn tracking_list_is_valid_json_for_the_page_script() {
        let text = tracking_json();
        assert!(text.starts_with("{\"exact\":[\"fbclid\""));
        assert!(text.contains("\"prefix\":[\"utm_\""));
        assert!(!TRACKING_EXACT.iter().any(|n| n.chars().any(|c| c.is_ascii_uppercase())));
    }
}
