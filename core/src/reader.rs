//! Modo leitura e impressão.
//!
//! O trabalho de achar e limpar o texto da página é do `reader.js`, que só roda quando a pessoa
//! pede (botão, F9). Aqui ficam o código a enviar e a impressão (Ctrl+P), que usa a janela de
//! impressão do próprio WebView2: nela, a impressora "Salvar como PDF" gera o PDF.

/// O código do modo leitura. Rodar de novo com a leitura aberta fecha ela.
pub fn script() -> &'static str {
    include_str!("reader.js")
}

/// Abre a janela de impressão da página.
pub const PRINT: &str = "window.print()";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_is_one_self_contained_function() {
        let code = script();
        assert!(code.contains("pluma-reader-host"));
        assert!(code.trim_end().ends_with("})();"));
        // nunca monta HTML a partir da página
        assert!(!code.contains("innerHTML") && !code.contains("outerHTML") && !code.contains("insertAdjacentHTML"));
        assert!(!code.contains("document.write"));
    }

    #[test]
    fn printing_is_just_the_browsers_print_dialog() {
        assert_eq!(PRINT, "window.print()");
    }
}
