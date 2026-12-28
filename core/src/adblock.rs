//! Bloqueador de anúncios.
//!
//! Entende o formato das listas EasyList / Adblock Plus (a parte mais usada dele) e o
//! formato "hosts". Regras que ele não entende são ignoradas, nunca adivinhadas.
//!
//! Para continuar rápido com dezenas de milhares de regras, cada regra é guardada em um
//! índice: pelo nome do site (`||site.com^`) ou por uma palavra que ela exige na URL.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::text::json;
use crate::url;

pub const DOCUMENT: u16 = 1 << 0;
pub const SUBDOCUMENT: u16 = 1 << 1;
pub const STYLESHEET: u16 = 1 << 2;
pub const IMAGE: u16 = 1 << 3;
pub const MEDIA: u16 = 1 << 4;
pub const FONT: u16 = 1 << 5;
pub const SCRIPT: u16 = 1 << 6;
pub const XHR: u16 = 1 << 7;
pub const WEBSOCKET: u16 = 1 << 8;
pub const PING: u16 = 1 << 9;
pub const OTHER: u16 = 1 << 10;
pub const POPUP: u16 = 1 << 11;

const ALL_TYPES: u16 = 0x0FFF;
/// Regra sem tipo explícito não vale para a página principal nem para pop-ups.
const DEFAULT_TYPES: u16 = ALL_TYPES & !(DOCUMENT | POPUP);
const MAX_URL: usize = 4096;
/// Quantas regras de esconder "em qualquer site" valem no total (cada uma pesa em todas as páginas).
const MAX_GENERIC: usize = 8000;
/// O mesmo para as regras procedurais, que custam mais (rodam código a cada mudança da página).
const MAX_GENERIC_PROCEDURAL: usize = 1500;
const MAX_PROCEDURAL_PER_PAGE: usize = 1500;

fn type_from_name(name: &str) -> Option<u16> {
    Some(match name {
        "document" | "doc" => DOCUMENT,
        "subdocument" | "frame" => SUBDOCUMENT,
        "stylesheet" | "css" => STYLESHEET,
        "image" => IMAGE,
        "media" => MEDIA,
        "font" => FONT,
        "script" => SCRIPT,
        "xmlhttprequest" | "xhr" => XHR,
        "websocket" => WEBSOCKET,
        "ping" | "beacon" => PING,
        "other" | "object" => OTHER,
        "popup" => POPUP,
        "all" => ALL_TYPES,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Anchor {
    None,
    Start,
    Domain,
}

struct Rule {
    pattern: Box<[u8]>,
    anchor: Anchor,
    end: bool,
    types: u16,
    third_party: Option<bool>,
    only_on: Vec<Box<str>>,
    not_on: Vec<Box<str>>,
    /// `to=` / `denyallow=`: sites de destino a que a regra se limita ou que ela deixa passar.
    only_to: Vec<Box<str>>,
    not_to: Vec<Box<str>>,
    /// `$important`: vale mesmo quando uma regra de liberar (`@@`) casa.
    important: bool,
}

struct Query {
    url: String,
    host_start: usize,
    host_end: usize,
    page_host: String,
    third_party: bool,
    kind: u16,
}

impl Query {
    fn new(request: &str, page: &str, kind: u16) -> Option<Query> {
        let mut cut = request.len().min(MAX_URL);
        while !request.is_char_boundary(cut) {
            cut -= 1;
        }
        let lower = request[..cut].to_ascii_lowercase();
        let (host_start, host_end) = url::host_range(&lower)?;
        let page_host = url::host(page);
        let third_party = !page_host.is_empty()
            && url::site(&page_host) != url::site(lower[host_start..host_end].trim_end_matches('.'));
        Some(Query {
            url: lower,
            host_start,
            host_end,
            page_host,
            third_party,
            kind,
        })
    }

    fn host(&self) -> &str {
        self.url[self.host_start..self.host_end].trim_end_matches('.')
    }
}

/// `host` é `domain` ou um subdomínio dele.
fn within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// `a.b.c` -> `a.b.c`, `b.c`, `c`
fn suffixes(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host).filter(|h| !h.is_empty()), |h| {
        h.split_once('.').map(|(_, rest)| rest)
    })
}

fn is_separator(c: u8) -> bool {
    !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'%') || c >= 0x80)
}

/// Compara o padrão a partir do começo de `text`. `*` é curinga e `^` é separador.
fn glob(pattern: &[u8], text: &[u8], to_end: bool) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    loop {
        if p == pattern.len() {
            if !to_end || t == text.len() {
                return true;
            }
        } else if pattern[p] == b'*' {
            p += 1;
            star = Some((p, t));
            continue;
        } else if t < text.len()
            && (pattern[p] == text[t] || (pattern[p] == b'^' && is_separator(text[t])))
        {
            p += 1;
            t += 1;
            continue;
        } else if t == text.len() && pattern[p] == b'^' {
            p += 1;
            continue;
        }
        match star {
            Some((sp, st)) if st < text.len() => {
                star = Some((sp, st + 1));
                p = sp;
                t = st + 1;
            }
            _ => return false,
        }
    }
}

impl Rule {
    fn options_allow(&self, q: &Query) -> bool {
        self.types & q.kind != 0
            && self.third_party.is_none_or(|wanted| wanted == q.third_party)
            && (self.only_on.is_empty() || self.only_on.iter().any(|d| within(&q.page_host, d)))
            && !self.not_on.iter().any(|d| within(&q.page_host, d))
            && (self.only_to.is_empty() || self.only_to.iter().any(|d| within(q.host(), d)))
            && !self.not_to.iter().any(|d| within(q.host(), d))
    }

    fn pattern_matches(&self, q: &Query) -> bool {
        let url = q.url.as_bytes();
        match self.anchor {
            Anchor::Start => glob(&self.pattern, url, self.end),
            Anchor::Domain => {
                let mut at = q.host_start;
                loop {
                    if glob(&self.pattern, &url[at..], self.end) {
                        return true;
                    }
                    match url[at..q.host_end].iter().position(|&b| b == b'.') {
                        Some(dot) => at += dot + 1,
                        None => return false,
                    }
                }
            }
            Anchor::None => match self.pattern.first() {
                None => true,
                Some(&first) => (0..url.len()).any(|i| {
                    (first == b'^' || first == b'*' || url[i] == first)
                        && glob(&self.pattern, &url[i..], self.end)
                }),
            },
        }
    }

    /// Para regras do tipo `||site.com^`, que podem ser achadas direto pelo nome do site.
    fn plain_host(&self) -> Option<&str> {
        if self.anchor != Anchor::Domain || self.end {
            return None;
        }
        let host = std::str::from_utf8(self.pattern.strip_suffix(b"^")?).ok()?;
        let ok = !host.is_empty()
            && !host.starts_with('.')
            && !host.ends_with('.')
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_');
        ok.then_some(host)
    }
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'%'
}

#[derive(Default)]
struct Index {
    rules: Vec<Rule>,
    by_host: HashMap<Box<str>, Vec<u32>>,
    by_token: HashMap<Box<str>, Vec<u32>>,
    rest: Vec<u32>,
}

impl Index {
    /// Escolhe uma palavra que obrigatoriamente aparece inteira em toda URL que casa.
    fn best_token<'r>(&self, rule: &'r Rule) -> Option<&'r str> {
        let p = &rule.pattern;
        let mut best: Option<(&str, usize)> = None;
        let mut i = 0;
        while i < p.len() {
            if !is_token_byte(p[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < p.len() && is_token_byte(p[i]) {
                i += 1;
            }
            let left_ok = if start == 0 {
                rule.anchor != Anchor::None
            } else {
                p[start - 1] != b'*' && p[start - 1] < 0x80
            };
            let right_ok = if i == p.len() {
                rule.end
            } else {
                p[i] != b'*' && p[i] < 0x80
            };
            if i - start < 2 || !left_ok || !right_ok {
                continue;
            }
            let Ok(token) = std::str::from_utf8(&p[start..i]) else {
                continue;
            };
            let mut cost = self.by_token.get(token).map_or(0, Vec::len);
            if matches!(token, "http" | "https" | "www" | "com" | "net" | "js" | "br") {
                cost += 10_000;
            }
            if best.is_none_or(|(t, c)| cost < c || (cost == c && token.len() > t.len())) {
                best = Some((token, cost));
            }
        }
        best.map(|(t, _)| t)
    }

    fn add(&mut self, rule: Rule) {
        let id = self.rules.len() as u32;
        if let Some(host) = rule.plain_host() {
            self.by_host.entry(host.into()).or_default().push(id);
        } else if let Some(token) = self.best_token(&rule) {
            self.by_token.entry(token.into()).or_default().push(id);
        } else {
            self.rest.push(id);
        }
        self.rules.push(rule);
    }

    fn matches(&self, q: &Query) -> bool {
        self.matching(q, false)
    }

    /// Como `matches`; com `only_important`, só olha as regras `$important`.
    fn matching(&self, q: &Query, only_important: bool) -> bool {
        let full = |id: &u32| {
            let rule = &self.rules[*id as usize];
            (!only_important || rule.important) && rule.options_allow(q) && rule.pattern_matches(q)
        };
        for host in suffixes(q.host()) {
            if let Some(ids) = self.by_host.get(host) {
                if ids.iter().any(|&id| {
                    let rule = &self.rules[id as usize];
                    (!only_important || rule.important) && rule.options_allow(q)
                }) {
                    return true;
                }
            }
        }
        for token in q
            .url
            .split(|c: char| !(c.is_ascii() && is_token_byte(c as u8)))
            .filter(|t| t.len() >= 2)
        {
            if self.by_token.get(token).is_some_and(|ids| ids.iter().any(full)) {
                return true;
            }
        }
        self.rest.iter().any(full)
    }
}

fn parse_network(line: &str) -> Option<(bool, Rule)> {
    let (exception, mut body) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let is_regex = |s: &str| s.len() > 1 && s.starts_with('/') && s.ends_with('/');
    if is_regex(body) {
        return None;
    }

    let (mut wanted, mut unwanted) = (0u16, 0u16);
    let mut third_party = None;
    let mut only_on: Vec<Box<str>> = Vec::new();
    let mut not_on: Vec<Box<str>> = Vec::new();
    let (mut only_to, mut not_to): (Vec<Box<str>>, Vec<Box<str>>) = (Vec::new(), Vec::new());
    let mut important = false;

    if let Some(at) = body.rfind('$') {
        let options = &body[at + 1..];
        body = &body[..at];
        for option in options.split(',') {
            let option = option.trim().to_ascii_lowercase();
            if let Some(list) = option
                .strip_prefix("domain=")
                .or_else(|| option.strip_prefix("from="))
            {
                domain_list(list, &mut only_on, &mut not_on)?;
                continue;
            }
            if let Some(list) = option.strip_prefix("to=") {
                domain_list(list, &mut only_to, &mut not_to)?;
                continue;
            }
            if let Some(list) = option.strip_prefix("denyallow=") {
                // só sites inteiros: `a.com|b.com`
                for domain in list.split('|') {
                    if domain.is_empty() || domain.contains(['*', '~']) {
                        return None;
                    }
                    not_to.push(domain.into());
                }
                continue;
            }
            match option.as_str() {
                "third-party" | "3p" | "~first-party" => third_party = Some(true),
                "~third-party" | "first-party" | "1p" => third_party = Some(false),
                "important" => important = true,
                "match-case" => {}
                other => match other.strip_prefix('~') {
                    Some(name) => unwanted |= type_from_name(name)?,
                    None => wanted |= type_from_name(other)?,
                },
            }
        }
    }
    if is_regex(body) {
        return None;
    }

    let mut anchor = Anchor::None;
    if let Some(rest) = body.strip_prefix("||") {
        anchor = Anchor::Domain;
        body = rest;
    } else if let Some(rest) = body.strip_prefix('|') {
        anchor = Anchor::Start;
        body = rest;
    }
    let mut end = false;
    if let Some(rest) = body.strip_suffix('|') {
        end = true;
        body = rest;
    }
    if body.starts_with('*') {
        anchor = Anchor::None;
        body = body.trim_start_matches('*');
    }
    if body.ends_with('*') {
        end = false;
        body = body.trim_end_matches('*');
    }
    // Um padrão curto demais só é aceito se a regra for limitada a sites específicos.
    if body.len() < 3 && only_on.is_empty() {
        return None;
    }

    let types = if wanted != 0 {
        wanted & !unwanted
    } else {
        DEFAULT_TYPES & !unwanted
    };
    Some((
        exception,
        Rule {
            pattern: body.to_ascii_lowercase().into_bytes().into_boxed_slice(),
            anchor,
            end,
            types,
            third_party,
            only_on,
            not_on,
            only_to,
            not_to,
            important,
        },
    ))
}

/// Lista de sites de uma opção (`domain=a.com|~b.com`). `None` se não houver o que usar.
fn domain_list(list: &str, only: &mut Vec<Box<str>>, not: &mut Vec<Box<str>>) -> Option<()> {
    let mut had_positive = false;
    let before = only.len();
    for domain in list.split('|') {
        match domain.strip_prefix('~') {
            Some(d) if !d.is_empty() && !d.contains('*') => not.push(d.into()),
            Some(_) => return None,
            None => {
                had_positive = true;
                if !domain.is_empty() && !domain.contains('*') {
                    only.push(domain.into());
                }
            }
        }
    }
    if had_positive && only.len() == before {
        return None;
    }
    Some(())
}

pub(crate) fn safe_selector(selector: &str) -> bool {
    const UNSUPPORTED: [&str; 18] = [
        "{",
        "}",
        "/*",
        ":-abp-",
        ":has-text",
        ":contains(",
        ":matches-",
        ":min-text-length(",
        ":upward",
        ":xpath",
        ":remove",
        ":style(",
        "+js(",
        ":others(",
        ":watch-attr(",
        ":nth-ancestor(",
        ":if(",
        ":if-not(",
    ];
    !selector.is_empty()
        && !selector.starts_with(['+', '^'])
        && !UNSUPPORTED.iter().any(|u| selector.contains(u))
}

/// Operadores que o `procedural.js` sabe fazer.
const PROCEDURAL_OPS: [&str; 8] = [
    "has-text",
    "min-text-length",
    "matches-css",
    "matches-attr",
    "upward",
    "xpath",
    "remove",
    "style",
];
/// Pseudo-funções comuns do CSS, que o navegador entende sozinho.
const NATIVE_FUNCTIONS: [&str; 10] = [
    "not",
    "is",
    "where",
    "has",
    "nth-child",
    "nth-of-type",
    "nth-last-child",
    "nth-last-of-type",
    "lang",
    "dir",
];

/// Fim do parêntese que abre em `open` (conta os parênteses e respeita aspas).
fn matching_paren(chars: &[char], open: usize) -> Option<usize> {
    let (mut depth, mut quote) = (0i32, None);
    let mut i = open;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == '\\' {
                i += 1;
            } else if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Confere uma regra de esconder com operadores procedurais (`div.aviso:has-text(cookies)`) e a
/// devolve com os apelidos trocados pelos nomes do Pluma. `None` se algo estiver fora do que o
/// `procedural.js` sabe fazer: nesse caso a regra é ignorada, nunca adivinhada.
pub(crate) fn procedural_selector(selector: &str) -> Option<String> {
    let text = selector.trim();
    if text.is_empty() || text.len() > 1000 || text.starts_with(['+', '^']) {
        return None;
    }
    if text.chars().any(char::is_control) || ["{", "}", "/*", "+js("].iter().any(|bad| text.contains(bad)) {
        return None;
    }
    let text = text.replace(":-abp-contains(", ":has-text(").replace(":contains(", ":has-text(");
    let chars: Vec<char> = text.chars().collect();
    let mut ops: Vec<String> = Vec::new();
    let (mut depth, mut i) = (0i32, 0usize);
    while i < chars.len() {
        match chars[i] {
            '"' | '\'' => {
                // texto entre aspas fora de um operador (valor de atributo, por exemplo)
                let q = chars[i];
                i += 1;
                while i < chars.len() && chars[i] != q {
                    i += if chars[i] == '\\' { 2 } else { 1 };
                }
            }
            '[' => {
                let mut quote = None;
                while i < chars.len() {
                    let c = chars[i];
                    match quote {
                        Some(q) if c == q => quote = None,
                        Some(_) => {}
                        None if c == '"' || c == '\'' => quote = Some(c),
                        None if c == ']' => break,
                        None => {}
                    }
                    i += 1;
                }
            }
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ':' if chars.get(i + 1) != Some(&':') && i.checked_sub(1).is_none_or(|p| chars[p] != ':') => {
                let name: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric() || **c == '-')
                    .collect();
                let after = i + 1 + name.len();
                if chars.get(after) == Some(&'(') {
                    if PROCEDURAL_OPS.contains(&name.as_str()) {
                        // um operador procedural não pode ficar dentro de :not(), :has()...
                        if depth > 0 {
                            return None;
                        }
                        let close = matching_paren(&chars, after)?;
                        ops.push(name);
                        i = close;
                    } else if !NATIVE_FUNCTIONS.contains(&name.as_str()) {
                        return None;
                    }
                } else if name.starts_with("-abp-") || name.starts_with("matches-") {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if depth != 0 || ops.is_empty() {
        return None;
    }
    // "remove" e "style" fazem alguma coisa com o que foi achado: só podem ser o último
    if ops.iter().rev().skip(1).any(|op| op == "remove" || op == "style") {
        return None;
    }
    if text.starts_with(':') && !text.starts_with(":xpath(") {
        return None;
    }
    Some(text)
}

/// Separa `dominios##seletor`. Devolve `None` para regras de rede.
fn split_cosmetic(line: &str) -> Option<(&str, &str, &str)> {
    let at = line.find('#')?;
    let domains = &line[..at];
    if domains.contains(['/', '|', '^', '$', '=', '?', '&', ' ']) {
        return None;
    }
    let rest = &line[at..];
    for marker in ["#@#", "##", "#?#", "#$#", "#%#"] {
        if let Some(selector) = rest.strip_prefix(marker) {
            return Some((domains, marker, selector));
        }
    }
    None
}

const MAX_SCRIPTLET_LINES: usize = 40_000;
const MAX_SCRIPTLET_ARGS: usize = 12;
const MAX_SCRIPTLET_ARG_LEN: usize = 1000;

/// Separa os argumentos de `+js(...)`: vírgula separa, `\,` é uma vírgula de verdade e um
/// argumento pode vir entre aspas (`'a, b'`). `None` se algo estiver fora do normal.
fn scriptlet_args(inner: &str) -> Option<Vec<String>> {
    let inner = inner.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    let chars: Vec<char> = inner.chars().collect();
    let mut args = Vec::new();
    let mut i = 0;
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut arg = String::new();
        let quote = chars.get(i).copied().filter(|c| matches!(c, '\'' | '"' | '`'));
        let mut quoted = false;
        if let Some(q) = quote {
            // aspas só valem se fecharem logo antes de uma vírgula ou do fim
            let mut j = i + 1;
            let mut text = String::new();
            while j < chars.len() {
                if chars[j] == '\\' && j + 1 < chars.len() && chars[j + 1] == q {
                    text.push(q);
                    j += 2;
                } else if chars[j] == q {
                    let mut k = j + 1;
                    while k < chars.len() && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if k == chars.len() || chars[k] == ',' {
                        quoted = true;
                        i = k;
                        break;
                    }
                    text.push(q);
                    j += 1;
                } else {
                    text.push(chars[j]);
                    j += 1;
                }
            }
            if quoted {
                arg = text;
            }
        }
        if !quoted {
            while i < chars.len() && chars[i] != ',' {
                if chars[i] == '\\' && chars.get(i + 1) == Some(&',') {
                    arg.push(',');
                    i += 2;
                } else {
                    arg.push(chars[i]);
                    i += 1;
                }
            }
            arg = arg.trim().to_string();
        }
        if arg.chars().count() > MAX_SCRIPTLET_ARG_LEN || args.len() >= MAX_SCRIPTLET_ARGS {
            return None;
        }
        args.push(arg);
        if i >= chars.len() {
            return Some(args);
        }
        i += 1; // a vírgula
    }
}

/// Nome do remendo na forma "oficial" e só se o Pluma souber fazê-lo.
fn normalize_scriptlet(mut args: Vec<String>) -> Option<Vec<String>> {
    let name = args[0].trim_end_matches(".js");
    let name = name.strip_prefix("ubo-").unwrap_or(name);
    let canonical = match name {
        "set" | "set-constant" => "set-constant",
        "aopr" | "abort-on-property-read" => "abort-on-property-read",
        "aopw" | "abort-on-property-write" => "abort-on-property-write",
        "acs" | "acis" | "abort-current-script" | "abort-current-inline-script" => {
            "abort-current-script"
        }
        "json-prune" => "json-prune",
        "json-prune-fetch-response" => "json-prune-fetch-response",
        "json-prune-xhr-response" => "json-prune-xhr-response",
        "nostif" | "no-setTimeout-if" | "setTimeout-defuser" => "no-setTimeout-if",
        "nosiif" | "no-setInterval-if" | "setInterval-defuser" => "no-setInterval-if",
        "aeld" | "prevent-addEventListener" | "addEventListener-defuser" => {
            "prevent-addEventListener"
        }
        "nowebrtc" => "nowebrtc",
        "ra" | "remove-attr" => "remove-attr",
        "rc" | "remove-class" => "remove-class",
        "rmnt" | "remove-node-text" => "remove-node-text",
        "nowoif" | "no-window-open-if" | "window.open-defuser" => "window.open-defuser",
        "prevent-fetch" | "no-fetch-if" => "no-fetch-if",
        "prevent-xhr" | "no-xhr-if" => "no-xhr-if",
        "set-cookie" => "set-cookie",
        "set-local-storage-item" => "set-local-storage-item",
        "set-session-storage-item" => "set-session-storage-item",
        "set-attr" => "set-attr",
        "disable-newtab-links" => "disable-newtab-links",
        "noeval" => "noeval",
        "noeval-if" => "noeval-if",
        "href-sanitizer" => "href-sanitizer",
        "nano-stb" | "nano-setTimeout-booster" | "adjust-setTimeout" => "adjust-setTimeout",
        "nano-sib" | "nano-setInterval-booster" | "adjust-setInterval" => "adjust-setInterval",
        _ => return None,
    };
    args[0] = canonical.to_string();
    Some(args)
}

#[derive(Default)]
pub struct Engine {
    block: Index,
    allow: Index,
    generic_css: Vec<String>,
    site_css: HashMap<String, Vec<String>>,
    /// Regras "procedurais" (`:has-text`, `:upward`...): rodam num script da página (`procedural.js`).
    generic_proc: Vec<String>,
    site_proc: HashMap<String, Vec<String>>,
    css_exceptions: HashMap<String, HashSet<String>>,
    global_css_exceptions: HashSet<String>,
    /// Linhas prontas da tabela de scriptlets: `site<TAB>[...]` ou `site<TAB>![...]` (exceção).
    scriptlets: BTreeSet<String>,
    ignored: usize,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Acrescenta uma lista inteira.
    ///
    /// `generic_cosmetics` controla se as regras de esconder elementos que valem para
    /// *todos* os sites são usadas. Nas listas grandes elas são milhares e deixam as
    /// páginas lentas, então o navegador as liga só para a lista pequena que vem com ele.
    pub fn add_list(&mut self, list: &str, generic_cosmetics: bool) {
        for line in list.lines() {
            self.add_line(line.trim_start_matches('\u{feff}').trim(), generic_cosmetics);
        }
    }

    fn add_line(&mut self, line: &str, generic_cosmetics: bool) {
        let comment = line.is_empty()
            || line.starts_with('!')
            || line.starts_with('[')
            || line == "#"
            || line.starts_with("# ");
        if comment {
            return;
        }
        if let Some((domains, marker, selector)) = split_cosmetic(line) {
            self.add_cosmetic(domains, marker, selector.trim(), generic_cosmetics);
            return;
        }

        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        if matches!(first, "0.0.0.0" | "127.0.0.1" | "::" | "::1") {
            for host in words.take_while(|w| !w.starts_with('#')) {
                if host.contains('.') && host.parse::<std::net::IpAddr>().is_err() {
                    if let Some((_, rule)) = parse_network(&format!("||{host}^")) {
                        self.block.add(rule);
                    }
                }
            }
            return;
        }

        match parse_network(line) {
            Some((true, rule)) => self.allow.add(rule),
            Some((false, rule)) => self.block.add(rule),
            None => self.ignored += 1,
        }
    }

    fn add_cosmetic(&mut self, domains: &str, marker: &str, selector: &str, generic: bool) {
        if selector.starts_with("+js(") && matches!(marker, "##" | "#@#") {
            if !self.add_scriptlet(domains, marker == "#@#", selector) {
                self.ignored += 1;
            }
            return;
        }
        if !matches!(marker, "##" | "#@#" | "#?#") {
            self.ignored += 1;
            return;
        }
        let procedural = !safe_selector(selector);
        let selector = if procedural {
            match procedural_selector(selector) {
                Some(normalized) => normalized,
                None => {
                    self.ignored += 1;
                    return;
                }
            }
        } else {
            selector.to_string()
        };
        let exception = marker == "#@#";
        let mut positive = false;
        for domain in domains.split(',').map(str::trim).filter(|d| !d.is_empty()) {
            let (negated, domain) = match domain.strip_prefix('~') {
                Some(d) => (true, d),
                None => (false, domain),
            };
            positive |= !negated;
            if domain.contains('*') {
                continue;
            }
            let domain = domain.to_ascii_lowercase();
            if negated != exception {
                self.css_exceptions
                    .entry(domain)
                    .or_default()
                    .insert(selector.clone());
            } else if !exception {
                let site = if procedural { &mut self.site_proc } else { &mut self.site_css };
                site.entry(domain).or_default().push(selector.clone());
            }
        }
        if !positive {
            if exception && domains.is_empty() {
                self.global_css_exceptions.insert(selector);
            } else if !exception && generic {
                if procedural {
                    if self.generic_proc.len() < MAX_GENERIC_PROCEDURAL {
                        self.generic_proc.push(selector);
                    }
                } else if self.generic_css.len() < MAX_GENERIC {
                    self.generic_css.push(selector);
                }
            }
        }
    }

    /// `sites##+js(nome, arg, ...)` e `sites#@#+js(...)`. Devolve `false` se a regra não serve.
    ///
    /// Só entram os "remendos" que o Pluma sabe fazer (ver `scriptlets.js`); os outros são
    /// ignorados. Regras sem site (valem para tudo) e com site "curinga" (`site.*`) também.
    fn add_scriptlet(&mut self, domains: &str, exception: bool, selector: &str) -> bool {
        let Some(args) = selector
            .strip_prefix("+js(")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(scriptlet_args)
        else {
            return false;
        };
        // `#@#+js()` sem nada dentro desliga todos os remendos do site
        let args = match (args.is_empty(), exception) {
            (true, true) => args,
            (true, false) => return false,
            (false, _) => match normalize_scriptlet(args) {
                Some(args) => args,
                None => return false,
            },
        };
        let encoded = format!(
            "[{}]",
            args.iter().map(|a| json(a)).collect::<Vec<_>>().join(",")
        );
        let mut accepted = false;
        for domain in domains.split(',').map(str::trim).filter(|d| !d.is_empty()) {
            let (negated, domain) = match domain.strip_prefix('~') {
                Some(d) => (true, d),
                None => (false, domain),
            };
            // `~site#@#` ("exceto neste site") não tem equivalente simples: fica de fora
            if negated && exception {
                continue;
            }
            let valid = !domain.is_empty()
                && domain.len() <= 253
                && domain
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
            if !valid {
                continue;
            }
            accepted = true;
            if self.scriptlets.len() < MAX_SCRIPTLET_LINES {
                // `~site##+js(...)` tira o remendo daquele site (e dos subsites dele)
                let off = exception || negated;
                self.scriptlets.insert(format!(
                    "{}\t{}{encoded}",
                    domain.to_ascii_lowercase(),
                    if off { "!" } else { "" }
                ));
            }
        }
        accepted
    }

    /// Tabela de remendos para o `scriptlets.js` (uma linha por regra, cada uma entre `\n`).
    pub fn scriptlet_table(&self) -> String {
        let mut table = String::with_capacity(self.scriptlets.len() * 80 + 2);
        for line in &self.scriptlets {
            table.push('\n');
            table.push_str(line);
        }
        table.push('\n');
        table
    }

    pub fn scriptlet_count(&self) -> usize {
        self.scriptlets.len()
    }

    fn page_is_allowed(&self, page: &str) -> bool {
        Query::new(page, page, DOCUMENT).is_some_and(|q| self.allow.matches(&q))
    }

    /// Deve bloquear o pedido de `request` feito pela página `page`?
    pub fn should_block(&self, request: &str, page: &str, kind: u16) -> bool {
        let Some(query) = Query::new(request, page, kind) else {
            return false;
        };
        if self.page_is_allowed(page) {
            return false;
        }
        // `$important` passa por cima das exceções comuns (`@@`)
        self.block.matching(&query, true) || (self.block.matches(&query) && !self.allow.matches(&query))
    }

    /// Seletores que não valem para este site (exceções `#@#`).
    fn excluded_for(&self, host: &str) -> HashSet<&str> {
        let mut excluded: HashSet<&str> =
            self.global_css_exceptions.iter().map(String::as_str).collect();
        for domain in suffixes(host) {
            if let Some(set) = self.css_exceptions.get(domain) {
                excluded.extend(set.iter().map(String::as_str));
            }
        }
        excluded
    }

    /// CSS que esconde os espaços de anúncio na página.
    pub fn cosmetic_css(&self, page: &str) -> String {
        let host = url::host(page);
        if host.is_empty() || self.page_is_allowed(page) {
            return String::new();
        }
        let excluded = self.excluded_for(&host);
        let specific = suffixes(&host)
            .filter_map(|d| self.site_css.get(d))
            .flatten();
        let mut css = String::new();
        for selector in self.generic_css.iter().chain(specific) {
            if !excluded.contains(selector.as_str()) {
                css.push_str(selector);
                css.push_str("{display:none!important}\n");
            }
        }
        css
    }

    /// Regras procedurais (`:has-text`, `:upward`...) que valem para a página.
    pub fn procedural_rules(&self, page: &str) -> Vec<String> {
        let host = url::host(page);
        if host.is_empty() || self.page_is_allowed(page) {
            return Vec::new();
        }
        let excluded = self.excluded_for(&host);
        let specific = suffixes(&host)
            .filter_map(|d| self.site_proc.get(d))
            .flatten();
        let mut seen = HashSet::new();
        self.generic_proc
            .iter()
            .chain(specific)
            .filter(|r| !excluded.contains(r.as_str()) && seen.insert(r.as_str()))
            .take(MAX_PROCEDURAL_PER_PAGE)
            .cloned()
            .collect()
    }

    pub fn rule_count(&self) -> usize {
        self.block.rules.len()
            + self.allow.rules.len()
            + self.generic_css.len()
            + self.site_css.values().map(Vec::len).sum::<usize>()
            + self.generic_proc.len()
            + self.site_proc.values().map(Vec::len).sum::<usize>()
    }

    pub fn ignored_count(&self) -> usize {
        self.ignored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(list: &str) -> Engine {
        let mut e = Engine::new();
        e.add_list(list, true);
        e
    }

    const PAGE: &str = "https://jornal.com.br/noticia";

    fn blocks(e: &Engine, url: &str, kind: u16) -> bool {
        e.should_block(url, PAGE, kind)
    }

    #[test]
    fn domain_rules_respect_boundaries() {
        let e = engine("||doubleclick.net^");
        assert!(blocks(&e, "https://doubleclick.net/x", SCRIPT));
        assert!(blocks(&e, "https://googleads.g.doubleclick.net/pagead/x.js", SCRIPT));
        assert!(blocks(&e, "https://DoubleClick.NET:443/x", IMAGE));
        assert!(!blocks(&e, "https://doubleclick.net.exemplo.com/x", SCRIPT));
        assert!(!blocks(&e, "https://notdoubleclick.net/x", SCRIPT));
        assert!(!blocks(&e, "https://exemplo.com/?u=doubleclick.net", SCRIPT));
        assert!(!blocks(&e, "https://doubleclick.net/", DOCUMENT));
    }

    #[test]
    fn substrings_wildcards_separators_and_anchors() {
        let e = engine("/banner/ads/*\n-ad-300x250.\n||site.com/track^\n|https://ads.\n.swf|\n/promo/*/pixel.");
        assert!(blocks(&e, "https://a.com/banner/ads/1.png", IMAGE));
        assert!(blocks(&e, "https://a.com/x-ad-300x250.gif", IMAGE));
        assert!(blocks(&e, "https://site.com/track?id=1", XHR));
        assert!(blocks(&e, "https://site.com/track", XHR));
        assert!(!blocks(&e, "https://site.com/tracking", XHR));
        assert!(blocks(&e, "https://ads.exemplo.org/a", SCRIPT));
        assert!(!blocks(&e, "https://exemplo.org/?r=https://ads.x", SCRIPT));
        assert!(blocks(&e, "https://a.com/f.swf", OTHER));
        assert!(!blocks(&e, "https://a.com/f.swf?x", OTHER));
        assert!(blocks(&e, "https://a.com/promo/2026/dez/pixel.gif", IMAGE));
    }

    #[test]
    fn options() {
        let e = engine(
            "||tracker.com^$third-party\n||img.com^$image\n||w.com^$domain=jornal.com.br|~blog.jornal.com.br\n||s.com^$~script",
        );
        assert!(blocks(&e, "https://tracker.com/t", SCRIPT));
        assert!(!e.should_block("https://cdn.tracker.com/t", "https://tracker.com/", SCRIPT));
        assert!(blocks(&e, "https://img.com/a", IMAGE));
        assert!(!blocks(&e, "https://img.com/a", SCRIPT));
        assert!(blocks(&e, "https://w.com/a", SCRIPT));
        assert!(!e.should_block("https://w.com/a", "https://blog.jornal.com.br/", SCRIPT));
        assert!(!e.should_block("https://w.com/a", "https://outro.com/", SCRIPT));
        assert!(blocks(&e, "https://s.com/a", IMAGE));
        assert!(!blocks(&e, "https://s.com/a", SCRIPT));
    }

    #[test]
    fn exceptions_hosts_format_and_popups() {
        let e = engine(
            "0.0.0.0 ads.ruim.com outro.ruim.com # comentário\n127.0.0.1 localhost\n||cdn.com^\n@@||cdn.com/necessario.js$script\n@@||liberado.com^$document\n||popunder.com^$popup",
        );
        assert!(blocks(&e, "https://ads.ruim.com/x", SCRIPT));
        assert!(blocks(&e, "https://outro.ruim.com/x", SCRIPT));
        assert!(!blocks(&e, "http://localhost/x", SCRIPT));
        assert!(blocks(&e, "https://cdn.com/anuncio.js", SCRIPT));
        assert!(!blocks(&e, "https://cdn.com/necessario.js", SCRIPT));
        assert!(!e.should_block("https://cdn.com/anuncio.js", "https://liberado.com/a", SCRIPT));
        assert!(blocks(&e, "https://popunder.com/x", POPUP));
        assert!(!blocks(&e, "https://popunder.com/x", SCRIPT));
    }

    #[test]
    fn unsupported_rules_are_ignored_not_guessed() {
        let e = engine("/ads[0-9]+/\n||a.com^$redirect=noop.js\n||b.com^$csp=default-src\nx.com#?#div:-abp-has(a)\n##+js(set, a, 1)\nab");
        assert_eq!(e.rule_count(), 0);
        assert_eq!(e.ignored_count(), 6);
    }

    #[test]
    fn cosmetic_rules() {
        let e = engine(
            "##.publicidade\n###banner-topo\njornal.com.br##.patrocinado\nblog.com##.so-no-blog\njornal.com.br#@#.publicidade\n~jornal.com.br##.menos-no-jornal\n##div{color:red}",
        );
        let css = e.cosmetic_css(PAGE);
        assert!(css.contains("#banner-topo{display:none!important}"));
        assert!(css.contains(".patrocinado{"));
        assert!(!css.contains(".publicidade"));
        assert!(!css.contains(".so-no-blog"));
        assert!(!css.contains(".menos-no-jornal"));
        assert!(!css.contains("color:red"));
        let other = e.cosmetic_css("https://www.blog.com/");
        assert!(other.contains(".publicidade") && other.contains(".so-no-blog"));
        assert!(other.contains(".menos-no-jornal"));
        assert_eq!(e.cosmetic_css("about:blank"), "");
    }

    #[test]
    fn large_list_cosmetics_skip_generic() {
        let mut e = Engine::new();
        e.add_list("##.generico\na.com##.especifico", false);
        let css = e.cosmetic_css("https://a.com/");
        assert!(css.contains(".especifico") && !css.contains(".generico"));
    }

    fn lines(e: &Engine) -> Vec<String> {
        e.scriptlet_table()
            .split('\n')
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn scriptlet_rules_are_parsed_and_normalized() {
        let e = engine(
            "youtube.com##+js(set, ytInitialPlayerResponse.playerAds, undefined)\n\
             a.com,b.com##+js(aopr.js, adblock)\n\
             c.com##+js(acs, document.addEventListener, a\\, b)\n\
             d.com##+js(rmnt, script, 'texto, com vírgula')\n\
             e.com##+js(json-prune, a b , , c)",
        );
        let all = lines(&e);
        assert_eq!(
            all,
            vec![
                "a.com\t[\"abort-on-property-read\",\"adblock\"]",
                "b.com\t[\"abort-on-property-read\",\"adblock\"]",
                "c.com\t[\"abort-current-script\",\"document.addEventListener\",\"a, b\"]",
                "d.com\t[\"remove-node-text\",\"script\",\"texto, com vírgula\"]",
                "e.com\t[\"json-prune\",\"a b\",\"\",\"c\"]",
                "youtube.com\t[\"set-constant\",\"ytInitialPlayerResponse.playerAds\",\"undefined\"]",
            ]
        );
        assert_eq!(e.scriptlet_count(), 6);
        assert_eq!(e.ignored_count(), 0);
        assert_eq!(e.rule_count(), 0);
    }

    #[test]
    fn scriptlet_exceptions_and_negated_sites() {
        let e = engine(
            "a.com,~sub.a.com##+js(set, x, true)\n\
             a.com#@#+js(set-constant, y, 1)\n\
             b.com#@#+js()\n\
             ~c.com#@#+js(set, z, 1)",
        );
        assert_eq!(
            lines(&e),
            vec![
                "a.com\t![\"set-constant\",\"y\",\"1\"]",
                "a.com\t[\"set-constant\",\"x\",\"true\"]",
                "b.com\t![]",
                "sub.a.com\t![\"set-constant\",\"x\",\"true\"]",
            ]
        );
        // `~c.com#@#` não tem equivalente: conta como ignorada
        assert_eq!(e.ignored_count(), 1);
    }

    #[test]
    fn scriptlet_rules_that_cannot_be_used_are_ignored() {
        let e = engine(
            "##+js(set, a, 1)\n\
             sites.*##+js(set, a, 1)\n\
             a.com##+js(trusted-set-constant, a, 1)\n\
             a.com##+js(sumir, a)\n\
             a.com##+js()\n\
             a.com##+js(set, a, 1\n\
             a.com##+js(set,,)\n\
             a.com#?#+js(set, a, 1)",
        );
        // só `a.com##+js(set,,)` passa: o nome é conhecido e os argumentos vazios são
        // decididos pelo próprio remendo, que não faz nada sem propriedade
        assert_eq!(lines(&e), vec!["a.com\t[\"set-constant\",\"\",\"\"]".to_string()]);
        assert_eq!(e.ignored_count(), 7);
    }

    #[test]
    fn scriptlet_limits_and_duplicates() {
        let mut list = String::new();
        for _ in 0..3 {
            list.push_str("a.com##+js(set, x, 1)\n");
        }
        list.push_str(&format!("b.com##+js(set, {}, 1)\n", "x".repeat(1001)));
        list.push_str("c.com##+js(set, a, b, c, d, e, f, g, h, i, j, k, l, m)\n");
        let e = engine(&list);
        assert_eq!(lines(&e).len(), 1);
        assert_eq!(e.ignored_count(), 2);
        assert_eq!(Engine::new().scriptlet_table(), "\n");
    }

    #[test]
    fn scriptlet_table_is_safe_inside_javascript() {
        let e = engine("a.com##+js(rmnt, script, </script><!--\u{2028}\"\\)");
        let table = e.scriptlet_table();
        assert!(!table.contains('<') && !table.contains('\u{2028}'));
        assert_eq!(table.matches('\n').count(), 2);
    }

    /// O índice nunca pode mudar o resultado: compara com o teste de todas as regras.
    #[test]
    fn index_agrees_with_brute_force() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut random = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        const PARTS: [&str; 14] = [
            "ads", "ad", "banner", "track", "com", "x", "/", "/", ".", "-", "_", "?", "=", "300",
        ];
        const RULE_EXTRA: [&str; 3] = ["*", "^", "%20"];
        let mut hits = 0;
        for _ in 0..3000 {
            let mut body = String::new();
            for _ in 0..1 + random(5) {
                if random(6) == 0 {
                    body.push_str(RULE_EXTRA[random(3)]);
                } else {
                    body.push_str(PARTS[random(PARTS.len())]);
                }
            }
            let line = format!(
                "{}{body}{}",
                ["", "|", "||"][random(3)],
                if random(5) == 0 { "|" } else { "" }
            );
            let Some((_, rule)) = parse_network(&line) else {
                continue;
            };
            let mut index = Index::default();
            index.add(rule);
            for _ in 0..40 {
                let mut url = String::from("https://");
                url.push_str(["ads", "x", "banner.ads", "a.track", "com"][random(5)]);
                url.push_str(".com/");
                for _ in 0..random(7) {
                    url.push_str(PARTS[random(PARTS.len())]);
                }
                let q = Query::new(&url, PAGE, SCRIPT).unwrap();
                let rule = &index.rules[0];
                let direct = rule.options_allow(&q) && rule.pattern_matches(&q);
                hits += usize::from(direct);
                assert_eq!(index.matches(&q), direct, "regra {line:?} url {url:?}");
            }
        }
        assert!(hits > 500, "o teste precisa exercitar casos positivos ({hits})");
    }

    #[test]
    fn procedural_selectors_are_checked_and_normalized() {
        for (input, expected) in [
            ("div.aviso:has-text(cookies)", Some("div.aviso:has-text(cookies)")),
            ("div.aviso:contains(cookies)", Some("div.aviso:has-text(cookies)")),
            ("div.aviso:-abp-contains(cookies)", Some("div.aviso:has-text(cookies)")),
            ("span.x:upward(2)", Some("span.x:upward(2)")),
            ("span.x:upward(div.caixa)", Some("span.x:upward(div.caixa)")),
            (".a:has-text(/oi (tudo|bem)/i):upward(1)", Some(".a:has-text(/oi (tudo|bem)/i):upward(1)")),
            ("body:style(overflow: auto !important)", Some("body:style(overflow: auto !important)")),
            ("div.banner:has-text(Aceitar):remove()", Some("div.banner:has-text(Aceitar):remove()")),
            (":xpath(//div[contains(text(),'Ads')])", Some(":xpath(//div[contains(text(),'Ads')])")),
            ("div[data-x=\"a:b(c)\"]:has-text(x)", Some("div[data-x=\"a:b(c)\"]:has-text(x)")),
            ("div:not(.a):has-text(x) > a", Some("div:not(.a):has-text(x) > a")),
            // não suportado ou perigoso: ignorado
            ("div:has-text(x", None),
            ("div:others()", None),
            ("div:matches-media(print):has-text(x)", None),
            ("div:matches-css-before(content: x)", None),
            ("div:not(:has-text(x))", None),
            ("div:has(:upward(2))", None),
            (":has-text(x)", None),
            ("div:remove():has-text(x)", None),
            ("div:style(a: b):remove()", None),
            ("div:has-text(x){color:red}", None),
            ("div:-abp-has(a)", None),
            ("+js(set, a, 1)", None),
            ("div.plain", None),
            ("", None),
        ] {
            assert_eq!(procedural_selector(input).as_deref(), expected, "{input}");
        }
        assert_eq!(procedural_selector(&format!("a:has-text({})", "x".repeat(1100))), None);
    }

    #[test]
    fn procedural_rules_follow_sites_exceptions_and_the_generic_switch() {
        let list = "jornal.com.br##div.aviso:has-text(cookies)\n\
                    jornal.com.br##div.aviso:has-text(cookies)\n\
                    blog.com#?#div.b:contains(x)\n\
                    ##div.geral:has-text(assine)\n\
                    jornal.com.br#@#div.geral:has-text(assine)\n\
                    jornal.com.br#@#div.aviso:has-text(cookies)\n\
                    outro.com##div:others()";
        let mut e = Engine::new();
        e.add_list(list, true);
        assert_eq!(e.ignored_count(), 1);
        assert!(e.procedural_rules(PAGE).is_empty(), "as exceções do site valem");
        let blog = e.procedural_rules("https://www.blog.com/");
        assert_eq!(blog, vec!["div.geral:has-text(assine)", "div.b:has-text(x)"]);
        // listas grandes: regras gerais ficam de fora, as do site entram
        let mut small = Engine::new();
        small.add_list(list, false);
        assert_eq!(small.procedural_rules("https://www.blog.com/"), vec!["div.b:has-text(x)"]);
        // nada para o endereço sem site, nem para site liberado
        assert!(e.procedural_rules("about:blank").is_empty());
        let mut allowed = Engine::new();
        allowed.add_list("a.com##div:has-text(x)\n@@||a.com^$document", false);
        assert!(allowed.procedural_rules("https://a.com/").is_empty());
        assert_eq!(e.rule_count(), 3 + 1);
    }

    #[test]
    fn important_beats_exceptions_but_not_a_site_the_user_allowed() {
        let e = engine("||ads.com^\n@@||ads.com^\n||track.com^$important\n@@||track.com^");
        assert!(!blocks(&e, "https://ads.com/a.js", SCRIPT), "exceção comum vence regra comum");
        assert!(blocks(&e, "https://track.com/a.js", SCRIPT), "$important vence a exceção");
        let liberado = engine("||track.com^$important\n@@||jornal.com.br^$document");
        assert!(!blocks(&liberado, "https://track.com/a.js", SCRIPT), "site liberado continua liberado");
    }

    #[test]
    fn denyallow_to_and_from_limit_where_a_rule_applies() {
        let e = engine(
            "*$script,denyallow=cdn.com|fonts.com,domain=jornal.com.br\n\
             ||pixel.com^$to=pixel.com,from=jornal.com.br\n\
             ||so-aqui.com^$from=outro.com",
        );
        assert!(blocks(&e, "https://x.net/a.js", SCRIPT));
        assert!(!blocks(&e, "https://cdn.com/a.js", SCRIPT), "denyallow libera o destino");
        assert!(!blocks(&e, "https://sub.fonts.com/a.js", SCRIPT));
        assert!(!blocks(&e, "https://x.net/a.png", IMAGE), "só scripts");
        assert!(!e.should_block("https://x.net/a.js", "https://outro.com/", SCRIPT), "só neste site");
        assert!(blocks(&e, "https://pixel.com/p.gif", IMAGE));
        assert!(!blocks(&e, "https://so-aqui.com/p.gif", IMAGE), "from= é o site da página");
        assert!(e.should_block("https://so-aqui.com/p.gif", "https://outro.com/", IMAGE));
        // opções que o Pluma não entende continuam fazendo a regra ser ignorada
        let ignorado = engine("||a.com^$badfilter\n||b.com^$redirect=noopjs\n||c.com^$denyallow=*.x.com");
        assert_eq!(ignorado.ignored_count(), 3);
    }

    #[test]
    fn every_procedural_operator_goes_to_the_procedural_runtime_never_to_plain_css() {
        let mut e = Engine::new();
        e.add_list(
            "a.com##div.a:min-text-length(30)\n\
             a.com##div.b:matches-css(position: fixed)\n\
             a.com##div.c:matches-attr(\"data-x\"=\"1\")\n\
             a.com##div.d:has-text(x)\n\
             a.com##div.e:upward(2)\n\
             a.com##div.f:xpath(./p)\n\
             a.com##div.g:remove()\n\
             a.com##div.h:style(color: red)",
            true,
        );
        assert_eq!(e.procedural_rules("https://a.com/").len(), 8);
        let css = e.cosmetic_css("https://a.com/");
        assert!(css.is_empty(), "nada disso pode virar CSS comum (um seletor inválido derrubaria a regra): {css}");
    }

    #[test]
    fn plain_selectors_with_the_extended_marker_still_work_and_limits_hold() {
        let mut e = Engine::new();
        e.add_list("a.com#?#.simples\nb.com#$#body { x: y }", true);
        assert!(e.cosmetic_css("https://a.com/").contains(".simples{display:none!important}"));
        assert_eq!(e.ignored_count(), 1);
        let mut big = Engine::new();
        let many: String = (0..2000).map(|i| format!("##.g{i}:has-text(x)\n")).collect();
        big.add_list(&many, true);
        assert_eq!(big.procedural_rules("https://a.com/").len(), MAX_GENERIC_PROCEDURAL);
    }
}
