//! Atualização automática das listas de bloqueio.
//!
//! Usa o `curl.exe` que já vem no Windows 10/11 (em `System32`), sem abrir janela. Cada lista
//! é baixada para um arquivo temporário, conferida (tamanho e aparência de lista de bloqueio)
//! e só então troca a antiga; se algo der errado, a lista que já existia continua valendo.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use pluma_core::lists::{self, Source};

/// Só uma rodada por vez (a automática do começo e o botão "Atualizar agora").
static RUNNING: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Listas novas gravadas.
    pub downloaded: usize,
    /// Listas que precisavam de atualização e não deu certo.
    pub failed: usize,
}

/// O programa de download: `curl.exe` da pasta do sistema (nunca procura no PATH nem na
/// pasta atual, para ninguém colocar outro programa no lugar).
pub fn curl_path() -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"))?;
    let path = PathBuf::from(root).join("System32").join("curl.exe");
    path.is_file().then_some(path)
}

fn age_secs(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    // data no futuro (relógio errado): trata como velha, para baixar de novo
    Some(
        SystemTime::now()
            .duration_since(modified)
            .map_or(u64::MAX, |d| d.as_secs()),
    )
}

fn download(curl: &Path, url: &str, to: &Path) -> bool {
    let mut command = Command::new(curl);
    command
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "240",
            "--retry",
            "2",
            "--max-filesize",
        ])
        .arg(lists::MAX_BYTES.to_string())
        .arg("--output")
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // CREATE_NO_WINDOW: nenhuma janela preta aparece
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command.status().is_ok_and(|status| status.success())
}

/// O arquivo baixado serve? Tamanho razoável e começo de lista de bloqueio.
fn acceptable(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !(lists::MIN_BYTES..=lists::MAX_BYTES).contains(&meta.len()) {
        return false;
    }
    let mut head = [0u8; 1024];
    let Ok(read) = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)) else {
        return false;
    };
    lists::looks_like_list(&head[..read])
}

fn update_one(curl: &Path, source: &Source, folder: &Path) -> bool {
    let target = folder.join(source.file);
    let temp = folder.join(format!("{}.baixando", source.file));
    let _ = std::fs::remove_file(&temp);
    let ok = download(curl, source.url, &temp) && acceptable(&temp) && std::fs::rename(&temp, &target).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&temp);
    }
    ok
}

/// Baixa as listas velhas (todas, se `force`) para `<data>/listas`.
pub fn run(data: &Path, force: bool, curl: Option<&Path>, sources: &[Source]) -> Outcome {
    let _guard = RUNNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = data.join("listas");
    let mut outcome = Outcome::default();
    if std::fs::create_dir_all(&folder).is_err() {
        return outcome;
    }
    for source in sources {
        if !lists::needs_update(age_secs(&folder.join(source.file)), force) {
            continue;
        }
        match curl {
            Some(curl) if update_one(curl, source, &folder) => outcome.downloaded += 1,
            _ => outcome.failed += 1,
        }
    }
    outcome
}
