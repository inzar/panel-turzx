// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecturas del PC: CPU, RAM, GPU, red, discos, volumen y lo que suena.
use image::{RgbImage, imageops::FilterType};
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Sesiones,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery};
use windows::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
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

pub struct Ram {
    pub uso: f64,
    /// En MB.
    pub usada: f64,
    pub libre: f64,
}

pub fn ram() -> Option<Ram> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    let mb = |b: u64| b as f64 / 1_048_576.0;
    Some(Ram { uso: m.dwMemoryLoad as f64, usada: mb(m.ullTotalPhys.saturating_sub(m.ullAvailPhys)), libre: mb(m.ullAvailPhys) })
}

/// La memoria instalada, en GB.
pub fn ram_instalada() -> Option<u64> {
    let mut kb = 0;
    unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.ok()?;
    Some(kb >> 20)
}

/// "Ryzen 7 7800X3D".
pub fn modelo_cpu() -> Option<String> {
    let (mut texto, mut n) = ([0u16; 128], 256);
    let clave = w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, clave, w!("ProcessorNameString"), RRF_RT_REG_SZ, None, Some(texto.as_mut_ptr().cast()), Some(&mut n)) }.ok().ok()?;
    Some(sin_adornos(&hasta_cero(&texto)))
}

/// La gráfica del monitor principal: "Radeon RX 9070 XT".
pub fn modelo_gpu() -> Option<String> {
    (0..).map_while(|i| {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        unsafe { EnumDisplayDevicesW(None, i, &mut d, 0) }.as_bool().then_some(d)
    })
    .find(|d| d.StateFlags.contains(DISPLAY_DEVICE_PRIMARY_DEVICE))
    .map(|d| sin_adornos(&hasta_cero(&d.DeviceString)))
}

fn hasta_cero(t: &[u16]) -> String {
    String::from_utf16_lossy(t.split(|c| *c == 0).next().unwrap_or_default())
}

/// Sin la marca ni lo que alarga el nombre, como en el programa original.
fn sin_adornos(nombre: &str) -> String {
    let mut n = nombre.replace("(R)", "").replace("(TM)", "");
    n.truncate(n.find(" @ ").or(n.find(" with ")).unwrap_or(n.len()));
    let sobra = |p: &str| ["AMD", "Intel", "NVIDIA", "CPU", "Processor"].contains(&p) || p.ends_with("-Core");
    n.split_whitespace().filter(|p| !sobra(p)).collect::<Vec<_>>().join(" ")
}

/// Solo los NVMe la dan sin ser administrador.
pub fn temperatura_disco(letra: char) -> Option<f64> {
    let disco = OpenOptions::new().access_mode(0).share_mode(3).open(format!("\\\\.\\{letra}:")).ok()?;
    // STORAGE_PROPERTY_QUERY con STORAGE_PROTOCOL_SPECIFIC_DATA: el informe de salud de NVMe, de 512 bytes
    let mut d = [0u8; 8 + 40 + 512];
    for (i, v) in [50u32, 0, 3, 2, 2, 0, 40, 512].into_iter().enumerate() {
        d[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    let (p, n, mut leidos) = (d.as_mut_ptr().cast::<c_void>(), d.len() as u32, 0);
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x2d1400;
    unsafe { DeviceIoControl(HANDLE(disco.as_raw_handle()), IOCTL_STORAGE_QUERY_PROPERTY, Some(p), n, Some(p), n, Some(&mut leidos), None) }.ok()?;
    let kelvin = u16::from_le_bytes([d[49], d[50]]);
    (leidos == n && kelvin > 0).then(|| kelvin as f64 - 273.0)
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
    /// Vueltas por minuto.
    pub vueltas: Option<f64>,
    pub voltios: Option<f64>,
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
        // índices de ADLSensorType: INFO_ACTIVITY_GFX, TEMPERATURE_EDGE, CLK_GFXCLK, ASIC_POWER o BOARD_POWER, FAN_PERCENTAGE,
        // FAN_RPM y GFX_VOLTAGE (en mV)
        let sensor = |s: usize| (d[1 + 2 * s] != 0).then(|| d[2 + 2 * s] as f64);
        Gpu { uso: sensor(19), temp: sensor(8), mhz: sensor(1), vatios: sensor(23).or(sensor(73)), ventilador: sensor(15), vueltas: sensor(14), voltios: sensor(21).map(|v| v / 1e3) }
    }

    /// Memoria ocupada: en % y en MB.
    pub fn memoria(&self) -> Option<(f64, f64)> {
        let (ocupada, capacidad) = self.memoria?;
        let (mut usada, mut c) = (0, [0; 34]); // ADLMemoryInfo: tamaño, 256 letras y ancho de banda
        let bien = unsafe { ocupada(self.ctx, self.indice, &mut usada) == 0 && capacidad(self.ctx, self.indice, &mut c) == 0 };
        let parte = |unidad: f64| 100.0 * usada as f64 * unidad / c[0] as f64;
        // según ADL son MB, pero la RX 9070 da páginas de 4 KB: en MB no cabrían en la tarjeta
        let mb = parte(1_048_576.0);
        let uso = if mb > 100.0 { parte(4096.0) } else { mb };
        (bien && c[0] > 0).then(|| (uso, uso / 100.0 * c[0] as f64 / 1_048_576.0))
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
        buscar(&self.0, &|id, n| n == nombre && id.contains("cpu/") && id.contains(tipo))
    }

    /// Vueltas por minuto del ventilador de la CPU; hay que activar la placa base en LibreHardwareMonitor.
    pub fn ventilador(&self) -> Option<f64> {
        let gira = |id: &str| id.contains("/lpc/") && id.contains("/fan/");
        // si la placa no les pone nombre, el primer conector suele ser el de la CPU
        buscar(&self.0, &|id, n| gira(id) && n.contains("CPU")).or_else(|| buscar(&self.0, &|id, _| gira(id)))
    }
}

impl Sensores {
    /// También de la placa base.
    pub fn bomba(&self) -> Option<f64> {
        buscar(&self.0, &|id, n| id.contains("/lpc/") && id.contains("/fan/") && n.contains("Pump"))
    }

    /// El que mide la placa base o, si no se ve, el que pide la CPU.
    pub fn voltaje(&self) -> Option<f64> {
        buscar(&self.0, &|id, n| id.contains("/lpc/") && id.contains("/voltage/") && n == "Vcore").or_else(|| self.valor("voltage", "Core #1 VID"))
    }
}

impl Sensores {
    /// La gráfica, y su memoria ocupada en % y en MB. Para las que no son AMD, que se leen sin LibreHardwareMonitor.
    pub fn gpu(&self) -> (Gpu, Option<(f64, f64)>) {
        // las dedicadas primero: un portátil puede tener también la integrada
        for marca in ["/gpu-nvidia/", "/gpu-intel/", "/gpu-amd/", "/gpu-intel-integrated/"] {
            let v = |tipo: &str, nombres: &[&str]| {
                nombres.iter().find_map(|&n| buscar(&self.0, &|id, t| id.starts_with(marca) && id.contains(tipo) && t.starts_with(n)))
            };
            let g = Gpu {
                uso: v("/load/", &["GPU Core", "D3D 3D"]),
                temp: v("/temperature/", &["GPU Core"]),
                mhz: v("/clock/", &["GPU Core"]),
                vatios: v("/power/", &["GPU Package", "GPU Power"]),
                ventilador: v("/control/", &["GPU Fan"]),
                vueltas: v("/fan/", &["GPU"]),
                voltios: v("/voltage/", &["GPU Core"]),
            };
            if g.uso.or(g.temp).is_some() {
                let mb = |n| v("data/", &[n]);
                let usada = mb("GPU Memory Used");
                return (g, usada.zip(mb("GPU Memory Total")).filter(|m| m.1 > 0.0).map(|(u, t)| (100.0 * u / t, u)));
            }
        }
        Default::default()
    }
}

/// Imágenes por segundo del juego que está delante o, si no, del último que ha dibujado. Los mide RivaTuner (RTSS).
pub fn fps_rivatuner() -> Option<f64> {
    unsafe {
        let m = OpenFileMappingW(FILE_MAP_READ.0, false, w!("RTSSSharedMemoryV2")).ok()?; // no existe si no está abierto
        let vista = MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(m);
        let base = vista.Value as *const u8;
        if base.is_null() {
            return None;
        }
        let mut zona = MEMORY_BASIC_INFORMATION::default();
        VirtualQuery(Some(base.cast()), &mut zona, size_of_val(&zona));
        // RivaTuner escribe a la vez, de ahí el volatile
        let leer = |p: usize| (p % 4 == 0 && p.checked_add(4)? <= zona.RegionSize).then(|| base.add(p).cast::<u32>().read_volatile());
        let mut delante = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut delante));
        let v = fps_de(&leer, delante, GetTickCount());
        let _ = UnmapViewOfFile(vista);
        v
    }
}

/// `leer` da el número de 32 bits que hay en esa posición de RTSS_SHARED_MEMORY, versión 2.
fn fps_de(leer: &dyn Fn(usize) -> Option<u32>, delante: u32, ahora: u32) -> Option<f64> {
    if leer(0)? != u32::from_be_bytes(*b"RTSS") || leer(4)? >> 16 != 2 {
        return None;
    }
    let (largo, inicio, cuantos) = (leer(8)? as usize, leer(12)? as usize, leer(16)?.min(4096) as usize);
    (0..cuantos)
        .filter_map(|i| {
            let e = inicio + i * largo; // proceso, nombre de 260 letras, avisos, desde, hasta e imágenes
            let (pid, t0, t1, n) = (leer(e)?, leer(e + 268)?, leer(e + 272)?, leer(e + 276)?);
            let hace = ahora.wrapping_sub(t1) as i32; // un juego cerrado o en pausa deja lo último que midió
            (pid != 0 && t0 != 0 && t1 > t0 && hace < 2000).then(|| ((pid == delante, t1), 1e3 * n as f64 / (t1 - t0) as f64))
        })
        .max_by_key(|v| v.0)
        .map(|v| v.1)
}

/// El primer sensor que cumpla, por su identificador y su nombre. Los GB, en MB.
fn buscar(nodo: &serde_json::Value, es: &dyn Fn(&str, &str) -> bool) -> Option<f64> {
    if nodo["SensorId"].as_str().is_some_and(|id| es(id, nodo["Text"].as_str().unwrap_or_default())) {
        let texto = nodo["Value"].as_str()?;
        let v: f64 = texto.split_whitespace().next()?.replace(',', ".").parse().ok()?;
        return Some(if texto.ends_with("GB") { v * 1024.0 } else { v });
    }
    nodo["Children"].as_array()?.iter().find_map(|n| buscar(n, es))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otras_graficas() {
        // nombres y unidades como los escribe LibreHardwareMonitor
        let s = |lista: &[(&str, &str, &str)]| {
            let hijos: Vec<_> = lista.iter().map(|(id, t, v)| serde_json::json!({ "SensorId": id, "Text": t, "Value": v, "Children": [] })).collect();
            Sensores(serde_json::json!({ "Text": "Sensor", "Children": hijos }))
        };
        let intel = ("/gpu-intel-integrated/x/load/0", "D3D 3D", "7,0 %");
        let (g, m) = s(&[
            intel, ("/gpu-nvidia/0/temperature/0", "GPU Core", "55,0 °C"), ("/gpu-nvidia/0/clock/0", "GPU Core", "2520,0 MHz"),
            ("/gpu-nvidia/0/load/3", "GPU Power", "61,0 %"), ("/gpu-nvidia/0/load/0", "GPU Core", "42,0 %"), ("/gpu-nvidia/0/power/0", "GPU Package", "180,5 W"),
            ("/gpu-nvidia/0/fan/1", "GPU Fan 1", "1200 RPM"), ("/gpu-nvidia/0/control/1", "GPU Fan 1", "38,0 %"),
            ("/gpu-nvidia/0/data/1", "GPU Memory Used", "3,0 GB"), ("/gpu-nvidia/0/smalldata/2", "GPU Memory Total", "12288,0 MB"),
        ])
        .gpu();
        assert_eq!((g.uso, g.temp, g.mhz, g.vatios), (Some(42.0), Some(55.0), Some(2520.0), Some(180.5)));
        assert_eq!((g.vueltas, g.ventilador, g.voltios, m), (Some(1200.0), Some(38.0), None, Some((25.0, 3072.0))));
        let (g, m) = s(&[intel]).gpu();
        assert_eq!((g.uso, g.temp, m), (Some(7.0), None, None));
        assert!(s(&[]).gpu().0.uso.is_none());
    }

    #[test]
    fn imagenes_por_segundo() {
        let mut m = vec![0u32; 300];
        m[..5].copy_from_slice(&[0x52545353, 0x20015, 284, 64, 3]);
        for (i, (pid, t0, t1, n)) in [(7, 9000, 10_000, 144), (8, 9500, 10_500, 60), (9, 1000, 2000, 30)].into_iter().enumerate() {
            let e = 16 + i * 71;
            (m[e], m[e + 67], m[e + 68], m[e + 69]) = (pid, t0, t1, n);
        }
        let de = |m: &[u32], delante, ahora| fps_de(&|p| m.get(p / 4).copied(), delante, ahora);
        assert_eq!(de(&m, 7, 10_600), Some(144.0));
        assert_eq!(de(&m, 9, 10_600), Some(60.0)); // el de delante está parado: el último que dibujó
        assert_eq!(de(&m, 7, 60_000), None);
        assert_eq!(de(&m[..20], 7, 10_600), None); // cortado
        m[0] = 0xDEAD;
        assert_eq!(de(&m, 7, 10_600), None);
        fps_rivatuner(); // sin RivaTuner no falla
    }

    #[test]
    fn nombres_y_ventiladores() {
        assert_eq!(sin_adornos("AMD Ryzen 7 7800X3D 8-Core Processor           "), "Ryzen 7 7800X3D");
        assert_eq!(sin_adornos("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Core i7-9700K");
        assert_eq!(sin_adornos("AMD Ryzen 7 7735H with Radeon Graphics"), "Ryzen 7 7735H");
        let s = |nombre: &str| {
            let fan = |i: u32, t: &str, v: &str| serde_json::json!({ "Text": t, "SensorId": format!("/lpc/nct6799d/0/fan/{i}"), "Value": v, "Children": [] });
            let cpu = serde_json::json!({ "Text": "Package", "SensorId": "/amdcpu/0/power/0", "Value": "27,9 W", "Children": [] });
            Sensores(serde_json::json!({ "Text": "Sensor", "Children": [cpu, fan(0, "Fan #1", "800 RPM"), fan(1, nombre, "1200 RPM")] }))
        };
        assert_eq!((s("CPU Fan").ventilador(), s("Fan #2").ventilador()), (Some(1200.0), Some(800.0)));
        assert_eq!((s("Pump Fan #1").bomba(), s("CPU Fan").bomba(), s("x").voltaje()), (Some(1200.0), None, None));
        assert_eq!((s("x").valor("power", "Package"), s("x").valor("clock", "Package")), (Some(27.9), None));
    }
}
