//! Extensões do Chrome (descompactadas), guardadas em `<dados>/extensoes/<pasta>`.
//!
//! O WebView2 sabe carregar extensões, mas não tem barra nem janelinhas para elas: só valem
//! as que agem dentro das páginas (scripts de conteúdo, temas escuros, utilitários de site).
//! Este módulo cuida do que é só arquivo: ler o `manifest.json`, copiar a pasta para dentro
//! dos dados do Pluma (o WebView2 não guarda cópia: se a pasta original mudar ou sumir, a
//! extensão some), tirar o pacote `.crx` da loja do Chrome e dar nomes seguros às pastas.
//! Tudo o que vem de fora (manifesto, nomes de arquivo, números) é tratado como hostil.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::jsonread::{self, Value};

/// Pasta (dentro dos dados do Pluma) onde ficam as extensões instaladas.
pub const FOLDER: &str = "extensoes";
/// Pasta de trabalho onde os pacotes baixados são abertos antes de entrarem em `FOLDER`.
pub const STAGING: &str = "extensoes-novas";
/// Limites da cópia de uma extensão: uma pasta enorme ou cheia de arquivos não é extensão.
pub const MAX_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 16;
/// Quantas extensões o Pluma lista.
pub const MAX_EXTENSIONS: usize = 100;
const MAX_MANIFEST: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// Nome da pasta dentro de `FOLDER`.
    pub dir: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    /// Página de opções (caminho relativo dentro da extensão), ou vazio.
    pub options: String,
    /// Janelinha do botão da extensão (caminho relativo), ou vazio.
    pub popup: String,
    /// A extensão pede acesso a todos os sites.
    pub all_sites: bool,
}

// ----- nomes -----

const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Nome de pasta que o Pluma aceita: letras, números, `.`, `-` e `_`, sem começar por
/// símbolo (o WebView2 recusa pastas que começam com `_`) e sem nomes reservados do Windows.
pub fn valid_dir_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !RESERVED.contains(&name.split('.').next().unwrap_or("").to_ascii_lowercase().as_str())
}

/// Um nome de pasta bom a partir de um texto qualquer (o nome da extensão, por exemplo).
fn dir_name_from(text: &str) -> String {
    let mut name = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c.to_ascii_lowercase());
        } else if !name.ends_with('-') && !name.is_empty() {
            name.push('-');
        }
        if name.len() >= 40 {
            break;
        }
    }
    let name = name.trim_matches('-').to_string();
    if valid_dir_name(&name) {
        name
    } else {
        "extensao".to_string()
    }
}

fn free_name(root: &Path, wanted: &str) -> String {
    let taken = |n: &str| root.join(FOLDER).join(n).exists();
    if !taken(wanted) {
        return wanted.to_string();
    }
    (2..1000)
        .map(|i| format!("{wanted}-{i}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| format!("{wanted}-x"))
}

// ----- loja do Chrome -----

/// O número de 32 letras (de `a` a `p`) que identifica uma extensão na loja do Chrome.
fn is_store_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Aceita o próprio número ou o link da página da extensão na loja do Chrome.
pub fn store_id(input: &str) -> Option<String> {
    let input = input.trim();
    if is_store_id(input) {
        return Some(input.to_string());
    }
    let (scheme, rest) = input.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let (host, path) = rest.split_once('/')?;
    if !["chromewebstore.google.com", "chrome.google.com"].contains(&host.to_ascii_lowercase().as_str()) {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    path.split('/').find(|s| is_store_id(s)).map(str::to_string)
}

/// Endereço de onde a loja entrega o pacote `.crx` da extensão.
pub fn crx_url(id: &str) -> Option<String> {
    is_store_id(id).then(|| {
        format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=2147483647&acceptformat=crx3&x=id%3D{id}%26uc"
        )
    })
}

/// O `.zip` de dentro de um pacote `.crx` (versões 2 e 3). Um `.zip` comum também serve.
pub fn crx_payload(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(bytes);
    }
    if !bytes.starts_with(b"Cr24") {
        return None;
    }
    let number = |at: usize| -> Option<usize> {
        let raw = bytes.get(at..at + 4)?;
        usize::try_from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])).ok()
    };
    let start = match number(4)? {
        // versão 3: tamanho do cabeçalho, depois o cabeçalho
        3 => 12usize.checked_add(number(8)?)?,
        // versão 2: tamanho da chave e da assinatura, depois as duas
        2 => 16usize.checked_add(number(8)?)?.checked_add(number(12)?)?,
        _ => return None,
    };
    let zip = bytes.get(start..)?;
    zip.starts_with(b"PK\x03\x04").then_some(zip)
}

// ----- manifesto -----

fn messages_text(folder: &Path, locale: &str) -> Option<Value> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if locale.is_empty() || locale.len() > 16 || !locale.chars().all(plain) {
        return None;
    }
    let path = folder.join("_locales").join(locale).join("messages.json");
    read_small(&path).and_then(|text| jsonread::parse(&text))
}

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// `__MSG_nome__` vira o texto do idioma padrão da extensão, se houver.
fn localized(text: &str, messages: Option<&Value>) -> String {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else {
        return text.to_string();
    };
    let found = match messages {
        Some(Value::Object(items)) => items
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v.get("message"))
            .and_then(Value::as_str),
        _ => None,
    };
    found.unwrap_or("").to_string()
}

/// Caminho relativo e seguro dentro da extensão (para abrir a página de opções ou a janelinha).
pub fn safe_page(path: &str) -> String {
    let path = path.trim().trim_start_matches('/');
    let ok = !path.is_empty()
        && path.len() <= 200
        && !path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'));
    if ok {
        path.to_string()
    } else {
        String::new()
    }
}

fn wide_access(pattern: &str) -> bool {
    matches!(pattern, "<all_urls>" | "*://*/*" | "http://*/*" | "https://*/*")
}

fn strings<'a>(value: Option<&'a Value>) -> impl Iterator<Item = &'a str> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

/// Lê o `manifest.json` de uma pasta. `None` se não for uma extensão que o Pluma reconhece.
pub fn read_info(dir: &str, folder: &Path) -> Option<Info> {
    let manifest = jsonread::parse(&read_small(&folder.join("manifest.json"))?)?;
    let Value::Object(_) = manifest else {
        return None;
    };
    let version_of_format = match manifest.get("manifest_version") {
        Some(Value::Number(n)) if *n == 2.0 || *n == 3.0 => *n as u32,
        _ => return None,
    };
    let raw_name = manifest.get("name")?.as_str()?;
    let messages = manifest
        .get("default_locale")
        .and_then(Value::as_str)
        .and_then(|locale| messages_text(folder, locale));
    let mut name = localized(raw_name, messages.as_ref()).trim().to_string();
    if name.is_empty() {
        name = dir.to_string();
    }
    let description = manifest
        .get("description")
        .and_then(Value::as_str)
        .map(|d| localized(d, messages.as_ref()))
        .unwrap_or_default();
    let page = |value: Option<&Value>| safe_page(value.and_then(Value::as_str).unwrap_or(""));
    let options = [
        page(manifest.get("options_ui").and_then(|o| o.get("page"))),
        page(manifest.get("options_page")),
    ]
    .into_iter()
    .find(|p| !p.is_empty())
    .unwrap_or_default();
    let popup = ["action", "browser_action", "page_action"]
        .iter()
        .map(|key| page(manifest.get(key).and_then(|a| a.get("default_popup"))))
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    let scripts = manifest
        .get("content_scripts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|s| strings(s.get("matches")));
    let all_sites = strings(manifest.get("permissions"))
        .chain(strings(manifest.get("host_permissions")))
        .chain(scripts)
        .any(wide_access);
    Some(Info {
        dir: dir.to_string(),
        name: name.chars().take(80).collect(),
        version: manifest
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(32)
            .collect(),
        description: description.chars().take(200).collect(),
        manifest_version: version_of_format,
        options,
        popup,
        all_sites,
    })
}

// ----- pasta de extensões -----

pub fn folder(root: &Path) -> PathBuf {
    root.join(FOLDER)
}

/// As extensões instaladas, em ordem alfabética. Pastas sem manifesto válido não entram.
pub fn scan(root: &Path) -> Vec<Info> {
    let Ok(entries) = fs::read_dir(folder(root)) else {
        return Vec::new();
    };
    let mut list: Vec<Info> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let dir = e.file_name().into_string().ok()?;
            valid_dir_name(&dir).then(|| read_info(&dir, &e.path()))?
        })
        .collect();
    list.sort_by_key(|i| (i.name.to_lowercase(), i.dir.clone()));
    list.truncate(MAX_EXTENSIONS);
    list
}

struct Budget {
    bytes: u64,
    files: usize,
}

fn copy_tree(from: &Path, to: &Path, depth: usize, budget: &mut Budget) -> io::Result<()> {
    let too_big = || io::Error::new(io::ErrorKind::InvalidData, "grande demais");
    if depth > MAX_DEPTH {
        return Err(too_big());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        // atalhos e links ficam de fora: não se segue nada que aponte para outro lugar
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, depth + 1, budget)?;
        } else if kind.is_file() {
            budget.files += 1;
            budget.bytes += entry.metadata()?.len();
            if budget.files > MAX_FILES || budget.bytes > MAX_BYTES {
                return Err(too_big());
            }
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copia a extensão de `source` (a pasta onde está o `manifest.json`) para dentro dos dados.
/// `keep`: nome fixo da pasta (o número da loja); se já existir, a antiga é trocada (é uma
/// atualização). Sem `keep`, o nome vem do nome da extensão e nunca sobrescreve outra.
pub fn install_dir(root: &Path, source: &Path, keep: Option<&str>) -> Result<String, String> {
    let info = read_info("", source).ok_or("Não achei uma extensão válida nessa pasta (falta o manifest.json).")?;
    let name = match keep {
        Some(k) if valid_dir_name(k) => k.to_string(),
        _ => free_name(root, &dir_name_from(&info.name)),
    };
    let target = folder(root).join(&name);
    let working = folder(root).join(format!("{name}-novo"));
    let fail = |working: &Path| {
        let _ = fs::remove_dir_all(working);
        "Não consegui copiar a extensão (pasta grande demais ou sem permissão).".to_string()
    };
    let _ = fs::remove_dir_all(&working);
    let mut budget = Budget { bytes: 0, files: 0 };
    if copy_tree(source, &working, 0, &mut budget).is_err() {
        return Err(fail(&working));
    }
    if target.exists() && fs::remove_dir_all(&target).is_err() {
        return Err(fail(&working));
    }
    if fs::rename(&working, &target).is_err() {
        return Err(fail(&working));
    }
    Ok(name)
}

/// Apaga a pasta de uma extensão instalada.
pub fn remove(root: &Path, dir: &str) -> bool {
    valid_dir_name(dir) && fs::remove_dir_all(folder(root).join(dir)).is_ok()
}

/// Onde está o `manifest.json` de um pacote aberto: na própria pasta ou numa subpasta (os
/// zips do GitHub trazem tudo dentro de uma pasta com o nome do projeto).
pub fn find_root(dir: &Path) -> Option<PathBuf> {
    fn search(dir: &Path, depth: usize) -> Option<PathBuf> {
        if dir.join("manifest.json").is_file() {
            return Some(dir.to_path_buf());
        }
        if depth == 0 {
            return None;
        }
        let mut subdirs: Vec<PathBuf> = fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| e.file_name() != "__MACOSX")
            .map(|e| e.path())
            .collect();
        subdirs.sort();
        subdirs.into_iter().find_map(|d| search(&d, depth - 1))
    }
    search(dir, 2)
}

/// Endereço de uma página de dentro da extensão, para abrir numa aba. O número da extensão
/// vem do WebView2 e o caminho do manifesto: os dois são conferidos aqui.
pub fn page_url(id: &str, page: &str) -> Option<String> {
    let page = safe_page(page);
    (is_store_id(id) && !page.is_empty()).then(|| format!("chrome-extension://{id}/{page}"))
}

/// `true` se o endereço é uma página de extensão que o Pluma aceitaria abrir.
pub fn is_page_url(url: &str) -> bool {
    url.strip_prefix("chrome-extension://")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(id, page)| is_store_id(id) && !page.is_empty() && safe_page(page) == page)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pluma-ext-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make(dir: &Path, manifest: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("manifest.json"), manifest).unwrap();
        fs::write(dir.join("content.js"), "console.log(1)").unwrap();
    }

    const BASIC: &str = r#"{"manifest_version":3,"name":"Tema escuro","version":"1.2.3",
        "description":"Escurece os sites","content_scripts":[{"matches":["https://*/*"],"js":["content.js"]}],
        "options_page":"options.html","action":{"default_popup":"popup/index.html"}}"#;

    #[test]
    fn folder_names_are_safe() {
        for ok in ["abc", "dark-reader", "a.b_c", "ext1", "Tema"] {
            assert!(valid_dir_name(ok), "{ok}");
        }
        for bad in [
            "", "_locales", ".oculta", "-x", "a b", "a/b", "a\\b", "..", "a:b", "con", "NUL", "com1.txt",
            "termina.", "ação",
        ] {
            assert!(!valid_dir_name(bad), "{bad:?}");
        }
        assert!(!valid_dir_name(&"a".repeat(65)));
        assert_eq!(dir_name_from("Dark Reader!!"), "dark-reader");
        assert_eq!(dir_name_from("日本語"), "extensao");
        assert_eq!(dir_name_from("CON"), "extensao");
        assert!(valid_dir_name(&dir_name_from(&"x".repeat(300))));
    }

    #[test]
    fn store_ids_and_links() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(store_id(&format!("  {id}\n")).as_deref(), Some(id));
        for link in [
            format!("https://chromewebstore.google.com/detail/dark-reader/{id}"),
            format!("https://chromewebstore.google.com/detail/dark-reader/{id}?hl=pt-BR&authuser=0"),
            format!("https://chrome.google.com/webstore/detail/dark-reader/{id}"),
            format!("https://CHROMEWEBSTORE.google.com/detail/x/{id}#reviews"),
        ] {
            assert_eq!(store_id(&link).as_deref(), Some(id), "{link}");
        }
        for bad in [
            "".to_string(),
            "dark reader".to_string(),
            id[..31].to_string(),
            format!("{id}a"),
            id.to_uppercase(),
            "qrstuvwxyzqrstuvwxyzqrstuvwxyzqr".to_string(),
            format!("http://chromewebstore.google.com/detail/x/{id}"),
            format!("https://evil.example/detail/x/{id}"),
            format!("https://chromewebstore.google.com.evil.example/detail/x/{id}"),
            "https://chromewebstore.google.com/detail/sem-numero".to_string(),
            format!("javascript:alert('{id}')"),
        ] {
            assert_eq!(store_id(&bad), None, "{bad}");
        }
        let url = crx_url(id).unwrap();
        assert!(url.starts_with("https://clients2.google.com/service/update2/crx?"));
        assert!(url.contains(&format!("x=id%3D{id}%26uc")) && url.contains("acceptformat=crx3"));
        assert_eq!(crx_url("curto"), None);
        assert_eq!(crx_url(&format!("{id}&x=1")), None);
    }

    #[test]
    fn crx_files_lose_their_headers() {
        let zip = b"PK\x03\x04resto-do-zip";
        assert_eq!(crx_payload(zip), Some(&zip[..]), "um zip comum serve");
        // versão 3: Cr24, 3, tamanho do cabeçalho (5), cabeçalho, zip
        let mut v3 = b"Cr24".to_vec();
        v3.extend_from_slice(&3u32.to_le_bytes());
        v3.extend_from_slice(&5u32.to_le_bytes());
        v3.extend_from_slice(b"HHHHH");
        v3.extend_from_slice(zip);
        assert_eq!(crx_payload(&v3), Some(&zip[..]));
        // versão 2: Cr24, 2, tamanho da chave (3), da assinatura (2), chave, assinatura, zip
        let mut v2 = b"Cr24".to_vec();
        v2.extend_from_slice(&2u32.to_le_bytes());
        v2.extend_from_slice(&3u32.to_le_bytes());
        v2.extend_from_slice(&2u32.to_le_bytes());
        v2.extend_from_slice(b"KKKSS");
        v2.extend_from_slice(zip);
        assert_eq!(crx_payload(&v2), Some(&zip[..]));
        // lixo, cabeçalhos que mentem e arquivos cortados não passam
        let mut liar = b"Cr24".to_vec();
        liar.extend_from_slice(&3u32.to_le_bytes());
        liar.extend_from_slice(&u32::MAX.to_le_bytes());
        liar.extend_from_slice(zip);
        let mut no_zip = v3.clone();
        no_zip.truncate(14);
        for bad in [&b""[..], b"Cr24", b"Cr24\x03\x00\x00\x00", b"MZ\x90\x00", &liar[..], &no_zip[..]] {
            assert_eq!(crx_payload(bad), None, "{bad:?}");
        }
        // cabeçalho certo, mas o que vem depois não é um zip
        let mut not_zip = b"Cr24".to_vec();
        not_zip.extend_from_slice(&3u32.to_le_bytes());
        not_zip.extend_from_slice(&0u32.to_le_bytes());
        not_zip.extend_from_slice(b"MZ\x90\x00programa");
        assert_eq!(crx_payload(&not_zip), None);
        let mut v9 = v3.clone();
        v9[4] = 9;
        assert_eq!(crx_payload(&v9), None, "versão desconhecida");
    }

    #[test]
    fn manifest_is_read_with_translated_names() {
        let root = temp("manifest");
        let dir = root.join("a");
        make(&dir, BASIC);
        let info = read_info("a", &dir).unwrap();
        assert_eq!(info.name, "Tema escuro");
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.manifest_version, 3);
        assert_eq!(info.options, "options.html");
        assert_eq!(info.popup, "popup/index.html");
        assert!(info.all_sites);
        // nomes traduzidos: __MSG_x__ vem de _locales/<idioma padrão>/messages.json
        let b = root.join("b");
        make(
            &b,
            r#"{"manifest_version":2,"name":"__MSG_extName__","version":"2","default_locale":"pt_BR",
               "description":"__MSG_desc__","permissions":["storage","https://exemplo.com/*"],
               "options_ui":{"page":"opcoes.html"},"browser_action":{"default_popup":"p.html"}}"#,
        );
        fs::create_dir_all(b.join("_locales/pt_BR")).unwrap();
        fs::write(
            b.join("_locales/pt_BR/messages.json"),
            r#"{"EXTNAME":{"message":"Bloco de notas"},"desc":{"message":"Anota"}}"#,
        )
        .unwrap();
        let info = read_info("b", &b).unwrap();
        assert_eq!((info.name.as_str(), info.description.as_str()), ("Bloco de notas", "Anota"));
        assert_eq!((info.options.as_str(), info.popup.as_str()), ("opcoes.html", "p.html"));
        assert!(!info.all_sites, "um site só não é acesso a tudo");
        assert_eq!(info.manifest_version, 2);
        // sem tradução, usa o nome da pasta em vez de mostrar __MSG_
        fs::remove_dir_all(b.join("_locales")).unwrap();
        assert_eq!(read_info("b", &b).unwrap().name, "b");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_or_hostile_manifests_are_refused() {
        let root = temp("hostil");
        for (i, manifest) in [
            "",
            "não é json",
            "[]",
            r#"{"name":"x","version":"1"}"#,
            r#"{"manifest_version":1,"name":"x","version":"1"}"#,
            r#"{"manifest_version":3,"version":"1"}"#,
            r#"{"manifest_version":3,"name":5,"version":"1"}"#,
        ]
        .iter()
        .enumerate()
        {
            let dir = root.join(format!("m{i}"));
            make(&dir, manifest);
            assert_eq!(read_info("m", &dir), None, "{manifest:?}");
        }
        // páginas com caminhos perigosos não viram link
        for bad in ["../x.html", "/../x.html", "a//b.html", "https://evil.example/x", "a\\b.html", "x y.html", "a/./b", ""] {
            assert_eq!(safe_page(bad), "", "{bad:?}");
        }
        assert_eq!(safe_page("/opcoes/index.html"), "opcoes/index.html");
        let dir = root.join("p");
        make(
            &dir,
            r#"{"manifest_version":3,"name":"x","version":"1","options_page":"../../etc/passwd","action":{"default_popup":"javascript:alert(1)"}}"#,
        );
        let info = read_info("p", &dir).unwrap();
        assert_eq!((info.options.as_str(), info.popup.as_str()), ("", ""));
        // arquivo de manifesto gigante é ignorado sem ser lido
        let big = root.join("big");
        fs::create_dir_all(&big).unwrap();
        fs::write(big.join("manifest.json"), vec![b' '; MAX_MANIFEST as usize + 1]).unwrap();
        assert_eq!(read_info("big", &big), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn install_copies_the_folder_and_never_overwrites_by_accident() {
        let root = temp("instalar");
        let source = root.join("origem");
        make(&source, BASIC);
        fs::create_dir_all(source.join("img")).unwrap();
        fs::write(source.join("img/icone.png"), "png").unwrap();
        fs::create_dir_all(source.join("_locales/pt_BR")).unwrap();
        fs::write(source.join("_locales/pt_BR/messages.json"), "{}").unwrap();
        let first = install_dir(&root, &source, None).unwrap();
        assert_eq!(first, "tema-escuro");
        assert!(folder(&root).join("tema-escuro/img/icone.png").is_file());
        assert!(folder(&root).join("tema-escuro/_locales/pt_BR/messages.json").is_file(), "pastas _locales vêm junto");
        // a cópia não depende mais da pasta de origem
        fs::remove_dir_all(&source).unwrap();
        assert_eq!(scan(&root).len(), 1);
        // outra com o mesmo nome ganha outro nome; com nome fixo (loja) atualiza no lugar
        make(&source, BASIC);
        assert_eq!(install_dir(&root, &source, None).unwrap(), "tema-escuro-2");
        let updated = BASIC.replace("1.2.3", "9.9.9");
        make(&source, &updated);
        assert_eq!(install_dir(&root, &source, Some("tema-escuro")).unwrap(), "tema-escuro");
        let list = scan(&root);
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|i| i.dir == "tema-escuro" && i.version == "9.9.9"));
        assert!(!folder(&root).join("tema-escuro-novo").exists(), "nada sobra da cópia de trabalho");
        // nome fixo inválido é ignorado em favor do nome da extensão
        assert_eq!(install_dir(&root, &source, Some("../fora")).unwrap(), "tema-escuro-3");
        assert!(!root.join("fora").exists());
        // sem manifesto, nada é instalado
        let empty = root.join("vazia");
        fs::create_dir_all(&empty).unwrap();
        assert!(install_dir(&root, &empty, None).is_err());
        assert_eq!(scan(&root).len(), 3);
        // remover apaga só a pasta pedida
        assert!(!remove(&root, "../origem"));
        assert!(remove(&root, "tema-escuro-2"));
        assert_eq!(scan(&root).len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn copies_have_limits_and_skip_links() {
        let root = temp("limites");
        let source = root.join("origem");
        make(&source, BASIC);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", source.join("atalho")).unwrap();
            std::os::unix::fs::symlink("/etc/hostname", source.join("arquivo")).unwrap();
        }
        install_dir(&root, &source, None).unwrap();
        let copy = folder(&root).join("tema-escuro");
        assert!(!copy.join("atalho").exists() && !copy.join("arquivo").exists(), "links não são seguidos");
        // pasta muito funda
        let deep = root.join("funda");
        make(&deep, BASIC);
        let mut at = deep.clone();
        for i in 0..MAX_DEPTH + 3 {
            at = at.join(format!("d{i}"));
        }
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join("x"), "x").unwrap();
        assert!(install_dir(&root, &deep, Some("funda")).is_err());
        assert!(!folder(&root).join("funda").exists() && !folder(&root).join("funda-novo").exists());
        // arquivos demais
        let many = root.join("muitos");
        make(&many, BASIC);
        for i in 0..MAX_FILES + 1 {
            fs::write(many.join(format!("f{i}")), "").unwrap();
        }
        assert!(install_dir(&root, &many, Some("muitos")).is_err());
        assert!(!folder(&root).join("muitos-novo").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn packages_are_found_inside_one_level_of_folders() {
        let root = temp("pacote");
        let a = root.join("a");
        make(&a, BASIC);
        assert_eq!(find_root(&a), Some(a.clone()));
        let b = root.join("b/projeto-main/src");
        make(&b, BASIC);
        assert_eq!(find_root(&root.join("b")), Some(b));
        let c = root.join("c");
        fs::create_dir_all(c.join("__MACOSX/x")).unwrap();
        fs::write(c.join("__MACOSX/x/manifest.json"), "{}").unwrap();
        assert_eq!(find_root(&c), None);
        let d = root.join("d/1/2/3");
        make(&d, BASIC);
        assert_eq!(find_root(&root.join("d")), None, "fundo demais");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extension_pages_only_open_with_a_real_id_and_safe_path() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(
            page_url(id, "ui/options.html").as_deref(),
            Some(format!("chrome-extension://{id}/ui/options.html").as_str())
        );
        assert_eq!(page_url("curto", "a.html"), None);
        assert_eq!(page_url(id, "../a.html"), None);
        assert_eq!(page_url(id, ""), None);
        assert!(is_page_url(&format!("chrome-extension://{id}/a/b.html")));
        for bad in [
            format!("chrome-extension://{id}/"),
            format!("chrome-extension://{id}/../x"),
            "chrome-extension://curto/a.html".to_string(),
            format!("https://{id}/a.html"),
            format!("chrome-extension://{id}"),
            format!("chrome-extension://{id}/a?x=1"),
        ] {
            assert!(!is_page_url(&bad), "{bad}");
        }
    }

    #[test]
    fn scan_ignores_bad_folders_and_sorts_by_name() {
        let root = temp("lista");
        make(&folder(&root).join("zeta"), &BASIC.replace("Tema escuro", "Zeta"));
        make(&folder(&root).join("alfa"), &BASIC.replace("Tema escuro", "alfa"));
        make(&folder(&root).join("_locales"), BASIC);
        make(&folder(&root).join("nome com espaço"), BASIC);
        fs::create_dir_all(folder(&root).join("sem-manifesto")).unwrap();
        fs::write(folder(&root).join("solto.txt"), "x").unwrap();
        let names: Vec<String> = scan(&root).into_iter().map(|i| i.name).collect();
        assert_eq!(names, vec!["alfa".to_string(), "Zeta".to_string()]);
        assert!(scan(&root.join("nao-existe")).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
