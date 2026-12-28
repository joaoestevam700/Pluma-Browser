//! Atualização do próprio Pluma: versão, anúncio de nova versão no GitHub, conferência do arquivo
//! baixado e a página de novidades.
//!
//! Aqui ficam só as partes sem janela e sem rede: ler o anúncio (JSON do GitHub), comparar versões,
//! calcular a "impressão digital" (SHA-256) do arquivo baixado e montar as páginas de texto.
//! Baixar e trocar o programa é com a parte do Windows (`app/src/selfupdate.rs`).

use crate::jsonread::{self, Value};
use crate::text::html;

/// A versão deste programa: o arquivo `VERSION` na raiz do projeto.
pub fn version() -> &'static str {
    include_str!("../../VERSION").trim()
}

/// O histórico de mudanças que vai dentro do programa.
pub const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

/// Repositório onde as novas versões são publicadas, caso a compilação não diga outro.
pub const DEFAULT_REPO: &str = "joaoestevam700/Pluma-Browser";

/// O repositório de atualizações (`dono/nome`). O fluxo de compilação do GitHub põe o do próprio
/// repositório na variável `PLUMA_REPO`, então quem compila no seu repositório já recebe o certo.
pub fn repo() -> &'static str {
    option_env!("PLUMA_REPO")
        .map(str::trim)
        .filter(|r| valid_repo(r))
        .unwrap_or(DEFAULT_REPO)
}

pub fn valid_repo(repo: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    repo.split_once('/')
        .is_some_and(|(owner, name)| ok(owner) && ok(name) && !name.contains('/'))
}

/// Endereço do anúncio da versão mais nova.
pub fn latest_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

/// Tempo mínimo entre uma checagem automática e a próxima (6 horas).
pub const CHECK_EVERY: u64 = 6 * 3600;

/// Já passou o tempo de checar de novo? `last` e `now` em segundos. Relógio errado (checagem
/// "no futuro") conta como vencido.
pub fn due(last: u64, now: u64) -> bool {
    last == 0 || now < last || now - last >= CHECK_EVERY
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `1.2.3`, `v1.2.3`, `1.2` ou `1`. Versões de teste (`1.2.3-beta`) não valem.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        if text.is_empty() || text.len() > 20 {
            return None;
        }
        let mut parts = [0u32; 3];
        let mut count = 0;
        for part in text.split('.') {
            if count == 3 || part.is_empty() || part.len() > 6 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            parts[count] = part.parse().ok()?;
            count += 1;
        }
        Some(Version(parts[0], parts[1], parts[2]))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// `candidate` é uma versão mais nova que `current`?
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (Version::parse(candidate), Version::parse(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Uma versão nova publicada no GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// O texto de novidades escrito na publicação (Markdown).
    pub notes: String,
    /// A página da versão no GitHub.
    pub page: String,
    pub exe_url: String,
    pub exe_size: u64,
    pub hash_url: Option<String>,
}

pub const MAX_EXE: u64 = 300 * 1024 * 1024;
pub const MIN_EXE: u64 = 500 * 1024;
const MAX_NOTES: usize = 20_000;

/// O endereço é um arquivo publicado neste repositório? (Só `github.com/<repo>/releases/download/...`.)
fn download_url_ok(url: &str, repo: &str) -> bool {
    let prefix = format!("https://github.com/{repo}/releases/download/");
    url.len() <= 400
        && url.starts_with(&prefix)
        && !url.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '<' | '>' | '\\'))
}

/// Lê o anúncio da versão mais nova (`/releases/latest`). O erro já vem em português.
pub fn parse_release(body: &str, repo: &str) -> Result<Release, String> {
    let data = jsonread::parse(body).ok_or("Resposta estranha do GitHub.")?;
    if let Some(message) = data.get("message").and_then(Value::as_str) {
        if data.get("tag_name").is_none() {
            return Err(if message.eq_ignore_ascii_case("not found") {
                "O GitHub não achou versões publicadas (o repositório é privado ou ainda não tem nenhuma).".into()
            } else {
                "O GitHub não deixou ver as versões agora. Tente de novo mais tarde.".into()
            });
        }
    }
    if matches!(data.get("draft"), Some(Value::Bool(true))) || matches!(data.get("prerelease"), Some(Value::Bool(true))) {
        return Err("A última publicação ainda é um rascunho ou versão de teste.".into());
    }
    let tag = data
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("A publicação não tem número de versão.")?;
    let version = Version::parse(tag).ok_or("O número da versão publicada não é conhecido.")?;
    let mut exe: Option<(String, u64)> = None;
    let mut hash: Option<String> = None;
    for asset in data.get("assets").and_then(Value::as_array).unwrap_or_default() {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or_default();
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !download_url_ok(url, repo) {
            continue;
        }
        match name {
            "pluma.exe" => {
                let size = match asset.get("size") {
                    Some(Value::Number(n)) if *n >= 0.0 && *n <= MAX_EXE as f64 => *n as u64,
                    _ => continue,
                };
                exe = Some((url.to_string(), size));
            }
            "pluma.exe.sha256" => hash = Some(url.to_string()),
            _ => {}
        }
    }
    let (exe_url, exe_size) = exe.ok_or("A versão nova não tem o arquivo pluma.exe publicado.")?;
    if !(MIN_EXE..=MAX_EXE).contains(&exe_size) {
        return Err("O arquivo da versão nova tem um tamanho estranho.".into());
    }
    let page = data
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with(&format!("https://github.com/{repo}/")) && u.len() <= 300)
        .unwrap_or_default()
        .to_string();
    let notes: String = data
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(MAX_NOTES)
        .collect();
    Ok(Release {
        version: version.to_string(),
        notes,
        page,
        exe_url,
        exe_size,
        hash_url: hash,
    })
}

// ----- SHA-256 -----

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 aos poucos (para conferir um arquivo grande sem carregá-lo todo na memória).
pub struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    filled: usize,
    length: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Sha256::new()
    }
}

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            block: [0; 64],
            filled: 0,
            length: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.filled > 0 {
            let take = (64 - self.filled).min(data.len());
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == 64 {
                let block = self.block;
                Self::compress(&mut self.state, &block);
                self.filled = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.filled = data.len();
        }
    }

    /// A impressão digital em 64 letras e números (hexadecimal minúsculo).
    pub fn finish(mut self) -> String {
        let bits = self.length.wrapping_mul(8);
        let mut tail = vec![0x80u8];
        let used = (self.filled + 1) % 64;
        let zeros = if used <= 56 { 56 - used } else { 120 - used };
        tail.extend(std::iter::repeat_n(0u8, zeros));
        tail.extend_from_slice(&bits.to_be_bytes());
        self.update(&tail);
        self.state.iter().map(|word| format!("{word:08x}")).collect()
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finish()
}

/// A impressão digital escrita num arquivo `.sha256` (`<64 letras e números>  pluma.exe` ou só ela).
pub fn hash_from_text(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?;
    (first.len() == 64 && first.bytes().all(|b| b.is_ascii_hexdigit())).then(|| first.to_ascii_lowercase())
}

// ----- páginas de texto (novidades) -----

/// Um pedaço de Markdown (títulos, listas, **negrito**, parágrafos) como HTML. Tudo é escapado
/// antes: o texto das novidades vem da internet.
pub fn markdown_html(text: &str) -> String {
    fn inline(line: &str) -> String {
        // **negrito** e `código`, sobre o texto já escapado
        let escaped = html(line);
        let mut out = String::new();
        let (mut bold, mut code) = (false, false);
        let mut rest = escaped.as_str();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("**") {
                out.push_str(if bold { "</strong>" } else { "<strong>" });
                bold = !bold;
                rest = after;
            } else if let Some(after) = rest.strip_prefix('`') {
                out.push_str(if code { "</code>" } else { "<code>" });
                code = !code;
                rest = after;
            } else {
                let c = rest.chars().next().unwrap_or(' ');
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        if bold {
            out.push_str("</strong>");
        }
        if code {
            out.push_str("</code>");
        }
        out
    }
    let mut out = String::new();
    let mut in_list = false;
    for raw in text.lines().take(2000) {
        let line = raw.trim_end();
        let bullet = line.trim_start().strip_prefix("- ").or_else(|| line.trim_start().strip_prefix("* "));
        if let Some(item) = bullet {
            if !in_list {
                out.push_str("<ul>");
                in_list = true;
            }
            out.push_str(&format!("<li>{}</li>", inline(item.trim())));
            continue;
        }
        if in_list {
            out.push_str("</ul>");
            in_list = false;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let level = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=4).contains(&level) && trimmed[level..].starts_with(' ') {
            // o título da página já é um <h1>: os do texto descem um nível
            let h = (level + 1).min(5);
            out.push_str(&format!("<h{h}>{}</h{h}>", inline(trimmed[level..].trim())));
        } else {
            out.push_str(&format!("<p>{}</p>", inline(trimmed)));
        }
    }
    if in_list {
        out.push_str("</ul>");
    }
    out
}

const PAGE_STYLE: &str = "body{font:16px/1.55 system-ui,'Segoe UI',sans-serif;max-width:46rem;margin:0 auto;padding:2rem 1.2rem;\
color:#1d1d22;background:#fbfbfd}h1{font-size:1.7rem;margin:.2rem 0 1rem}h2{font-size:1.25rem;margin:2rem 0 .4rem;\
padding-top:1rem;border-top:1px solid #ddd}h3{font-size:1.05rem;margin:1.2rem 0 .3rem}li{margin:.25rem 0}\
code{background:#eee;padding:.05rem .3rem;border-radius:4px}.note{color:#555}\
@media(prefers-color-scheme:dark){body{color:#eaeaf0;background:#17171b}h2{border-color:#333}code{background:#2a2a31}.note{color:#aaa}}";

fn page(title: &str, intro: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><title>{}</title>\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>{PAGE_STYLE}</style></head>\
         <body><h1>{}</h1>{intro}{body}</body></html>",
        html(title),
        html(title)
    )
}

/// A página "Novidades do Pluma": o histórico de mudanças que vai dentro do programa.
pub fn changelog_page() -> String {
    // o título "# Histórico..." do arquivo é trocado pelo da página
    let body = CHANGELOG
        .lines()
        .skip_while(|l| l.trim_start().starts_with("# ") || l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    page(
        &format!("Novidades do Pluma {}", version()),
        &format!("<p class=\"note\">Você está usando a versão <strong>{}</strong>.</p>", html(version())),
        &markdown_html(&body),
    )
}

/// A página com o texto de novidades de uma versão que ainda não foi instalada.
pub fn release_page(release: &Release) -> String {
    let link = if release.page.is_empty() {
        String::new()
    } else {
        format!("<p class=\"note\">Página da versão: {}</p>", html(&release.page))
    };
    let body = if release.notes.trim().is_empty() {
        "<p>Esta versão não trouxe um texto de novidades.</p>".to_string()
    } else {
        markdown_html(&release.notes)
    };
    page(
        &format!("Pluma {} — o que muda", release.version),
        &format!(
            "<p class=\"note\">Você está na versão {}. Esta é a nova versão {}.</p>",
            html(version()),
            html(&release.version)
        ),
        &format!("{body}{link}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_version_and_changelog_are_sane() {
        assert!(Version::parse(version()).is_some(), "VERSION precisa ter o formato 1.2.3: {:?}", version());
        assert!(
            CHANGELOG.contains(&format!("## {}", version())),
            "o CHANGELOG.md precisa ter a seção da versão {}",
            version()
        );
        assert!(changelog_page().contains(version()));
    }

    #[test]
    fn versions_compare_like_numbers_not_like_text() {
        for (a, b, newer) in [
            ("1.2.0", "1.1.9", true),
            ("v1.10.0", "1.9.9", true),
            ("1.2", "1.2.0", false),
            ("2", "1.99.99", true),
            ("0.2.0", "0.2.0", false),
            ("0.1.9", "0.2.0", false),
            ("1.2.3-beta", "1.0.0", false),
            ("abc", "1.0.0", false),
            ("1.0.0", "", false),
            ("1.0.0.1", "1.0.0", false),
            ("", "", false),
        ] {
            assert_eq!(is_newer(a, b), newer, "{a} contra {b}");
        }
        assert_eq!(Version::parse(" v3.4.5 ").map(|v| v.to_string()), Some("3.4.5".into()));
        assert!(Version::parse("1..2").is_none() && Version::parse("-1.0").is_none());
        assert!(Version::parse("99999999.0.0").is_none());
    }

    #[test]
    fn repo_names_are_checked() {
        for ok in ["joaoestevam700/Pluma-Browser", "a/b", "a-b_c.d/e.f"] {
            assert!(valid_repo(ok), "{ok}");
        }
        for bad in ["", "a", "a/", "/b", "a/b/c", "a b/c", "../x", "a/..", "a/b?x=1", "a\\b/c", "a/b#c"] {
            assert!(!valid_repo(bad), "{bad}");
        }
        assert!(valid_repo(repo()));
        assert_eq!(latest_url("a/b"), "https://api.github.com/repos/a/b/releases/latest");
    }

    #[test]
    fn automatic_checks_wait_six_hours() {
        assert!(due(0, 100));
        assert!(!due(1000, 1000 + CHECK_EVERY - 1));
        assert!(due(1000, 1000 + CHECK_EVERY));
        assert!(due(5000, 100), "relógio voltou no tempo");
    }

    fn release_json(extra_assets: &str, tag: &str) -> String {
        format!(
            r###"{{"tag_name":"{tag}","name":"Pluma","draft":false,"prerelease":false,
              "html_url":"https://github.com/dono/repo/releases/tag/{tag}",
              "body":"## Novo\n- **Botão** de vídeo\n- Menos anúncios",
              "assets":[
                {{"name":"pluma.exe","size":9000000,"browser_download_url":"https://github.com/dono/repo/releases/download/{tag}/pluma.exe"}},
                {{"name":"pluma.exe.sha256","size":90,"browser_download_url":"https://github.com/dono/repo/releases/download/{tag}/pluma.exe.sha256"}}
                {extra_assets}]}}"###
        )
    }

    #[test]
    fn a_release_is_read_and_its_files_are_checked() {
        let release = parse_release(&release_json("", "v1.4.0"), "dono/repo").unwrap();
        assert_eq!(release.version, "1.4.0");
        assert_eq!(release.exe_size, 9_000_000);
        assert!(release.exe_url.ends_with("/v1.4.0/pluma.exe"));
        assert!(release.hash_url.as_deref().is_some_and(|u| u.ends_with("pluma.exe.sha256")));
        assert!(release.notes.contains("**Botão**") && release.page.ends_with("/tag/v1.4.0"));
        // outros arquivos são ignorados
        assert!(parse_release(&release_json(r#",{"name":"outro.zip","size":1,"browser_download_url":"https://github.com/dono/repo/releases/download/v1/outro.zip"}"#, "v1.4.0"), "dono/repo").is_ok());
    }

    #[test]
    fn releases_that_cannot_be_trusted_are_refused_with_a_reason() {
        let good = release_json("", "v1.4.0");
        // arquivos de outro lugar
        assert!(parse_release(&good, "outro/repo").unwrap_err().contains("pluma.exe"));
        let elsewhere = good.replace("https://github.com/dono/repo/releases/download", "https://evil.example/dono/repo/releases/download");
        assert!(parse_release(&elsewhere, "dono/repo").is_err());
        // tamanho absurdo
        assert!(parse_release(&good.replace("9000000", "100"), "dono/repo").unwrap_err().contains("tamanho"));
        assert!(parse_release(&good.replace("9000000", "999999999999"), "dono/repo").is_err());
        // rascunho, teste, versão que não é número
        assert!(parse_release(&good.replace("\"draft\":false", "\"draft\":true"), "dono/repo").is_err());
        assert!(parse_release(&good.replace("\"prerelease\":false", "\"prerelease\":true"), "dono/repo").is_err());
        assert!(parse_release(&good.replace("v1.4.0\",\"name", "nightly\",\"name"), "dono/repo").is_err());
        // respostas do GitHub: repositório privado ou limite de uso
        let not_found = parse_release(r#"{"message":"Not Found","documentation_url":"x"}"#, "dono/repo").unwrap_err();
        assert!(not_found.contains("privado"), "{not_found}");
        assert!(parse_release(r#"{"message":"API rate limit exceeded"}"#, "dono/repo").unwrap_err().contains("mais tarde"));
        assert!(parse_release("não é json", "dono/repo").is_err());
        assert!(parse_release("[]", "dono/repo").is_err());
    }

    #[test]
    fn sha256_matches_the_published_test_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(sha256_hex(&million), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        // em pedaços de qualquer tamanho dá o mesmo resultado
        for cut in [1usize, 3, 55, 56, 57, 63, 64, 65, 1000] {
            let mut hasher = Sha256::new();
            for chunk in million[..100_000].chunks(cut) {
                hasher.update(chunk);
            }
            assert_eq!(hasher.finish(), sha256_hex(&million[..100_000]), "pedaços de {cut}");
        }
        // tamanhos em volta do fim do bloco (padding)
        for len in [54usize, 55, 56, 57, 63, 64, 65, 119, 120, 121] {
            let data = vec![0x61u8; len];
            let mut slow = Sha256::new();
            for byte in &data {
                slow.update(std::slice::from_ref(byte));
            }
            assert_eq!(slow.finish(), sha256_hex(&data), "{len}");
        }
    }

    #[test]
    fn hash_files_are_read_in_both_common_formats() {
        let h = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(hash_from_text(&format!("{h}  pluma.exe\n")).as_deref(), Some(h));
        assert_eq!(hash_from_text(&h.to_uppercase()).as_deref(), Some(h));
        assert_eq!(hash_from_text(&format!("SHA256 ({h})")), None);
        assert_eq!(hash_from_text("123"), None);
        assert_eq!(hash_from_text(""), None);
        assert_eq!(hash_from_text(&format!("{}z", &h[..63])), None);
    }

    #[test]
    fn markdown_is_escaped_and_simple() {
        let out = markdown_html("# Título\n\n## 1.0 — hoje\n- **negrito** e `código`\n- <img src=x onerror=alert(1)>\n\nTexto & mais\n### Sub\n* outro");
        assert!(out.contains("<h2>Título</h2>") && out.contains("<h3>1.0 — hoje</h3>") && out.contains("<h4>Sub</h4>"));
        assert!(out.contains("<li><strong>negrito</strong> e <code>código</code></li>"));
        assert!(out.contains("&lt;img src=x onerror=alert(1)&gt;") && !out.contains("<img"));
        assert!(out.contains("<p>Texto &amp; mais</p>") && out.contains("<li>outro</li>"));
        assert_eq!(out.matches("<ul>").count(), out.matches("</ul>").count());
        // marcas sem fechar não deixam a página torta
        assert!(markdown_html("**aberto").ends_with("</strong></p>"));
        assert!(markdown_html("`aberto").ends_with("</code></p>"));
    }

    #[test]
    fn pages_never_trust_the_text_they_show() {
        let release = Release {
            version: "9.9.9".into(),
            notes: "<script>alert(1)</script>\n- ok".into(),
            page: "https://github.com/dono/repo/releases/tag/v9.9.9".into(),
            exe_url: String::new(),
            exe_size: 0,
            hash_url: None,
        };
        let page = release_page(&release);
        assert!(!page.contains("<script>alert") && page.contains("&lt;script&gt;"));
        assert!(page.contains("9.9.9") && page.contains("<li>ok</li>"));
        assert!(release_page(&Release { notes: String::new(), ..release }).contains("não trouxe"));
    }
}
