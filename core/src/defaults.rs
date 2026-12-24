//! Registro do Pluma no Windows como navegador que pode ser escolhido como padrão.
//!
//! Este arquivo só monta os comandos `reg` e lê a resposta; quem os executa é a parte do
//! Windows. O Windows 10 e 11 não deixam nenhum programa se declarar padrão sozinho (a escolha
//! é protegida): o Pluma se registra, abre a tela "Aplicativos padrão" e o usuário confirma.

/// Nome com que o Pluma aparece na lista de aplicativos padrão.
pub const APP_NAME: &str = "Pluma";
/// Tipo de arquivo/protocolo que o Windows guarda quando o usuário escolhe o Pluma.
pub const PROG_ID: &str = "PlumaHTML";

const CLASS: &str = r"HKCU\Software\Classes\PlumaHTML";
const CLIENT: &str = r"HKCU\Software\Clients\StartMenuInternet\Pluma";
const CAPABILITIES: &str = r"Software\Clients\StartMenuInternet\Pluma\Capabilities";

/// Tela do Windows onde o usuário confirma o Pluma como padrão.
pub const SETTINGS_URI: &str = "ms-settings:defaultapps?registeredAppUser=Pluma";

fn add(key: &str, name: Option<&str>, data: &str) -> Vec<String> {
    let mut args = vec!["add".to_string(), key.to_string()];
    match name {
        Some(name) => args.extend(["/v".to_string(), name.to_string()]),
        None => args.push("/ve".to_string()),
    }
    args.extend([
        "/t".to_string(),
        "REG_SZ".to_string(),
        "/d".to_string(),
        data.to_string(),
        "/f".to_string(),
    ]);
    args
}

/// Comandos `reg add` (argumentos, sem o nome do programa) que registram o Pluma para o
/// usuário atual, sem precisar de administrador. Vazio se o caminho for suspeito.
pub fn registration(exe: &str) -> Vec<Vec<String>> {
    if exe.is_empty() || exe.chars().any(|c| c == '"' || c.is_control()) {
        return Vec::new();
    }
    let icon = format!("\"{exe}\",0");
    let open = format!("\"{exe}\" \"%1\"");
    let capabilities = format!(r"HKCU\{CAPABILITIES}");
    let mut commands = vec![
        add(CLASS, None, "Documento HTML do Pluma"),
        add(&format!(r"{CLASS}\DefaultIcon"), None, &icon),
        add(&format!(r"{CLASS}\shell\open\command"), None, &open),
        add(CLIENT, None, APP_NAME),
        add(&format!(r"{CLIENT}\DefaultIcon"), None, &icon),
        add(&format!(r"{CLIENT}\shell\open\command"), None, &format!("\"{exe}\"")),
        add(&capabilities, Some("ApplicationName"), APP_NAME),
        add(
            &capabilities,
            Some("ApplicationDescription"),
            "Navegador leve com bloqueador de anúncios",
        ),
        add(&capabilities, Some("ApplicationIcon"), &icon),
    ];
    for extension in [".htm", ".html", ".xhtml", ".shtml"] {
        commands.push(add(
            &format!(r"{capabilities}\FileAssociations"),
            Some(extension),
            PROG_ID,
        ));
    }
    for protocol in ["http", "https"] {
        commands.push(add(
            &format!(r"{capabilities}\URLAssociations"),
            Some(protocol),
            PROG_ID,
        ));
    }
    commands.push(add(
        r"HKCU\Software\RegisteredApplications",
        Some(APP_NAME),
        CAPABILITIES,
    ));
    commands
}

/// Argumentos do `reg query` que mostra qual programa o usuário escolheu para links `https`.
pub fn status_query() -> Vec<String> {
    [
        "query",
        r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
        "/v",
        "ProgId",
    ]
    .map(String::from)
    .to_vec()
}

/// Lê a resposta do `reg query`: o Pluma é o padrão quando o tipo escolhido é o dele.
pub fn is_default(output: &str) -> bool {
    output.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some("ProgId") && words.last() == Some(PROG_ID)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_of(commands: &[Vec<String>], key_end: &str, name: &str) -> Option<String> {
        commands.iter().find_map(|c| {
            let by_name = if name.is_empty() {
                c.contains(&"/ve".to_string())
            } else {
                c.windows(2).any(|w| w[0] == "/v" && w[1] == name)
            };
            (c[1].ends_with(key_end) && by_name).then(|| c[c.iter().position(|a| a == "/d").unwrap() + 1].clone())
        })
    }

    #[test]
    fn registers_links_and_pages_for_the_current_user() {
        let exe = r"C:\Users\Ana Maria\AppData\Local\Programs\Pluma\pluma.exe";
        let commands = registration(exe);
        assert!(commands.len() >= 15);
        for c in &commands {
            assert_eq!(c[0], "add");
            assert!(c[1].starts_with(r"HKCU\"), "nunca fora do usuário atual: {}", c[1]);
            assert_eq!(c.last().unwrap(), "/f");
            assert!(c.contains(&"REG_SZ".to_string()));
        }
        let class_open = commands
            .iter()
            .find(|c| c[1] == r"HKCU\Software\Classes\PlumaHTML\shell\open\command")
            .unwrap();
        assert!(class_open.contains(&format!("\"{exe}\" \"%1\"")), "o link vai como primeiro argumento");
        let capabilities = r"Software\Clients\StartMenuInternet\Pluma\Capabilities";
        assert_eq!(value_of(&commands, capabilities, "ApplicationName").as_deref(), Some("Pluma"));
        for protocol in ["http", "https"] {
            assert_eq!(
                value_of(&commands, r"Capabilities\URLAssociations", protocol).as_deref(),
                Some(PROG_ID)
            );
        }
        for extension in [".htm", ".html", ".xhtml"] {
            assert_eq!(
                value_of(&commands, r"Capabilities\FileAssociations", extension).as_deref(),
                Some(PROG_ID)
            );
        }
        assert_eq!(
            value_of(&commands, r"RegisteredApplications", "Pluma").as_deref(),
            Some(capabilities)
        );
    }

    #[test]
    fn suspicious_paths_register_nothing() {
        assert!(registration("").is_empty());
        assert!(registration(r#"C:\a"b\pluma.exe"#).is_empty());
        assert!(registration("C:\\a\nb\\pluma.exe").is_empty());
    }

    #[test]
    fn reads_the_users_choice() {
        let ours = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice\r\n    ProgId    REG_SZ    PlumaHTML\r\n\r\n";
        assert!(is_default(ours));
        assert!(!is_default(&ours.replace("PlumaHTML", "ChromeHTML")));
        assert!(!is_default(&ours.replace("PlumaHTML", "NaoEPlumaHTML")));
        assert!(!is_default(""));
        assert!(!is_default("ERRO: O sistema não pode encontrar a chave ou o valor do Registro especificado."));
        // só vale a linha do ProgId, não o nome da chave
        assert!(!is_default("HKEY_CURRENT_USER\\x\\PlumaHTML\r\n    Hash    REG_SZ    abc\r\n"));
        assert_eq!(status_query()[0], "query");
    }
}
