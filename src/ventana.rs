// SPDX-License-Identifier: GPL-3.0-or-later
//! Lista de ventanas abiertas y captura de una de ellas.
use image::{RgbImage, imageops};
use std::ffi::c_void;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
use windows::core::{BOOL, Interface, Result, factory};

/// Las de otros escritorios y las apps en suspenso dicen que se ven.
fn oculta(hwnd: HWND) -> bool {
    let mut v = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut v as *mut u32 as *mut c_void, 4) };
    v != 0
}

pub fn ventanas() -> Result<Vec<(HWND, String)>> {
    unsafe extern "system" fn cada(hwnd: HWND, lista: LPARAM) -> BOOL {
        let mut texto = [0; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut texto) } as usize;
        if n > 0 && unsafe { IsWindowVisible(hwnd) }.as_bool() && !oculta(hwnd) {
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
fn encajar(w: i32, h: i32, (ancho, alto): (i32, i32)) -> (i32, i32, i32, i32) {
    let escala = (ancho as f64 / w as f64).min(alto as f64 / h as f64);
    let (w, h) = ((w as f64 * escala).round().max(1.0) as i32, (h as f64 * escala).round().max(1.0) as i32);
    ((ancho - w) / 2, (alto - h) / 2, w, h)
}

const FORMATO: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Copia de una ventana, aunque otra la tape. La hace Windows sin pedirle nada a la ventana: con PrintWindow, saltaba.
pub struct Captura {
    d3d: ID3D11Device,
    contexto: ID3D11DeviceContext,
    aparato: IDirect3DDevice,
    imagenes: Direct3D11CaptureFramePool,
    sesion: GraphicsCaptureSession,
    tam: SizeInt32,
}

impl Captura {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            CoIncrementMTAUsage()?;
            let (mut d3d, mut contexto) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, Some(&mut contexto))?;
            let (d3d, contexto): (ID3D11Device, ID3D11DeviceContext) = (d3d.unwrap(), contexto.unwrap()); // sin error, vienen
            let aparato: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&d3d.cast::<IDXGIDevice>()?)?.cast()?;
            let ventana: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
            let tam = ventana.Size()?;
            let imagenes = Direct3D11CaptureFramePool::CreateFreeThreaded(&aparato, FORMATO, 2, tam)?;
            let sesion = imagenes.CreateCaptureSession(&ventana)?;
            let _ = sesion.SetIsCursorCaptureEnabled(false);
            let _ = sesion.SetIsBorderRequired(false); // Windows 10 no puede quitar el marco amarillo
            sesion.StartCapture()?;
            Ok(Captura { d3d, contexto, aparato, imagenes, sesion, tam })
        }
    }

    /// La ventana, sin lo que ocupa la `barra` de arriba, encajada en ese tamaño. None si no ha cambiado desde la última vez.
    pub fn imagen(&mut self, tam: (u32, u32), barra: u32) -> Result<Option<RgbImage>> {
        let mut ultima = None;
        while let Ok(c) = self.imagenes.TryGetNextFrame() {
            ultima = Some(c);
        }
        let Some(cuadro) = ultima else { return Ok(None) };
        let nuevo = cuadro.ContentSize()?;
        if nuevo != self.tam && nuevo.Width > 0 && nuevo.Height > 0 {
            self.tam = nuevo;
            drop(cuadro);
            self.imagenes.Recreate(&self.aparato, FORMATO, 2, nuevo)?;
            return Ok(None); // la siguiente ya viene con el tamaño nuevo
        }
        let entera = unsafe {
            let textura: ID3D11Texture2D = cuadro.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            textura.GetDesc(&mut d);
            // otra igual, que la CPU pueda leer
            (d.Usage, d.BindFlags, d.CPUAccessFlags, d.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
            let mut copia = None;
            self.d3d.CreateTexture2D(&d, None, Some(&mut copia))?;
            let copia = copia.unwrap();
            self.contexto.CopyResource(&copia, &textura);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.contexto.Map(&copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let barra = barra.min(d.Height - 1);
            let bgrx = std::slice::from_raw_parts(m.pData as *const u8, (m.RowPitch * d.Height) as usize);
            let filas = bgrx.chunks_exact(m.RowPitch as usize).skip(barra as usize);
            let rgb = filas.flat_map(|f| f[..d.Width as usize * 4].chunks_exact(4)).flat_map(|p| [p[2], p[1], p[0]]).collect();
            self.contexto.Unmap(&copia, 0);
            RgbImage::from_raw(d.Width, d.Height - barra, rgb).unwrap()
        };
        let (x, y, w, h) = encajar(entera.width() as i32, entera.height() as i32, (tam.0 as i32, tam.1 as i32));
        let (w, h) = (w as u32, h as u32);
        let chica = if w < entera.width() { imageops::thumbnail(&entera, w, h) } else { imageops::resize(&entera, w, h, imageops::FilterType::Triangle) };
        let mut img = RgbImage::new(tam.0, tam.1);
        imageops::replace(&mut img, &chica, x as i64, y as i64);
        Ok(Some(img))
    }
}

impl Drop for Captura {
    fn drop(&mut self) {
        let _ = (self.sesion.Close(), self.imagenes.Close());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encaja_sin_deformar() {
        assert_eq!(encajar(1920, 1080, (1920, 480)), (533, 0, 853, 480));
        assert_eq!(encajar(3840, 480, (1920, 480)), (0, 120, 1920, 240));
        assert_eq!(encajar(960, 240, (1920, 480)), (0, 0, 1920, 480));
        assert_eq!(encajar(960, 960, (480, 1920)), (0, 720, 480, 480));
    }
}
