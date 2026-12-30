// SPDX-License-Identifier: GPL-3.0-or-later
//! Lista de ventanas abiertas y captura de una de ellas.
use crate::pantalla::{ALTO, ANCHO};
use image::RgbImage;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsIconic, IsWindow, IsWindowVisible};
use windows::core::BOOL;

fn atributo<T: Default>(hwnd: HWND, cual: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE) -> T {
    let mut v = T::default();
    // si falla queda el valor por defecto: no oculta, o rectángulo vacío
    let _ = unsafe { DwmGetWindowAttribute(hwnd, cual, &mut v as *mut T as *mut c_void, size_of::<T>() as u32) };
    v
}

pub fn ventanas() -> windows::core::Result<Vec<(HWND, String)>> {
    unsafe extern "system" fn cada(hwnd: HWND, lista: LPARAM) -> BOOL {
        let mut texto = [0; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut texto) } as usize;
        if n > 0 && unsafe { IsWindowVisible(hwnd) }.as_bool() && atributo::<u32>(hwnd, DWMWA_CLOAKED) == 0 {
            let lista = unsafe { &mut *(lista.0 as *mut Vec<(HWND, String)>) };
            lista.push((hwnd, String::from_utf16_lossy(&texto[..n])));
        }
        true.into()
    }
    let mut lista = Vec::new();
    unsafe { EnumWindows(Some(cada), LPARAM(&mut lista as *mut _ as isize)) }?;
    Ok(lista)
}

/// x, y, ancho y alto para centrar una ventana de w x h en la pantalla sin deformarla.
fn encajar(w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (ancho, alto) = (ANCHO as i32, ALTO as i32);
    let escala = (ancho as f64 / w as f64).min(alto as f64 / h as f64);
    let (w, h) = ((w as f64 * escala).round().max(1.0) as i32, (h as f64 * escala).round().max(1.0) as i32);
    ((ancho - w) / 2, (alto - h) / 2, w, h)
}

/// Imagen de 1920x480 donde Windows copia y escala lo que se ve. Vive hasta que acaba el programa.
pub struct Lienzo {
    escritorio: HDC,
    dc: HDC,
    bits: *mut u8,
}

impl Lienzo {
    pub fn new() -> windows::core::Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ANCHO as i32,
                biHeight: -(ALTO as i32), // negativo: la primera fila es la de arriba
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let escritorio = GetDC(None);
            let dc = CreateCompatibleDC(Some(escritorio));
            let mut bits = std::ptr::null_mut();
            let mapa = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            SelectObject(dc, mapa.into());
            SetStretchBltMode(dc, HALFTONE);
            Ok(Lienzo { escritorio, dc, bits: bits.cast() })
        }
    }

    /// La ventana encajada en 1920x480, o None si está minimizada o cerrada.
    pub fn capturar(&self, hwnd: HWND) -> Option<RgbImage> {
        if unsafe { !IsWindow(Some(hwnd)).as_bool() || IsIconic(hwnd).as_bool() } {
            return None;
        }
        let r: RECT = atributo(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let (x, y, ancho, alto) = encajar(w, h);
        // shortcut: copia lo que se ve en esa zona, así que una ventana encima también sale;
        // usar Windows Graphics Capture si hace falta copiar ventanas tapadas
        let bgrx = unsafe {
            PatBlt(self.dc, 0, 0, ANCHO as i32, ALTO as i32, BLACKNESS).ok().ok()?;
            StretchBlt(self.dc, x, y, ancho, alto, Some(self.escritorio), r.left, r.top, w, h, SRCCOPY).ok().ok()?;
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (ANCHO * ALTO * 4) as usize)
        };
        RgbImage::from_raw(ANCHO, ALTO, bgrx.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encaja_sin_deformar() {
        assert_eq!(encajar(1920, 1080), (533, 0, 853, 480));
        assert_eq!(encajar(3840, 480), (0, 120, 1920, 240));
        assert_eq!(encajar(960, 240), (0, 0, 1920, 480));
    }
}
