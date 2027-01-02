//! Simulador usado nos testes automáticos (não faz parte do navegador final).
//!
//! Lê um comando por linha na entrada e responde uma linha JSON, para que o teste em
//! Chromium (testes/e2e.js) use exatamente o mesmo núcleo que o programa do Windows.
//! `sim bench` mede a velocidade do bloqueador.

use std::io::{BufRead, Write};
use std::time::Instant;

use pluma_core::adblock::{self, Engine};
use pluma_core::browser::{Browser, Effect};
use pluma_core::downloads::DownloadState;
use pluma_core::shield::Shield;
use pluma_core::store::Store;
use pluma_core::text::json;

fn effect_json(browser: &Browser, effect: &Effect) -> String {
    let simple = |kind: &str, id: u32| format!("{{\"t\":{},\"id\":{id}}}", json(kind));
    match effect {
        Effect::Create { id, private } => {
            format!("{{\"t\":\"create\",\"id\":{id},\"private\":{private}}}")
        }
        Effect::Load { id, url } => {
            let html = if url.is_empty() {
                let private = browser.tab(*id).is_some_and(|t| t.private);
                browser.new_tab_page(private)
            } else {
                String::new()
            };
            format!(
                "{{\"t\":\"load\",\"id\":{id},\"url\":{},\"html\":{}}}",
                json(url),
                json(&html)
            )
        }
        Effect::Destroy(id) => simple("destroy", *id),
        Effect::Show(id) => simple("show", *id),
        Effect::Back(id) => simple("back", *id),
        Effect::Forward(id) => simple("forward", *id),
        Effect::Reload(id) => simple("reload", *id),
        Effect::FocusPage(id) => simple("focus-page", *id),
        Effect::DevTools(id) => simple("devtools", *id),
        Effect::Mobile { id, on, reload } => format!("{{\"t\":\"mobile\",\"id\":{id},\"on\":{on},\"reload\":{reload}}}"),
        Effect::Cosmetic(id) => {
            let url = browser.tab(*id).map_or("", |t| t.url.as_str());
            let script = browser.shield.borrow().cosmetic_script(url);
            format!(
                "{{\"t\":\"cosmetic\",\"id\":{id},\"script\":{}}}",
                json(&script.unwrap_or_default())
            )
        }
        Effect::RefreshScriptlets => {
            let script = browser.shield.borrow().page_script();
            format!(
                "{{\"t\":\"refresh-scriptlets\",\"script\":{}}}",
                json(&script.unwrap_or_default())
            )
        }
        Effect::ShowPage { id, html } => format!(
            "{{\"t\":\"show-page\",\"id\":{id},\"html\":{}}}",
            json(html)
        ),
        Effect::OpenFile(path) => format!("{{\"t\":\"open-file\",\"path\":{}}}", json(path)),
        Effect::ShowFile(path) => format!("{{\"t\":\"show-file\",\"path\":{}}}", json(path)),
        Effect::CancelDownload(id) => simple("cancel-download", *id),
        Effect::PauseDownload(id) => simple("pause-download", *id),
        Effect::ResumeDownload(id) => simple("resume-download", *id),
        Effect::FindStart {
            id,
            text,
            case_sensitive,
        } => format!(
            "{{\"t\":\"find-start\",\"id\":{id},\"text\":{},\"case\":{case_sensitive}}}",
            json(text)
        ),
        Effect::FindStep { id, forward } => {
            format!("{{\"t\":\"find-step\",\"id\":{id},\"forward\":{forward}}}")
        }
        Effect::FindStop(id) => simple("find-stop", *id),
        Effect::ImportBookmarks(kind) => {
            format!("{{\"t\":\"import-bookmarks\",\"kind\":{}}}", json(kind))
        }
        Effect::FocusFind => "{\"t\":\"focus-find\"}".into(),
        Effect::UpdateLists => "{\"t\":\"update-lists\"}".into(),
        Effect::MakeDefault => "{\"t\":\"make-default\"}".into(),
        Effect::InstallSelf => "{\"t\":\"install-self\"}".into(),
        Effect::Window(action) => format!("{{\"t\":\"window\",\"action\":{}}}", json(&format!("{action:?}"))),
        Effect::PickElement { id, script } => {
            format!("{{\"t\":\"pick-element\",\"id\":{id},\"script\":{}}}", json(script))
        }
        Effect::PageScript { id, script } => {
            format!("{{\"t\":\"page-script\",\"id\":{id},\"script\":{}}}", json(script))
        }
        Effect::UpdateCheck { manual } => format!("{{\"t\":\"update-check\",\"manual\":{manual}}}"),
        Effect::UpdateDownload(release) => {
            format!("{{\"t\":\"update-download\",\"version\":{}}}", json(&release.version))
        }
        Effect::UpdateRestart => "{\"t\":\"update-restart\"}".into(),
        Effect::PipScript { id, script } => {
            format!("{{\"t\":\"pip-script\",\"id\":{id},\"script\":{}}}", json(script))
        }
        Effect::PipClick { id, x, y } => {
            format!("{{\"t\":\"pip-click\",\"id\":{id},\"x\":{x},\"y\":{y}}}")
        }
        Effect::ReloadEngine => "{\"t\":\"reload-engine\"}".into(),
        Effect::ExtensionPickFile => "{\"t\":\"extension-pick-file\"}".into(),
        Effect::ExtensionArchive(path) => {
            format!("{{\"t\":\"extension-archive\",\"path\":{}}}", json(path))
        }
        Effect::ExtensionDownload { id } => {
            format!("{{\"t\":\"extension-download\",\"id\":{}}}", json(id))
        }
        Effect::ExtensionAdd(dir) => format!("{{\"t\":\"extension-add\",\"dir\":{}}}", json(dir)),
        Effect::ExtensionRemove(dir) => {
            format!("{{\"t\":\"extension-remove\",\"dir\":{}}}", json(dir))
        }
        Effect::ExtensionEnable { dir, on } => {
            format!("{{\"t\":\"extension-enable\",\"dir\":{},\"on\":{on}}}", json(dir))
        }
        Effect::ExtensionOpen { dir, page } => format!(
            "{{\"t\":\"extension-open\",\"dir\":{},\"page\":{}}}",
            json(dir),
            json(page)
        ),
        Effect::ExtensionsFolder => "{\"t\":\"extensions-folder\"}".into(),
        Effect::SetZoom { id, percent } => {
            format!("{{\"t\":\"set-zoom\",\"id\":{id},\"percent\":{percent}}}")
        }
        Effect::UiScript(script) => format!("{{\"t\":\"ui\",\"script\":{}}}", json(script)),
        Effect::FocusAddress => "{\"t\":\"focus-address\"}".into(),
        Effect::Layout => "{\"t\":\"layout\"}".into(),
        Effect::Render => "{\"t\":\"render\"}".into(),
        Effect::Quit => "{\"t\":\"quit\"}".into(),
    }
}

fn kind(name: &str) -> u16 {
    match name {
        "document" => adblock::DOCUMENT,
        "stylesheet" => adblock::STYLESHEET,
        "image" => adblock::IMAGE,
        "media" => adblock::MEDIA,
        "font" => adblock::FONT,
        "script" => adblock::SCRIPT,
        "xhr" | "fetch" => adblock::XHR,
        "subdocument" => adblock::SUBDOCUMENT,
        _ => adblock::OTHER,
    }
}

/// Mede com uma lista sintética do tamanho aproximado da EasyList.
fn bench() {
    let mut list = String::new();
    for i in 0..45_000 {
        list.push_str(&format!("||servidor{i}.anuncios.net^\n"));
    }
    for i in 0..25_000 {
        list.push_str(&format!("/banner{i}/img_\n-publi-{i}x90.\n"));
    }
    let start = Instant::now();
    let mut engine = Engine::new();
    engine.add_list(&list, false);
    println!(
        "{} regras carregadas em {} ms",
        engine.rule_count(),
        start.elapsed().as_millis()
    );
    let requests = 100_000;
    let mut blocked = 0;
    let start = Instant::now();
    for i in 0..requests {
        let url = if i % 10 == 0 {
            format!("https://servidor{}.anuncios.net/x.js", i % 45_000)
        } else {
            format!("https://cdn.exemplo.com/static/js/app.{i}.chunk.js?v=123&lang=pt-BR")
        };
        blocked += u32::from(engine.should_block(&url, "https://exemplo.com/", adblock::SCRIPT));
    }
    println!(
        "{requests} pedidos verificados, {blocked} bloqueados, {:.1} microssegundos cada",
        start.elapsed().as_secs_f64() * 1e6 / f64::from(requests)
    );
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("bench") {
        return bench();
    }
    let mut engine = Engine::new();
    engine.add_list(include_str!("../../../listas/basico.txt"), true);
    // PLUMA_SIM_DIR: pasta de dados de verdade (para testar o que grava em disco)
    let store = match std::env::var_os("PLUMA_SIM_DIR") {
        Some(dir) => Store::load(dir.into()),
        None => Store::in_memory(),
    };
    let mut browser = Browser::new(store, Shield::new(engine));
    let mut now = 0;
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        let part = |i: usize| parts.get(i).copied().unwrap_or("");
        let id: u32 = part(2).parse().unwrap_or(0);
        now += 1;
        let effects = match part(0) {
            "start" => browser.start(None, now),
            "cmd" => {
                let command = line.split_once('\t').map_or("", |x| x.1);
                browser.command(command, now)
            }
            "navigating" => browser.navigating(part(2).parse().unwrap_or(0), part(1)),
            "started" => browser.started(id),
            "loaded" => browser.loaded(id),
            "title" => browser.title_changed(id, part(1)),
            "history" => browser.history_changed(id, part(1), part(3) == "1", false),
            "blocked" => browser.blocked(id),
            // downloads: dl-start <id> <aba> <endereço> <caminho> <total>
            //            dl-progress <id> <recebido> <total>   dl-state <id> <estado>
            //            dl-fail <id> <motivo>
            "dl-start" | "dl-progress" | "dl-state" | "dl-fail" => {
                let all: Vec<&str> = line.split('\t').collect();
                let number = |i: usize| all.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                let text = |i: usize| all.get(i).copied().unwrap_or("");
                match all[0] {
                    "dl-start" => browser.download_started(
                        number(1) as u32,
                        number(2) as u32,
                        text(3),
                        text(4),
                        number(5),
                    ),
                    "dl-progress" => browser.download_progress(number(1) as u32, number(2), number(3)),
                    "dl-fail" => browser.download_failed(number(1) as u32, text(2)),
                    _ => {
                        let state = match text(2) {
                            "done" => DownloadState::Done,
                            "paused" => DownloadState::Paused,
                            "cancelled" => DownloadState::Cancelled,
                            "failed" => DownloadState::Failed,
                            _ => DownloadState::Active,
                        };
                        browser.download_state(number(1) as u32, state)
                    }
                }
            }
            // find-result <aba> <posição> <total>   zoom <aba> <porcentagem>
            "find-result" => browser.find_result(
                part(1).parse().unwrap_or(0),
                part(2).parse().unwrap_or(-1),
                part(3).parse().unwrap_or(-1),
            ),
            "zoom" => browser.zoom_changed(part(1).parse().unwrap_or(0), part(2).parse().unwrap_or(100)),
            // import-files <tipo> <arquivo>   (um único arquivo; vazio = nenhum encontrado)
            "import-files" => {
                let files: Vec<String> = if part(2).is_empty() { Vec::new() } else { vec![parts[2..].join("\t")] };
                browser.import_files(part(1), &files)
            }
            // lists-done <baixadas> <falhas> <regras> <manual 1/0>
            "lists-done" => {
                let all: Vec<&str> = line.split('\t').collect();
                let number = |i: usize| all.get(i).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                browser.lists_done(number(1), number(2), number(3), number(4) == 1)
            }
            // external <endereço>   default-status <1/0>   default-registered <1/0>
            // ext-file <caminho>   ext-installed <pasta>   ext-failed <motivo>   ext-page <endereço>
            // page-message <aba> <mensagem>   (o "Bloquear elemento" respondendo)
            // retarget <aba> <endereço https>   nav-done <aba> <1/0>   (modo "só HTTPS")
            // update-poll <relógio>   update-checked <manual 1/0> <versão ou "erro: texto"> <relógio>
            // update-downloaded <ok ou texto do erro>   update-install-failed <texto>   whats-new
            "update-poll" => browser.update_poll(part(1).parse().unwrap_or(0)),
            "update-checked" => {
                let result = match part(2).strip_prefix("erro:") {
                    Some(error) => Err(error.trim().to_string()),
                    None => Ok(pluma_core::update::Release {
                        version: part(2).to_string(),
                        notes: "- novidade de teste".into(),
                        page: String::new(),
                        exe_url: format!("https://github.com/a/b/releases/download/v{}/pluma.exe", part(2)),
                        exe_size: 5_000_000,
                        hash_url: None,
                    }),
                };
                browser.update_checked(result, part(1) == "1", part(3).parse().unwrap_or(0))
            }
            "update-downloaded" => browser.update_downloaded(if part(1) == "ok" { Ok(()) } else { Err(part(1).to_string()) }),
            "update-install-failed" => browser.update_install_failed(part(1)),
            "whats-new" => browser.whats_new(now),
            "retarget" => browser.retarget(part(1).parse().unwrap_or(0), part(2)),
            "nav-done" => browser.navigation_done(part(1).parse().unwrap_or(0), part(2) == "1"),
            "external" => browser.open_external(part(1), now),
            "default-status" => browser.default_status(part(1) == "1"),
            "default-registered" => browser.default_registered(part(1) == "1"),
            "ext-file" => browser.extension_file_chosen(part(1)),
            "ext-installed" => browser.extension_installed(Ok(part(1).to_string())),
            "ext-failed" => browser.extension_installed(Err(part(1).to_string())),
            "ext-page" => browser.open_extension_page(part(1), now),
            // page-message <aba> <texto da página, com os próprios tabs>
            "page-message" => {
                let body = line.splitn(3, '\t').nth(2).unwrap_or("");
                browser.page_message(part(1).parse().unwrap_or(0), body)
            }
            "dl-declined" => browser.download_declined(part(1).parse().unwrap_or(0)),
            "window" => browser.new_window(id, part(1), now),
            // add-list <texto>   (as quebras de linha vêm escritas como \n) acrescenta regras
            // scriptlets         responde o script dos remendos (vazio = nenhum)
            "add-list" => {
                let text = part(1).replace("\\n", "\n");
                browser.shield.borrow_mut().engine.add_list(&text, false);
                let _ = writeln!(out, "{{\"ok\":true}}");
                let _ = out.flush();
                continue;
            }
            "scriptlets" => {
                let script = browser.shield.borrow().scriptlet_script();
                let _ = writeln!(out, "{{\"script\":{}}}", json(&script.unwrap_or_default()));
                let _ = out.flush();
                continue;
            }
            // guard   responde o script da guarda (janelas sozinhas e avisos falsos); vazio = nenhum
            "guard" => {
                let script = browser.shield.borrow().guard_script();
                let _ = writeln!(out, "{{\"script\":{}}}", json(&script.unwrap_or_default()));
                let _ = out.flush();
                continue;
            }
            "block" => {
                let blocked = browser
                    .shield
                    .borrow()
                    .blocks(part(1), part(2), kind(part(3)));
                let _ = writeln!(out, "{{\"block\":{blocked}}}");
                let _ = out.flush();
                continue;
            }
            _ => Vec::new(),
        };
        let effects: Vec<String> = effects.iter().map(|e| effect_json(&browser, e)).collect();
        let _ = writeln!(
            out,
            "{{\"effects\":[{}],\"state\":{}}}",
            effects.join(","),
            browser.state_json()
        );
        let _ = out.flush();
    }
}
