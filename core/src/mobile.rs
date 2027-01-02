//! "Página para celular": o que o Pluma pede ao motor da página (pelo protocolo de depuração do
//! Chromium, o mesmo das ferramentas do desenvolvedor) para o site achar que está num celular.
//!
//! São três coisas, juntas: o motor passa a se comportar como celular (tela de toque, barra de
//! rolagem fina, `<meta viewport>` valendo), a identificação do navegador vira a de um celular
//! Android (é o que a maioria dos sites olha para mandar a versão de celular) e a janela da página
//! fica com a largura de um celular (o Pluma encolhe a página e a centraliza; veja `Browser::layout`).
//! Desligar desfaz as três e recarrega a página.

/// Largura da tela do celular simulado, em pixels lógicos (a de um celular comum de hoje).
pub const PHONE_WIDTH: f64 = 390.0;

/// Versão do Chrome usada se a identificação normal do motor não puder ser lida.
const FALLBACK_VERSION: &str = "131.0.0.0";

/// A identificação de um celular Android com o mesmo Chrome do motor. `default_agent` é a
/// identificação normal do WebView2 (dela só se aproveita a versão do Chrome, e só se tiver cara
/// de versão: assim nada de fora entra no texto que vai ao protocolo).
pub fn user_agent(default_agent: &str) -> String {
    let version = default_agent
        .split("Chrome/")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .filter(|v| !v.is_empty() && v.len() <= 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .unwrap_or(FALLBACK_VERSION);
    format!(
        "Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) \
         Chrome/{version} Mobile Safari/537.36"
    )
}

/// Os pedidos ao motor, na ordem: `(método, parâmetros em JSON)`. Ligar vale para a página até o
/// fim da aba (o motor mantém a escolha ao trocar de endereço); desligar devolve tudo ao normal.
pub fn calls(on: bool, default_agent: &str) -> Vec<(&'static str, String)> {
    if on {
        vec![
            // tamanho 0 = o da janela da página (que o Pluma já deixou com a largura do celular)
            (
                "Emulation.setDeviceMetricsOverride",
                r#"{"width":0,"height":0,"deviceScaleFactor":0,"mobile":true}"#.to_string(),
            ),
            (
                "Emulation.setTouchEmulationEnabled",
                r#"{"enabled":true,"maxTouchPoints":5}"#.to_string(),
            ),
            (
                "Emulation.setUserAgentOverride",
                format!(
                    r#"{{"userAgent":"{}","platform":"Linux armv8l","userAgentMetadata":{{"platform":"Android","platformVersion":"13.0.0","architecture":"","model":"Pixel 7","mobile":true}}}}"#,
                    user_agent(default_agent)
                ),
            ),
        ]
    } else {
        vec![
            ("Emulation.clearDeviceMetricsOverride", "{}".to_string()),
            ("Emulation.setTouchEmulationEnabled", r#"{"enabled":false}"#.to_string()),
            // texto vazio = volta à identificação normal
            ("Emulation.setUserAgentOverride", r#"{"userAgent":""}"#.to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0";

    #[test]
    fn the_phone_keeps_the_engine_chrome_version() {
        let agent = user_agent(EDGE);
        assert!(agent.contains("Chrome/142.0.0.0 Mobile Safari/537.36"), "{agent}");
        assert!(agent.contains("Android") && !agent.contains("Windows") && !agent.contains("Edg/"));
    }

    #[test]
    fn a_strange_default_agent_never_reaches_the_protocol() {
        for odd in ["", "sem versao", "Chrome/", "Chrome/\"}; x", "Chrome/1.2.3\"quebra", "Chrome/123456789012345678901234"] {
            let agent = user_agent(odd);
            assert!(agent.contains(&format!("Chrome/{FALLBACK_VERSION} ")), "{odd:?} -> {agent}");
        }
        // o que vai dentro do JSON nunca tem aspas nem barras soltas
        for (_, json) in calls(true, "Chrome/\"x\\y") {
            assert_eq!(json.matches('"').count() % 2, 0, "{json}");
            assert!(!json.contains('\\'), "{json}");
        }
    }

    #[test]
    fn turning_on_asks_for_phone_touch_and_agent_and_off_undoes_all_three() {
        let on = calls(true, EDGE);
        let names: Vec<&str> = on.iter().map(|(m, _)| *m).collect();
        assert_eq!(
            names,
            ["Emulation.setDeviceMetricsOverride", "Emulation.setTouchEmulationEnabled", "Emulation.setUserAgentOverride"]
        );
        assert!(on[0].1.contains("\"mobile\":true") && on[1].1.contains("\"enabled\":true"));
        assert!(on[2].1.contains("Android") && on[2].1.contains("\"mobile\":true"));
        let off = calls(false, EDGE);
        let names: Vec<&str> = off.iter().map(|(m, _)| *m).collect();
        assert_eq!(
            names,
            ["Emulation.clearDeviceMetricsOverride", "Emulation.setTouchEmulationEnabled", "Emulation.setUserAgentOverride"]
        );
        assert!(off[1].1.contains("false") && off[2].1.contains("\"userAgent\":\"\""));
    }
}
