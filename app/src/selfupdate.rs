//! Atualização do próprio Pluma (a parte que mexe com rede e arquivos).
//!
//! O núcleo (`pluma_core::update`) sabe ler o anúncio do GitHub, comparar versões e conferir a
//! impressão digital. Aqui ficam as ações:
//!
//! 1. **procurar**: pede ao GitHub o anúncio da versão mais nova (`curl.exe` que já vem no Windows);
//! 2. **baixar**: grava o `pluma.exe` novo ao lado do programa, com outro nome, e só o deixa
//!    "pronto" depois de conferir tamanho, aparência de programa do Windows e SHA-256;
//! 3. **trocar**: o Windows deixa *renomear* um programa que está rodando (mas não apagá-lo), então
//!    o atual vira `pluma.exe.antigo` e o novo entra no lugar. Se algo falhar no meio, o atual volta.
//!
//! Nada aqui é executado antes de conferido, e o programa em uso nunca fica sem arquivo.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use pluma_core::update::{self, Release, Sha256, Version};

/// Argumento que o Pluma dá à cópia nova ao reiniciar depois de atualizar: ela espera a antiga
/// terminar de fechar antes de assumir a janela única.
pub const AFTER_UPDATE: &str = "--atualizado";

/// Onde o programa estava quando começou. Depois de trocar o arquivo, o Windows passa a chamar o
/// programa em uso pelo nome novo (`.antigo`), então o caminho é guardado logo no começo.
static EXE: OnceLock<PathBuf> = OnceLock::new();

pub fn init() {
    if let Ok(path) = std::env::current_exe() {
        let _ = EXE.set(path);
    }
}

pub fn exe() -> Option<&'static Path> {
    EXE.get().map(PathBuf::as_path)
}

/// Arquivo irmão do programa: `pluma.exe` + `novo` = `pluma.exe.novo`.
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe
        .file_name()
        .map_or_else(|| OsString::from("pluma.exe"), OsString::from);
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

const HEADER: usize = 4096;
const API_LIMIT: usize = 2_000_000;
const HASH_LIMIT: usize = 4096;

fn curl_command(curl: &Path) -> Command {
    let mut command = Command::new(curl);
    command
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--retry",
            "2",
        ])
        .arg("--header")
        .arg(format!("User-Agent: Pluma/{}", update::version()))
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    // CREATE_NO_WINDOW: nenhuma janela preta aparece
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
}

/// Baixa um texto pequeno. `api`: pedido à API do GitHub (que responde JSON mesmo no erro, e a
/// mensagem de erro é o que dá para mostrar).
fn curl_text(curl: &Path, url: &str, limit: usize, api: bool) -> Result<String, String> {
    let mut command = curl_command(curl);
    command
        .args(["--max-time", "30", "--max-filesize"])
        .arg(limit.to_string());
    if api {
        command.args([
            "--header",
            "Accept: application/vnd.github+json",
            "--header",
            "X-GitHub-Api-Version: 2022-11-28",
        ]);
    } else {
        command.arg("--fail");
    }
    let output = command
        .arg(url)
        .stdout(Stdio::piped())
        .output()
        .map_err(|_| "Não consegui usar o curl do Windows.".to_string())?;
    if !output.status.success() {
        return Err("Sem conexão com o GitHub (ou ele não respondeu).".into());
    }
    if output.stdout.len() > limit {
        return Err("A resposta do GitHub veio grande demais.".into());
    }
    String::from_utf8(output.stdout).map_err(|_| "Resposta estranha do GitHub.".to_string())
}

/// Procura a versão mais nova publicada. Quem decide se ela é mais nova que a atual é o núcleo.
pub fn check(curl: Option<&Path>, repo: &str) -> Result<Release, String> {
    let curl = curl.ok_or("Não achei o curl do Windows.")?;
    let body = curl_text(curl, &update::latest_url(repo), API_LIMIT, true)?;
    update::parse_release(&body, repo)
}

/// Parece um programa do Windows? ("MZ" no começo e "PE" onde o cabeçalho manda.)
fn looks_like_exe(head: &[u8]) -> bool {
    if head.len() < 0x40 || &head[..2] != b"MZ" {
        return false;
    }
    let offset = u32::from_le_bytes([head[0x3c], head[0x3d], head[0x3e], head[0x3f]]) as usize;
    offset >= 0x40 && offset.checked_add(4).is_some_and(|end| end <= head.len()) && &head[offset..offset + 4] == b"PE\0\0"
}

/// Confere o arquivo baixado: tamanho igual ao anunciado, cara de programa e, se o GitHub
/// publicou, a impressão digital SHA-256.
fn verify(path: &Path, size: u64, expected: Option<&str>) -> Result<(), String> {
    let len = std::fs::metadata(path)
        .map_err(|_| "O arquivo baixado sumiu.".to_string())?
        .len();
    if !(update::MIN_EXE..=update::MAX_EXE).contains(&len) {
        return Err("O arquivo baixado tem um tamanho estranho.".into());
    }
    if size != 0 && len != size {
        return Err("O arquivo baixado veio pela metade (o tamanho não é o anunciado).".into());
    }
    let mut file = std::fs::File::open(path).map_err(|_| "Não consegui ler o arquivo baixado.".to_string())?;
    let mut hasher = Sha256::new();
    let mut head = Vec::with_capacity(HEADER);
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| "Não consegui ler o arquivo baixado.".to_string())?;
        if read == 0 {
            break;
        }
        if head.len() < HEADER {
            let take = (HEADER - head.len()).min(read);
            head.extend_from_slice(&buffer[..take]);
        }
        hasher.update(&buffer[..read]);
    }
    if !looks_like_exe(&head) {
        return Err("O arquivo baixado não é um programa do Windows.".into());
    }
    if let Some(expected) = expected {
        if hasher.finish() != expected {
            return Err("A impressão digital (SHA-256) do arquivo não confere; ele não foi usado.".into());
        }
    }
    Ok(())
}

fn remove_staged(exe: &Path) {
    for suffix in ["baixando", "novo", "novo.txt"] {
        let _ = std::fs::remove_file(sibling(exe, suffix));
    }
}

/// Baixa e confere a versão nova. Ela fica em `pluma.exe.novo` (com `pluma.exe.novo.txt` dizendo
/// qual versão é), esperando a troca.
pub fn download(curl: Option<&Path>, release: &Release, exe: &Path) -> Result<(), String> {
    let curl = curl.ok_or("Não achei o curl do Windows.")?;
    remove_staged(exe);
    let expected = match &release.hash_url {
        Some(url) => {
            let text = curl_text(curl, url, HASH_LIMIT, false)
                .map_err(|_| "Não consegui baixar o arquivo de conferência (.sha256) da versão.".to_string())?;
            Some(
                update::hash_from_text(&text)
                    .ok_or("O arquivo de conferência (.sha256) da versão está estragado.")?,
            )
        }
        None => None,
    };
    let (temp, staged, marker) = (sibling(exe, "baixando"), sibling(exe, "novo"), sibling(exe, "novo.txt"));
    let mut command = curl_command(curl);
    let fetched = command
        .args(["--fail", "--max-time", "1200", "--max-filesize"])
        .arg(update::MAX_EXE.to_string())
        .arg("--output")
        .arg(&temp)
        .arg(&release.exe_url)
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !fetched {
        remove_staged(exe);
        return Err("O download não terminou (sem conexão ou o GitHub recusou).".into());
    }
    if let Err(error) = verify(&temp, release.exe_size, expected.as_deref()) {
        remove_staged(exe);
        return Err(error);
    }
    if std::fs::write(&marker, &release.version).is_err() || std::fs::rename(&temp, &staged).is_err() {
        remove_staged(exe);
        return Err("Não consegui guardar a versão nova ao lado do programa (sem permissão na pasta?).".into());
    }
    Ok(())
}

/// A versão que está esperando a troca, se houver uma inteira e mais nova que `current`.
pub fn staged_version(exe: &Path, current: &str) -> Option<String> {
    let version = std::fs::read_to_string(sibling(exe, "novo.txt")).ok()?;
    let version = version.trim();
    let staged = sibling(exe, "novo");
    let len = std::fs::metadata(&staged).ok()?.len();
    if !(update::MIN_EXE..=update::MAX_EXE).contains(&len) || Version::parse(version).is_none() {
        return None;
    }
    update::is_newer(version, current).then(|| version.to_string())
}

/// Troca o programa pela versão baixada (o atual vira `.antigo`). Vale só para uma versão mais
/// nova que `current`.
pub fn apply(exe: &Path, current: &str) -> Result<(), String> {
    let (staged, marker, old) = (sibling(exe, "novo"), sibling(exe, "novo.txt"), sibling(exe, "antigo"));
    if staged_version(exe, current).is_none() {
        remove_staged(exe);
        return Err("a versão baixada não está mais aqui (ou não é mais nova que esta).".into());
    }
    // confere de novo o começo do arquivo: ele ficou parado numa pasta onde outros programas mexem
    let mut head = Vec::with_capacity(HEADER);
    let readable = std::fs::File::open(&staged)
        .and_then(|file| file.take(HEADER as u64).read_to_end(&mut head))
        .is_ok();
    if !readable || !looks_like_exe(&head) {
        remove_staged(exe);
        return Err("o arquivo da versão nova foi alterado; baixe de novo.".into());
    }
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|error| {
        format!("sem permissão para mudar o arquivo do Pluma ({error}). Se ele está numa pasta protegida, use o botão Instalar nas configurações.")
    })?;
    if let Err(error) = std::fs::rename(&staged, exe) {
        // volta ao que era: o programa nunca fica sem arquivo
        let _ = std::fs::rename(&old, exe);
        return Err(format!("a cópia da versão nova para o lugar do programa falhou ({error})."));
    }
    let _ = std::fs::remove_file(&marker);
    Ok(())
}

/// "Reiniciar agora": troca o programa e abre a cópia nova. `Ok(true)` = a cópia nova foi aberta
/// (esta pode fechar); `Ok(false)` = a troca deu certo mas não consegui abrir a nova sozinho.
pub fn restart(exe: &Path, current: &str) -> Result<bool, String> {
    apply(exe, current)?;
    let mut command = Command::new(exe);
    command
        .arg(AFTER_UPDATE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(folder) = exe.parent() {
        command.current_dir(folder);
    }
    Ok(command.spawn().is_ok())
}

/// Ao abrir: apaga o que a atualização anterior deixou (o programa antigo, downloads pela metade
/// e versão baixada que já não vale).
pub fn cleanup(exe: &Path, current: &str) {
    let _ = std::fs::remove_file(sibling(exe, "antigo"));
    let _ = std::fs::remove_file(sibling(exe, "baixando"));
    let has_staged = sibling(exe, "novo").exists() || sibling(exe, "novo.txt").exists();
    if has_staged && staged_version(exe, current).is_none() {
        remove_staged(exe);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pluma-selfupdate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Um programa do Windows de mentira: "MZ", cabeçalho e "PE" onde manda, enchimento até `size`.
    fn fake_exe(size: usize, tag: u8) -> Vec<u8> {
        let mut bytes = vec![tag; size];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes
    }

    const REPO: &str = "dono/Pluma";

    fn release_json(version: &str, size: usize, with_hash: bool) -> String {
        let base = format!("https://github.com/{REPO}/releases/download/v{version}");
        let hash = if with_hash {
            format!(r#",{{"name":"pluma.exe.sha256","browser_download_url":"{base}/pluma.exe.sha256","size":70}}"#)
        } else {
            String::new()
        };
        format!(
            r#"{{"tag_name":"v{version}","body":"- coisa nova","html_url":"https://github.com/{REPO}/releases/tag/v{version}","assets":[{{"name":"pluma.exe","browser_download_url":"{base}/pluma.exe","size":{size}}}{hash}]}}"#
        )
    }

    /// Um `curl` de mentira (script): devolve o JSON da API, o arquivo de conferência ou o
    /// programa, conforme o endereço, e guarda os argumentos recebidos para o teste ler.
    fn fake_curl(dir: &Path, api: &str, hash: &str, exe: &Path) -> PathBuf {
        let script = dir.join("curl");
        let body = format!(
            r#"#!/bin/sh
echo "$@" >> "{log}"
out=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --output) out="$2"; shift 2;;
    --header|--max-time|--max-filesize|--connect-timeout|--retry|--proto|--proto-redir) shift 2;;
    --*) shift;;
    *) url="$1"; shift;;
  esac
done
case "$url" in
  */releases/latest) cat "{api}";;
  *.sha256) cat "{hash}";;
  *pluma.exe) if [ -n "$out" ]; then cp "{exe}" "$out"; else cat "{exe}"; fi;;
  *) exit 22;;
esac
"#,
            log = dir.join("curl.log").display(),
            api = api,
            hash = hash,
            exe = exe.display()
        );
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[test]
    fn only_real_looking_programs_pass() {
        assert!(looks_like_exe(&fake_exe(8192, 7)[..4096]));
        assert!(!looks_like_exe(b"MZ"));
        assert!(!looks_like_exe(&vec![0u8; 4096]));
        let mut no_pe = fake_exe(8192, 7);
        no_pe[0x80..0x84].copy_from_slice(b"XXXX");
        assert!(!looks_like_exe(&no_pe[..4096]));
        let mut far = fake_exe(8192, 7);
        far[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!looks_like_exe(&far[..4096]), "deslocamento absurdo não estoura");
    }

    #[test]
    fn check_reads_the_announcement_and_reports_github_errors_in_portuguese() {
        let dir = temp_dir("check");
        let api = dir.join("api.json");
        let hash = dir.join("h.txt");
        let exe = dir.join("pluma-fake.exe");
        std::fs::write(&hash, "").unwrap();
        std::fs::write(&exe, fake_exe(1024 * 1024, 1)).unwrap();
        let curl = fake_curl(&dir, api.to_str().unwrap(), hash.to_str().unwrap(), &exe);

        std::fs::write(&api, release_json("9.9.9", 1024 * 1024, true)).unwrap();
        let release = check(Some(&curl), REPO).unwrap();
        assert_eq!(release.version, "9.9.9");
        assert!(release.hash_url.is_some());
        let log = std::fs::read_to_string(dir.join("curl.log")).unwrap();
        assert!(log.contains("https://api.github.com/repos/dono/Pluma/releases/latest"));
        assert!(log.contains("--proto =https"), "só https: {log}");
        assert!(log.contains("application/vnd.github+json"));
        assert!(log.contains("User-Agent: Pluma/"));

        // repositório privado: o GitHub responde "Not Found" em JSON
        std::fs::write(&api, r#"{"message":"Not Found"}"#).unwrap();
        assert!(check(Some(&curl), REPO).unwrap_err().contains("privado"));
        // lixo no lugar do JSON
        std::fs::write(&api, "<html>erro</html>").unwrap();
        assert!(check(Some(&curl), REPO).is_err());
        // sem curl
        assert!(check(None, REPO).unwrap_err().contains("curl"));
    }

    fn setup(version: &str, size: usize, with_hash: bool, wrong_hash: bool) -> (PathBuf, PathBuf, PathBuf, Release) {
        let dir = temp_dir(&format!("baixar-{version}-{with_hash}-{wrong_hash}-{size}"));
        let program = fake_exe(size, 3);
        let api = dir.join("api.json");
        let hash = dir.join("h.txt");
        let source = dir.join("fonte.exe");
        std::fs::write(&source, &program).unwrap();
        let digest = if wrong_hash { "0".repeat(64) } else { update::sha256_hex(&program) };
        std::fs::write(&hash, format!("{digest}  pluma.exe\n")).unwrap();
        std::fs::write(&api, release_json(version, size, with_hash)).unwrap();
        let curl = fake_curl(&dir, api.to_str().unwrap(), hash.to_str().unwrap(), &source);
        let release = check(Some(&curl), REPO).unwrap();
        let exe = dir.join("pluma.exe");
        std::fs::write(&exe, fake_exe(600 * 1024, 9)).unwrap();
        (dir, curl, exe, release)
    }

    #[test]
    fn download_verifies_then_applies_and_keeps_the_old_one_aside() {
        let (dir, curl, exe, release) = setup("9.9.9", 700 * 1024, true, false);
        download(Some(&curl), &release, &exe).unwrap();
        assert!(sibling(&exe, "novo").is_file());
        assert!(!sibling(&exe, "baixando").exists(), "nada pela metade");
        assert_eq!(staged_version(&exe, "0.2.0").as_deref(), Some("9.9.9"));
        // a mesma versão ou uma mais nova que a baixada: nada a trocar
        assert_eq!(staged_version(&exe, "9.9.9"), None);
        assert_eq!(staged_version(&exe, "10.0.0"), None);

        apply(&exe, "0.2.0").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), fake_exe(700 * 1024, 3), "o novo entrou no lugar");
        assert_eq!(std::fs::read(sibling(&exe, "antigo")).unwrap(), fake_exe(600 * 1024, 9));
        assert!(!sibling(&exe, "novo").exists() && !sibling(&exe, "novo.txt").exists());
        // segunda troca: não há mais o que trocar e o programa continua inteiro
        assert!(apply(&exe, "0.2.0").is_err());
        assert_eq!(std::fs::read(&exe).unwrap().len(), 700 * 1024);
        // ao abrir de novo, o resto é apagado
        cleanup(&exe, "9.9.9");
        assert!(!sibling(&exe, "antigo").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn download_without_a_hash_file_still_checks_size_and_shape() {
        let (dir, curl, exe, release) = setup("9.9.8", 700 * 1024, false, false);
        assert!(release.hash_url.is_none());
        download(Some(&curl), &release, &exe).unwrap();
        assert_eq!(staged_version(&exe, "0.2.0").as_deref(), Some("9.9.8"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wrong_hash_wrong_size_and_non_programs_are_rejected_and_cleaned() {
        // impressão digital errada
        let (dir, curl, exe, release) = setup("9.9.7", 700 * 1024, true, true);
        let error = download(Some(&curl), &release, &exe).unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        for suffix in ["baixando", "novo", "novo.txt"] {
            assert!(!sibling(&exe, suffix).exists(), "{suffix} deveria ter sido apagado");
        }
        assert_eq!(std::fs::read(&exe).unwrap().len(), 600 * 1024, "o programa atual nem foi tocado");

        // tamanho diferente do anunciado
        let (dir2, curl2, exe2, mut release2) = setup("9.9.6", 700 * 1024, true, false);
        release2.exe_size += 10;
        assert!(download(Some(&curl2), &release2, &exe2).unwrap_err().contains("metade"));
        assert!(!sibling(&exe2, "novo").exists());

        // arquivo que não é programa (mesmo com hash certo)
        let (dir3, curl3, exe3, release3) = setup("9.9.5", 700 * 1024, true, false);
        let junk = vec![b'x'; 700 * 1024];
        std::fs::write(dir3.join("fonte.exe"), &junk).unwrap();
        std::fs::write(dir3.join("h.txt"), format!("{}\n", update::sha256_hex(&junk))).unwrap();
        assert!(download(Some(&curl3), &release3, &exe3).unwrap_err().contains("programa do Windows"));
        assert!(!sibling(&exe3, "novo").exists());

        // pequeno demais
        let (dir4, curl4, exe4, release4) = setup("9.9.4", 700 * 1024, true, false);
        std::fs::write(dir4.join("fonte.exe"), fake_exe(1000, 1)).unwrap();
        assert!(download(Some(&curl4), &release4, &exe4).unwrap_err().contains("tamanho"));

        for d in [dir, dir2, dir3, dir4] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_tampered_staged_file_is_not_applied() {
        let (dir, curl, exe, release) = setup("9.9.3", 700 * 1024, true, false);
        download(Some(&curl), &release, &exe).unwrap();
        // alguém troca o arquivo esperando a troca por outra coisa
        std::fs::write(sibling(&exe, "novo"), vec![b'z'; 700 * 1024]).unwrap();
        let error = apply(&exe, "0.2.0").unwrap_err();
        assert!(error.contains("alterado"), "{error}");
        assert_eq!(std::fs::read(&exe).unwrap().len(), 600 * 1024, "o programa atual ficou como estava");
        assert!(!sibling(&exe, "antigo").exists());
        assert!(!sibling(&exe, "novo").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_staged_path_that_is_not_a_file_changes_nothing_and_a_good_one_still_works_after() {
        let (dir, curl, exe, release) = setup("9.9.2", 700 * 1024, true, false);
        download(Some(&curl), &release, &exe).unwrap();
        // no lugar do arquivo baixado há uma pasta (alguém mexeu): não pode trocar nada
        let staged = sibling(&exe, "novo");
        let saved = std::fs::read(&staged).unwrap();
        std::fs::remove_file(&staged).unwrap();
        std::fs::create_dir_all(&staged).unwrap();
        std::fs::write(staged.join("x"), "x").unwrap();
        // sem arquivo inteiro ali, não troca nada
        assert!(apply(&exe, "0.2.0").is_err());
        assert_eq!(std::fs::read(&exe).unwrap().len(), 600 * 1024);
        std::fs::remove_dir_all(&staged).unwrap();
        std::fs::write(&staged, saved).unwrap();
        std::fs::write(sibling(&exe, "novo.txt"), "9.9.2").unwrap();
        apply(&exe, "0.2.0").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap().len(), 700 * 1024);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cleanup_removes_leftovers_and_stale_downloads_only() {
        let dir = temp_dir("limpeza");
        let exe = dir.join("pluma.exe");
        std::fs::write(&exe, fake_exe(600 * 1024, 9)).unwrap();
        std::fs::write(sibling(&exe, "antigo"), "a").unwrap();
        std::fs::write(sibling(&exe, "baixando"), "b").unwrap();
        // versão baixada mais nova que a atual: fica
        std::fs::write(sibling(&exe, "novo"), fake_exe(700 * 1024, 3)).unwrap();
        std::fs::write(sibling(&exe, "novo.txt"), "9.0.0").unwrap();
        cleanup(&exe, "0.2.0");
        assert!(!sibling(&exe, "antigo").exists() && !sibling(&exe, "baixando").exists());
        assert!(sibling(&exe, "novo").exists(), "ainda vale");
        // já estamos nela (ou numa mais nova): sobra inútil, vai embora
        cleanup(&exe, "9.0.0");
        assert!(!sibling(&exe, "novo").exists() && !sibling(&exe, "novo.txt").exists());
        // marca sem arquivo, arquivo sem marca
        std::fs::write(sibling(&exe, "novo.txt"), "9.0.0").unwrap();
        cleanup(&exe, "0.2.0");
        assert!(!sibling(&exe, "novo.txt").exists());
        assert!(exe.is_file(), "o programa nunca é apagado");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn restart_swaps_first_and_tells_whether_the_new_copy_opened() {
        let dir = temp_dir("reiniciar");
        let exe = dir.join("pluma.exe");
        std::fs::write(&exe, fake_exe(600 * 1024, 9)).unwrap();
        std::fs::write(sibling(&exe, "novo"), fake_exe(700 * 1024, 3)).unwrap();
        std::fs::write(sibling(&exe, "novo.txt"), "9.0.0").unwrap();
        // um "programa" do Windows de mentira não roda no Linux: a troca vale, a abertura não
        std::fs::set_permissions(sibling(&exe, "novo"), std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(restart(&exe, "0.2.0"), Ok(false));
        assert_eq!(std::fs::read(&exe).unwrap().len(), 700 * 1024);
        assert_eq!(std::fs::read(sibling(&exe, "antigo")).unwrap().len(), 600 * 1024);
        // sem versão baixada, nada é trocado nem aberto
        assert!(restart(&exe, "0.2.0").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
