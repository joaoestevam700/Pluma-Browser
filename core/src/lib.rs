//! Núcleo do Pluma: tudo o que não depende do Windows.
//!
//! Só usa a biblioteca padrão do Rust, então compila e é testado em qualquer sistema.

pub mod adblock;
pub mod browser;
pub mod defaults;
pub mod downloads;
pub mod extensions;
pub mod import;
pub mod instance;
pub mod jsonread;
pub mod lists;
pub mod picker;
pub mod shield;
pub mod shortcuts;
pub mod store;
pub mod text;
pub mod url;
pub mod zoom;
