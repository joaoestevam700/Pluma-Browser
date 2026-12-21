//! Importar favoritos de outros navegadores: Chrome, Edge, Brave, Vivaldi, Opera (arquivo
//! "Bookmarks", em JSON) ou um arquivo HTML exportado por qualquer navegador (inclusive Firefox).
//! Aqui só se lê texto; quem abre os arquivos é a janela.

use crate::jsonread::{self, Value};
use crate::store::Entry;
use crate::text::one_line;

/// Máximo de favoritos lidos de um único arquivo.
pub const MAX_PER_FILE: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    /// `%LOCALAPPDATA%`
    Local,
    /// `%APPDATA%`
    Roaming,
}

pub struct Source {
    pub kind: &'static str,
    pub label: &'static str,
    pub base: Base,
    /// Pasta de dados do navegador, a partir de `base`.
    pub dir: &'static str,
    /// `true`: os favoritos ficam em cada perfil ("Default", "Profile 1", ...).
    pub profiles: bool,
}

pub const SOURCES: [Source; 5] = [
    Source { kind: "chrome", label: "Chrome", base: Base::Local, dir: "Google\\Chrome\\User Data", profiles: true },
    Source { kind: "edge", label: "Edge", base: Base::Local, dir: "Microsoft\\Edge\\User Data", profiles: true },
    Source { kind: "brave", label: "Brave", base: Base::Local, dir: "BraveSoftware\\Brave-Browser\\User Data", profiles: true },
    Source { kind: "vivaldi", label: "Vivaldi", base: Base::Local, dir: "Vivaldi\\User Data", profiles: true },
    Source { kind: "opera", label: "Opera", base: Base::Roaming, dir: "Opera Software\\Opera Stable", profiles: false },
];

pub fn source(kind: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|s| s.kind == kind)
}

/// `Some(true)` para o arquivo HTML, `Some(false)` para um navegador conhecido.
pub fn is_html(kind: &str) -> Option<bool> {
    match kind {
        "html" => Some(true),
        k if source(k).is_some() => Some(false),
        _ => None,
    }
}

pub fn label(kind: &str) -> &'static str {
    source(kind).map_or("arquivo", |s| s.label)
}

fn clean(url: &str, title: &str) -> Option<Entry> {
    let url = one_line(url.trim());
    // só endereços da web: nada de javascript:, data:, chrome:// e afins
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 2000 {
        return None;
    }
    let title: String = one_line(title.trim()).chars().take(300).collect();
    Some(Entry { url, title })
}

fn walk(node: &Value, out: &mut Vec<Entry>) {
    if out.len() >= MAX_PER_FILE {
        return;
    }
    if let (Some("url"), Some(url)) = (
        node.get("type").and_then(Value::as_str),
        node.get("url").and_then(Value::as_str),
    ) {
        let title = node.get("name").and_then(Value::as_str).unwrap_or("");
        out.extend(clean(url, title));
    }
    for child in node.get("children").and_then(Value::as_array).unwrap_or(&[]) {
        walk(child, out);
    }
}

/// O arquivo "Bookmarks" de um navegador baseado no Chromium.
pub fn from_chromium(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(Value::Object(roots)) = jsonread::parse(text).as_ref().and_then(|v| v.get("roots")) {
        for (_, root) in roots {
            walk(root, &mut out);
        }
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix('#')
                .and_then(|n| match n.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => n.parse().ok(),
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// O valor de `href` dentro das propriedades de uma tag `<a ...>`.
fn href(attributes: &str) -> Option<String> {
    // maiúsculas e minúsculas só mudam letras ASCII, então os índices valem nos dois textos
    let lower = attributes.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("href") {
        let at = from + found;
        from = at + 4;
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = attributes[at + 4..].trim_start();
        let Some(rest) = rest.strip_prefix('=').filter(|_| before_ok) else {
            continue;
        };
        let rest = rest.trim_start();
        return match rest.chars().next()? {
            quote @ ('"' | '\'') => {
                let inner = &rest[1..];
                inner.find(quote).map(|end| inner[..end].to_string())
            }
            _ => Some(rest.split(char::is_whitespace).next()?.to_string()),
        };
    }
    None
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Arquivo HTML de favoritos (formato "Netscape", exportado por todos os navegadores).
pub fn from_html(text: &str) -> Vec<Entry> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while out.len() < MAX_PER_FILE {
        let Some(found) = lower[at..].find("<a") else {
            break;
        };
        let tag_start = at + found;
        at = tag_start + 2;
        // "<a" precisa ser a tag A (e não <abbr>, <address>...)
        if !lower.as_bytes().get(at).is_some_and(|b| b.is_ascii_whitespace()) {
            continue;
        }
        let Some(tag_end) = lower[at..].find('>').map(|i| at + i) else {
            break;
        };
        let attributes = &text[at..tag_end];
        let close = lower[tag_end..].find("</a>").map_or(text.len(), |i| tag_end + i);
        let title = decode_entities(&strip_tags(&text[tag_end + 1..close]));
        if let Some(url) = href(attributes) {
            out.extend(clean(&decode_entities(&url), &title));
        }
        at = close.max(tag_end);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = r#"{"checksum":"x","roots":{
      "bookmark_bar":{"type":"folder","name":"Barra","children":[
        {"type":"url","name":"Jornal \u00e9 bom","url":"https://jornal.com/"},
        {"type":"folder","name":"Pasta","children":[
          {"type":"url","name":"Fundo","url":"http://fundo.com/a?x=1&y=2"},
          {"type":"folder","name":"Vazia","children":[]}]},
        {"type":"url","name":"Perigo","url":"javascript:alert(1)"},
        {"type":"url","name":"Interna","url":"chrome://settings"},
        {"type":"url","name":"Local","url":"file:///C:/a.txt"}]},
      "other":{"type":"folder","children":[{"type":"url","name":"","url":"https://outro.com/"}]},
      "synced":{"type":"folder","children":[]}},"version":1}"#;

    #[test]
    fn reads_chromium_bookmarks_including_folders_and_skips_unsafe_addresses() {
        let found = from_chromium(CHROME);
        let urls: Vec<&str> = found.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(urls, ["https://jornal.com/", "http://fundo.com/a?x=1&y=2", "https://outro.com/"]);
        assert_eq!(found[0].title, "Jornal é bom");
        assert_eq!(found[2].title, "");
    }

    #[test]
    fn broken_or_foreign_json_gives_nothing() {
        assert!(from_chromium("").is_empty());
        assert!(from_chromium("{").is_empty());
        assert!(from_chromium("[1,2]").is_empty());
        assert!(from_chromium("{\"roots\":5}").is_empty());
        assert!(from_chromium("{\"outra\":{}}").is_empty());
    }

    const HTML: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<DL><p>
  <DT><H3 ADD_DATE="1">Pasta</H3>
  <DL><p>
    <DT><A HREF="https://a.com/?x=1&amp;y=2" ADD_DATE="1" ICON="data:image/png;base64,AAAA">Site &amp; <b>A</b> &#233;</A>
    <DT><a href='https://b.com/' >B</a>
    <DT><A HREF=https://c.com/sem-aspas>C</A>
    <DT><A HREF="javascript:void(0)">Perigo</A>
    <DT><A HREF="ftp://d.com/">FTP</A>
    <DT><A NOHREF="https://nao.com/">Sem href</A>
    <DT><A DATA-HREF="https://nao2.com/" HREF="https://e.com/">E</A>
  </DL><p>
</DL><p>
<ABBR title="x">não é link</ABBR><address>nem isto</address>"#;

    #[test]
    fn reads_html_bookmarks() {
        let found = from_html(HTML);
        let urls: Vec<&str> = found.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://a.com/?x=1&y=2", "https://b.com/", "https://c.com/sem-aspas", "https://e.com/"]
        );
        assert_eq!(found[0].title, "Site & A é");
        assert_eq!(found[1].title, "B");
    }

    #[test]
    fn html_edge_cases_do_not_panic() {
        for text in ["", "<a", "<a ", "<a href", "<a href=", "<a href=\"", "<a href=\"x\"", "<a href=\"https://x.com/\">sem fechar",
                     "<a\thref=\"https://t.com/\">tab</a>", "&", "&#99999999999;", "<a href=\"https://x.com/&#xD800;\">y</a>", "ção <a href='https://ç.com/'>ç</a>"] {
            let _ = from_html(text);
        }
        assert_eq!(from_html("<a\thref=\"https://t.com/\">tab</a>")[0].url, "https://t.com/");
        assert_eq!(from_html("<a href=\"https://x.com/\">sem fechar").len(), 1);
        assert_eq!(from_html("ção <a href='https://ç.com/'>ç</a>")[0].title, "ç");
    }

    #[test]
    fn entities() {
        assert_eq!(decode_entities("a &amp; b &lt;c&gt; &quot;d&quot; &#39;e&#39; &#x41; &nbsp; &; & &#xZZ;"),
                   "a & b <c> \"d\" 'e' A &nbsp; &; & &#xZZ;");
    }

    #[test]
    fn a_huge_file_is_cut_at_the_limit() {
        let mut html = String::new();
        for i in 0..MAX_PER_FILE + 50 {
            html.push_str(&format!("<A HREF=\"https://s.com/{i}\">{i}</A>\n"));
        }
        assert_eq!(from_html(&html).len(), MAX_PER_FILE);
    }

    #[test]
    fn titles_and_addresses_are_single_clean_lines() {
        let found = from_html("<A HREF=\"https://a.com/\">Linha 1\nLinha\t2</A>");
        assert_eq!(found[0].title, "Linha 1 Linha 2");
        let long = format!("<A HREF=\"https://a.com/\">{}</A>", "x".repeat(1000));
        assert_eq!(from_html(&long)[0].title.chars().count(), 300);
    }

    #[test]
    fn sources_are_well_formed() {
        for s in &SOURCES {
            assert!(!s.dir.contains("..") && !s.dir.starts_with('\\') && !s.dir.contains(':'), "{}", s.kind);
            assert_eq!(is_html(s.kind), Some(false));
            assert_eq!(label(s.kind), s.label);
        }
        assert_eq!(is_html("html"), Some(true));
        assert_eq!(is_html("../../etc"), None);
        assert!(source("html").is_none());
    }
}
