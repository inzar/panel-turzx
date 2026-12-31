// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecturas del PC: CPU, RAM, GPU, red, discos, volumen y lo que suena.
use image::{RgbImage, imageops::FilterType};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sesiones,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, s, w};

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

type Memoria = unsafe extern "system" fn(*mut c_void, i32, *mut i32) -> i32;
type Capacidad = unsafe extern "system" fn(*mut c_void, i32, *mut [i64; 34]) -> i32;

/// La GPU, con la librería del controlador AMD (ADL).
pub struct Radeon {
    consultar: Consultar,
    /// Lo ocupado, y los bytes que tiene en el primer número.
    memoria: Option<(Memoria, Capacidad)>,
    ctx: *mut c_void,
    indice: i32,
}

#[derive(Default)]
pub struct Gpu {
    pub uso: Option<f64>,
    pub temp: Option<f64>,
    pub mhz: Option<f64>,
    pub vatios: Option<f64>,
    pub ventilador: Option<f64>,
}

impl Radeon {
    pub fn new() -> Option<Self> {
        unsafe {
            let dll = LoadLibraryW(w!("atiadlxx.dll")).ok()?;
            let crear: Crear = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Main_Control_Create"))?);
            let contar: Contar = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Adapter_NumberOfAdapters_Get"))?);
            let consultar: Consultar = std::mem::transmute(GetProcAddress(dll, s!("ADL2_New_QueryPMLogData_Get"))?);
            let memoria = GetProcAddress(dll, s!("ADL2_Adapter_VRAMUsage_Get"))
                .zip(GetProcAddress(dll, s!("ADL2_Adapter_MemoryInfo_Get")))
                .map(|(m, c)| (std::mem::transmute::<_, Memoria>(m), std::mem::transmute::<_, Capacidad>(c)));
            let (mut ctx, mut n) = (std::ptr::null_mut(), 0);
            if crear(reservar, 1, &mut ctx) != 0 || contar(ctx, &mut n) != 0 {
                return None;
            }
            // La gráfica integrada no da temperatura "edge"; la dedicada sí
            (0..n).map(|indice| Radeon { consultar, memoria, ctx, indice }).find(|r| r.leer().temp.is_some_and(|t| t > 0.0))
        }
    }

    pub fn leer(&self) -> Gpu {
        let mut d = [0i32; 513]; // tamaño + 256 parejas (disponible, valor)
        if unsafe { (self.consultar)(self.ctx, self.indice, d.as_mut_ptr()) } != 0 {
            return Gpu::default();
        }
        // índices de ADLSensorType: INFO_ACTIVITY_GFX, TEMPERATURE_EDGE, CLK_GFXCLK, ASIC_POWER o BOARD_POWER, y FAN_PERCENTAGE
        let sensor = |s: usize| (d[1 + 2 * s] != 0).then(|| d[2 + 2 * s] as f64);
        Gpu { uso: sensor(19), temp: sensor(8), mhz: sensor(1), vatios: sensor(23).or(sensor(73)), ventilador: sensor(15) }
    }

    /// Parte ocupada de la memoria, en %.
    pub fn memoria(&self) -> Option<f64> {
        let (ocupada, capacidad) = self.memoria?;
        let (mut usada, mut c) = (0, [0; 34]); // ADLMemoryInfo: tamaño, 256 letras y ancho de banda
        let bien = unsafe { ocupada(self.ctx, self.indice, &mut usada) == 0 && capacidad(self.ctx, self.indice, &mut c) == 0 };
        let parte = |unidad: f64| 100.0 * usada as f64 * unidad / c[0] as f64;
        // según ADL son MB, pero la RX 9070 da páginas de 4 KB: en MB no cabrían en la tarjeta
        let mb = parte(1_048_576.0);
        (bien && c[0] > 0).then(|| if mb > 100.0 { parte(4096.0) } else { mb })
    }
}

/// Lo que publica LibreHardwareMonitor.
pub struct Sensores(serde_json::Value);

impl Sensores {
    /// None si no está abierto.
    pub fn leer() -> Option<Self> {
        let espera = Duration::from_millis(300);
        let mut c = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], 8085)), espera).ok()?;
        c.set_read_timeout(Some(espera)).ok()?;
        // HTTP/1.0 para que la respuesta no venga troceada
        c.write_all(b"GET /data.json HTTP/1.0\r\nHost: 127.0.0.1:8085\r\n\r\n").ok()?;
        let mut r = Vec::new();
        c.read_to_end(&mut r).ok()?;
        let cuerpo = r.windows(4).position(|v| v == b"\r\n\r\n")? + 4;
        Some(Sensores(serde_json::from_slice(&r[cuerpo..]).ok()?))
    }

    /// Un sensor de la CPU, por su tipo en inglés y su nombre.
    pub fn valor(&self, tipo: &str, nombre: &str) -> Option<f64> {
        fn buscar(nodo: &serde_json::Value, tipo: &str, nombre: &str) -> Option<f64> {
            if nodo["Text"] == nombre && nodo["SensorId"].as_str().is_some_and(|s| s.contains("cpu/") && s.contains(tipo)) {
                return nodo["Value"].as_str()?.split_whitespace().next()?.replace(',', ".").parse().ok();
            }
            nodo["Children"].as_array()?.iter().find_map(|n| buscar(n, tipo, nombre))
        }
        buscar(&self.0, tipo, nombre)
    }
}

/// Bytes por segundo entre una llamada y la siguiente.
#[derive(Default)]
pub struct Red {
    antes: Option<(Instant, u64, u64)>,
}

impl Red {
    /// Bajada y subida de todas las tarjetas de red de verdad, sin contar dos veces las virtuales.
    pub fn leer(&mut self) -> Option<(f64, f64)> {
        let mut tabla = std::ptr::null_mut();
        unsafe { GetIfTable2(&mut tabla) }.ok().ok()?;
        let filas = unsafe { std::slice::from_raw_parts((*tabla).Table.as_ptr(), (*tabla).NumEntries as usize) };
        let (mut baja, mut sube) = (0, 0);
        // el primer bit es HardwareInterface
        for f in filas.iter().filter(|f| f.InterfaceAndOperStatusFlags._bitfield & 1 == 1) {
            (baja, sube) = (baja + f.InOctets, sube + f.OutOctets);
        }
        unsafe { FreeMibTable(tabla as *const c_void) };
        let ahora = Instant::now();
        let (t, b, s) = self.antes.replace((ahora, baja, sube))?;
        let dt = (ahora - t).as_secs_f64();
        // al desconectar una tarjeta la suma baja
        (dt > 0.0).then(|| (baja.saturating_sub(b) as f64 / dt, sube.saturating_sub(s) as f64 / dt))
    }
}

/// Los discos fijos: 0 es A:, 2 es C:.
pub fn discos() -> impl Iterator<Item = u32> {
    let hay = unsafe { GetLogicalDrives() };
    (0..26).filter(move |&d| hay >> d & 1 == 1 && unsafe { GetDriveTypeW(&HSTRING::from(raiz((b'A' + d as u8) as char))) } == 3) // DRIVE_FIXED
}

fn raiz(letra: char) -> String {
    format!("{letra}:\\")
}

/// Parte ocupada, en %.
pub fn disco(letra: char) -> Option<f64> {
    let (mut total, mut libre) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(raiz(letra)), None, Some(&mut total), Some(&mut libre)) }.ok()?;
    (total > 0).then(|| 100.0 * (1.0 - libre as f64 / total as f64))
}

/// Hace falta una vez antes de volumen().
pub fn iniciar_com() {
    let _ = unsafe { CoIncrementMTAUsage() }; // si falla, el volumen sale como "—"
}

/// El de los altavoces, en %; 0 si están en silencio.
pub fn volumen() -> windows::core::Result<f64> {
    unsafe {
        let aparatos: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let v: IAudioEndpointVolume = aparatos.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        Ok(if v.GetMute()?.as_bool() { 0.0 } else { v.GetMasterVolumeLevelScalar()? as f64 * 100.0 })
    }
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
