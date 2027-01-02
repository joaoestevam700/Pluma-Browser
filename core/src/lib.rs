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
pub mod mobile;
pub mod picker;
pub mod pip;
pub mod reader;
pub mod privacy;
pub mod shield;
pub mod shortcuts;
pub mod store;
pub mod text;
pub mod translate;
pub mod update;
pub mod url;
pub mod zoom;
