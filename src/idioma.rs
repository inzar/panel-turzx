// SPDX-License-Identifier: GPL-3.0-or-later
//! Textos en español o en inglés, según el idioma de Windows.
use std::sync::OnceLock;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// PANEL_TURZX_IDIOMA=es o en manda sobre el idioma de Windows.
pub fn espanol() -> bool {
    static ESPANOL: OnceLock<bool> = OnceLock::new();
    *ESPANOL.get_or_init(|| match std::env::var("PANEL_TURZX_IDIOMA") {
        Ok(v) => v == "es",
        Err(_) => (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x0a, // el resto es el país
    })
}

pub fn tr<T>(es: T, en: T) -> T {
    if espanol() { es } else { en }
}

/// Como format!, con el texto en español y en inglés.
#[macro_export]
macro_rules! trf {
    ($es:literal, $en:literal $($resto:tt)*) => {
        if $crate::idioma::espanol() { format!($es $($resto)*) } else { format!($en $($resto)*) }
    };
}
