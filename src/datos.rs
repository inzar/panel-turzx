// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecturas del PC: CPU, RAM, GPU, temperaturas y lo que suena.
use image::{RgbImage, imageops::FilterType};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sesiones,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{s, w};

/// Uso de CPU entre una llamada y la siguiente.
#[derive(Default)]
pub struct Cpu {
    libre: u64,
    total: u64,
}

impl Cpu {
    pub fn leer(&mut self) -> Option<f64> {
        let mut t = [FILETIME::default(); 3];
        let [l, k, u] = &mut t;
        unsafe { GetSystemTimes(Some(l), Some(k), Some(u)) }.ok()?;
        let [libre, nucleo, usuario] = t.map(|f| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64);
        let total = nucleo + usuario; // el tiempo de núcleo ya incluye el libre
        let (dl, dt) = (libre.saturating_sub(self.libre), total.saturating_sub(self.total));
        (self.libre, self.total) = (libre, total);
        (dt > 0).then(|| 100.0 * (1.0 - dl as f64 / dt as f64).max(0.0))
    }
}

pub fn ram() -> Option<f64> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some(m.dwMemoryLoad as f64)
}

unsafe extern "C" {
    fn malloc(n: usize) -> *mut c_void;
}
extern "system" fn reservar(n: i32) -> *mut c_void {
    unsafe { malloc(n as usize) }
}

type Crear = unsafe extern "system" fn(extern "system" fn(i32) -> *mut c_void, i32, *mut *mut c_void) -> i32;
type Contar = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
type Consultar = unsafe extern "system" fn(*mut c_void, i32, *mut i32) -> i32;

/// Uso y temperatura de la GPU con la librería del controlador AMD (ADL).
pub struct Radeon {
    consultar: Consultar,
    ctx: *mut c_void,
    indice: i32,
}

impl Radeon {
    pub fn new() -> Option<Self> {
        unsafe {
            let dll = LoadLibraryW(w!("atiadlxx.dll")).ok()?;
            let crear: Crear = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Main_Control_Create"))?);
            let contar: Contar = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Adapter_NumberOfAdapters_Get"))?);
            let consultar: Consultar = std::mem::transmute(GetProcAddress(dll, s!("ADL2_New_QueryPMLogData_Get"))?);
            let (mut ctx, mut n) = (std::ptr::null_mut(), 0);
            if crear(reservar, 1, &mut ctx) != 0 || contar(ctx, &mut n) != 0 {
                return None;
            }
            // La gráfica integrada no da temperatura "edge"; la dedicada sí
            (0..n).map(|indice| Radeon { consultar, ctx, indice }).find(|r| r.leer().1.is_some_and(|t| t > 0.0))
        }
    }

    /// Uso (%) y temperatura (°C).
    pub fn leer(&self) -> (Option<f64>, Option<f64>) {
        let mut d = [0i32; 513]; // tamaño + 256 parejas (disponible, valor)
        if unsafe { (self.consultar)(self.ctx, self.indice, d.as_mut_ptr()) } != 0 {
            return (None, None);
        }
        // índices ADL_PMLOG_INFO_ACTIVITY_GFX y ADL_PMLOG_TEMPERATURE_EDGE
        let sensor = |s: usize| (d[1 + 2 * s] != 0).then(|| d[2 + 2 * s] as f64);
        (sensor(19), sensor(8))
    }
}

/// Temperatura Tctl/Tdie que publica LibreHardwareMonitor, o None si no está abierto.
pub fn temp_cpu() -> Option<f64> {
    let espera = Duration::from_millis(300);
    let mut c = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], 8085)), espera).ok()?;
    c.set_read_timeout(Some(espera)).ok()?;
    // HTTP/1.0 para que la respuesta no venga troceada
    c.write_all(b"GET /data.json HTTP/1.0\r\nHost: 127.0.0.1:8085\r\n\r\n").ok()?;
    let mut r = Vec::new();
    c.read_to_end(&mut r).ok()?;
    let cuerpo = r.windows(4).position(|v| v == b"\r\n\r\n")? + 4;
    buscar_temp(&serde_json::from_slice(&r[cuerpo..]).ok()?)
}

fn buscar_temp(nodo: &serde_json::Value) -> Option<f64> {
    if nodo["Text"] == "Core (Tctl/Tdie)" && nodo["SensorId"].as_str().is_some_and(|s| s.contains("/temperature/")) {
        return nodo["Value"].as_str()?.split_whitespace().next()?.replace(',', ".").parse().ok();
    }
    nodo["Children"].as_array()?.iter().find_map(buscar_temp)
}

pub struct Musica {
    pub titulo: String,
    pub artista: String,
    pub caratula: Option<RgbImage>,
    pub suena: bool,
    pub pos: f64,
    pub total: f64,
    pub leido: i64, // décimas de microsegundo desde 1601
}

impl Musica {
    pub fn posicion(&self) -> f64 {
        let mut pos = self.pos;
        if self.suena {
            let ahora = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
            pos += ahora + 11_644_473_600.0 - self.leido as f64 / 1e7;
        }
        pos.clamp(0.0, self.total.max(0.0))
    }
}

fn caratula(imagen: IRandomAccessStreamReference) -> Option<RgbImage> {
    let bytes = (|| {
        let flujo = imagen.OpenReadAsync()?.join()?;
        let n = flujo.Size()? as u32;
        let leido = flujo.ReadAsync(&Buffer::Create(n)?, n, InputStreamOptions::ReadAhead)?.join()?;
        let mut bytes = vec![0; leido.Length()? as usize];
        DataReader::FromBuffer(&leido)?.ReadBytes(&mut bytes)?;
        windows::core::Result::Ok(bytes)
    })();
    let img = image::load_from_memory(&bytes.ok()?).ok()?;
    Some(img.resize_to_fill(340, 340, FilterType::CatmullRom).into_rgb8())
}

/// Error si no hay nada, o si el reproductor se cerró a mitad de lectura.
pub fn que_suena(gestor: &Sesiones) -> windows::core::Result<Musica> {
    let s = gestor.GetCurrentSession()?;
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let t = s.GetTimelineProperties()?;
    Ok(Musica {
        titulo: p.Title()?.to_string_lossy(),
        artista: p.Artist()?.to_string_lossy(),
        caratula: p.Thumbnail().ok().and_then(caratula),
        suena: s.GetPlaybackInfo()?.PlaybackStatus()? == Estado::Playing,
        pos: t.Position()?.Duration as f64 / 1e7,
        total: t.EndTime()?.Duration as f64 / 1e7,
        leido: t.LastUpdatedTime()?.UniversalTime,
    })
}
