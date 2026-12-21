//! Núcleo do Pluma: tudo o que não depende do Windows.
//!
//! Só usa a biblioteca padrão do Rust, então compila e é testado em qualquer sistema.

pub mod adblock;
pub mod browser;
pub mod downloads;
pub mod import;
pub mod jsonread;
pub mod lists;
pub mod shield;
pub mod shortcuts;
pub mod store;
pub mod text;
pub mod url;
pub mod zoom;
