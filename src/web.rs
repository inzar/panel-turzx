// SPDX-License-Identifier: GPL-3.0-or-later
//! Una página web en la pantalla: se abre en una ventana de Edge, aparte de las del usuario, y se copia.
use crate::diseno;
use crate::icono::{self, Pedido};
use panel_turzx::idioma::tr;
use panel_turzx::ventana::ventanas;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};

const DIRECCION: &str = "web";
/// La ventana que se abrió; 0 = ninguna.
static ABIERTA: AtomicIsize = AtomicIsize::new(0);

pub fn direccion() -> String {
    diseno::leer_texto(DIRECCION)
}

/// Solo páginas de internet: ni archivos del PC ni opciones de Edge.
fn arreglar(escrito: &str) -> Option<String> {
    let t = escrito.trim();
    let completa = if t.contains("://") { t.into() } else { format!("https://{t}") };
    let resto = completa.strip_prefix("https://").or(completa.strip_prefix("http://"))?;
    (resto.starts_with(char::is_alphanumeric) && !completa.contains(char::is_whitespace)).then_some(completa)
}

fn edge() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"].iter().find_map(|v| {
        let e = PathBuf::from(std::env::var_os(v)?).join("Microsoft/Edge/Application/msedge.exe");
        e.is_file().then_some(e)
    })
}

/// La abre y la pone en la pantalla cuando aparece.
pub fn abrir(escrito: &str) {
    let Some(d) = arreglar(escrito) else {
        return icono::avisar(tr("Escribe la dirección de una página web, como example.com", "Type the address of a web page, like example.com"));
    };
    let Some(edge) = edge() else { return icono::avisar(tr("Para ver páginas web hace falta Microsoft Edge.", "Microsoft Edge is needed to show web pages.")) };
    icono::avisar_si(diseno::apuntar(DIRECCION, Some(d.clone().into())));
    cerrar(0); // dos a la vez compartirían proceso y no se sabría cuál es la nueva
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        let hijo = Command::new(edge)
            .arg(format!("--app={d}"))
            .arg(format!("--user-data-dir={}", diseno::carpeta().join("web").display()))
            // para que se siga moviendo aunque otra ventana la tape
            .args(["--disable-features=CalculateNativeWinOcclusion", "--disable-backgrounding-occluded-windows"])
            .args(["--disable-extensions", "--no-first-run", "--no-default-browser-check", "--window-size=1920,512", "--window-position=0,0"])
            .spawn();
        let hijo = match hijo {
            Ok(h) => h,
            Err(e) => return icono::avisar(&e.to_string()),
        };
        for _ in 0..75 {
            std::thread::sleep(Duration::from_millis(200));
            // los avisos que abre Edge, como el de traducir, tienen dueña
            let principal = |h: HWND| proceso(h) == hijo.id() && unsafe { GetWindow(h, GW_OWNER) }.is_err();
            if let Some((h, _)) = ventanas().unwrap_or_default().into_iter().find(|v| principal(v.0)) {
                ABIERTA.store(h.0 as isize, Relaxed);
                return icono::pedir(Pedido::Clonar(h.0 as isize));
            }
        }
        icono::avisar(tr("La página no se ha abierto. Vuelve a probar.", "The page did not open. Try again."));
    });
}

fn proceso(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}

/// Cierra la página al pasar a ver otra cosa.
pub fn cerrar(se_ve: isize) {
    let h = ABIERTA.load(Relaxed);
    if h != 0 && h != se_ve {
        ABIERTA.store(0, Relaxed);
        let edge = proceso(HWND(h as _)); // 0 si ya la cerró el usuario
        // también las que haya abierto ella
        for (v, _) in ventanas().unwrap_or_default().into_iter().filter(|v| edge != 0 && proceso(v.0) == edge) {
            let _ = unsafe { PostMessageW(Some(v), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// Lo que ocupa arriba su barra de título, que no se copia. En las demás ventanas, nada.
pub fn barra(h: HWND) -> u32 {
    // shortcut: medida a ojo en Edge 159; cambiarla si se ve un resto de la barra
    if h.0 as isize == ABIERTA.load(Relaxed) { 32 * unsafe { GetDpiForWindow(h) } / 96 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones() {
        assert_eq!(arreglar(" example.com/a?b=c ").as_deref(), Some("https://example.com/a?b=c"));
        assert_eq!(arreglar("http://192.168.1.5:8123").as_deref(), Some("http://192.168.1.5:8123"));
        for mala in ["", "file:///C:/x", "a b", "https://", "-x", "javascript://a"] {
            assert_eq!(arreglar(mala), None, "{mala}");
        }
    }
}
