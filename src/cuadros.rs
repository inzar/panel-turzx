// SPDX-License-Identifier: GPL-3.0-or-later
//! Imágenes por segundo del juego que está delante, contando las que Windows apunta (ETW), como PresentMon.
//! No toca el juego. Hace falta estar en el grupo "Usuarios del registro de rendimiento" o ser administrador.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{GUID, PCWSTR, PWSTR, w};

const SESION: PCWSTR = w!("PanelTurzxFPS");
/// Quién apunta y el número de su aviso "empieza a presentar una imagen".
const DXGI: (GUID, u16) = (GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9), 42);
const D3D9: (GUID, u16) = (GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9), 1);
/// Un segundo, en las unidades de Windows (100 ns).
const SEGUNDO: i64 = 10_000_000;

/// Cuándo presentó imágenes cada programa, solo en su último segundo.
// shortcut: vale DirectX 9 a 12; para Vulkan y OpenGL hay que contar en el núcleo de Windows, o abrir RivaTuner
static VISTOS: LazyLock<Mutex<HashMap<u32, VecDeque<i64>>>> = LazyLock::new(Default::default);
static EN_MARCHA: AtomicBool = AtomicBool::new(false);

/// None si lo de delante no dibuja, o si falta el permiso. La primera vez pone a Windows a apuntar.
pub fn leer() -> Option<f64> {
    if !EN_MARCHA.swap(true, Relaxed) {
        std::thread::spawn(|| {
            if escuchar() {
                EN_MARCHA.store(false, Relaxed); // alguien cerró la sesión: se abre otra
            } // sin permiso no se insiste
        });
    }
    let mut delante = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut delante)) };
    // de 1601, donde empieza a contar Windows, a 1970
    let ahora = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos() as i64 / 100 + 11_644_473_600 * SEGUNDO;
    let mut vistos = VISTOS.lock().unwrap();
    vistos.retain(|_, t| t.back().is_some_and(|u| ahora - u < 3 * SEGUNDO)); // llegan por tandas, una por segundo
    por_segundo(vistos.get(&delante)?)
}

fn por_segundo(t: &VecDeque<i64>) -> Option<f64> {
    let dura = t.back()? - t.front()?;
    (dura > 0).then(|| (t.len() - 1) as f64 * SEGUNDO as f64 / dura as f64)
}

fn anotar(t: &mut VecDeque<i64>, hora: i64) {
    t.push_back(hora);
    while t.front().is_some_and(|u| hora - u > SEGUNDO) {
        t.pop_front();
    }
}

unsafe extern "system" fn aviso(e: *mut EVENT_RECORD) {
    let e = unsafe { &*e };
    let c = &e.EventHeader;
    if ![DXGI, D3D9].contains(&(c.ProviderId, c.EventDescriptor.Id)) {
        return;
    }
    // detrás del puntero, las opciones; 1 = solo pregunta si podría dibujar
    if c.ProviderId == DXGI.0 && e.UserDataLength >= 12 && unsafe { e.UserData.cast::<u32>().add(2).read_unaligned() } & 1 != 0 {
        return;
    }
    anotar(VISTOS.lock().unwrap().entry(c.ProcessId).or_default(), c.TimeStamp);
}

#[repr(C)]
struct Propiedades {
    p: EVENT_TRACE_PROPERTIES,
    nombre: [u16; 64],
}

fn propiedades() -> Propiedades {
    let mut s = Propiedades { p: Default::default(), nombre: [0; 64] };
    s.p.Wnode.BufferSize = size_of::<Propiedades>() as u32;
    s.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    s.p.Wnode.ClientContext = 1; // el reloj preciso
    s.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    s.p.FlushTimer = 1;
    s.p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    s
}

/// Al salir. Si el programa se cierra a la fuerza queda abierta, y la cierra el siguiente arranque.
pub fn parar() {
    let mut s = propiedades();
    let _ = unsafe { ControlTraceW(Default::default(), SESION, (&raw mut s).cast(), EVENT_TRACE_CONTROL_STOP) };
}

/// Apunta hasta que se cierre la sesión. false si no se pudo empezar.
fn escuchar() -> bool {
    parar();
    unsafe {
        let (mut sesion, mut s) = (CONTROLTRACE_HANDLE::default(), propiedades());
        if StartTraceW(&mut sesion, SESION, (&raw mut s).cast()) != ERROR_SUCCESS {
            return false;
        }
        for (quien, numero) in [DXGI, D3D9] {
            let solo = [1u16, 1, numero]; // EVENT_FILTER_EVENT_ID: incluir, cuántos y cuáles
            let mut filtro = EVENT_FILTER_DESCRIPTOR { Ptr: solo.as_ptr() as u64, Size: size_of_val(&solo) as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
            let p = ENABLE_TRACE_PARAMETERS { Version: ENABLE_TRACE_PARAMETERS_VERSION_2, EnableFilterDesc: &mut filtro, FilterDescCount: 1, ..Default::default() };
            let _ = EnableTraceEx2(sesion, &quien, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, 4, 0, 0, 0, Some(&p));
        }
        let mut origen = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(SESION.0 as _), ..Default::default() };
        origen.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        origen.Anonymous2.EventRecordCallback = Some(aviso);
        let lector = OpenTraceW(&mut origen);
        if lector.Value == u64::MAX {
            parar();
            return false;
        }
        let _ = ProcessTrace(&[lector], None, None);
        let _ = CloseTrace(lector);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuenta_el_ultimo_segundo() {
        let mut t = VecDeque::new();
        assert_eq!(por_segundo(&t), None);
        anotar(&mut t, 5);
        assert_eq!(por_segundo(&t), None); // una sola imagen no dice nada
        (0..300).for_each(|i| anotar(&mut t, 100 * SEGUNDO + i * SEGUNDO / 100)); // 3 s a 100, tras una pausa
        assert_eq!((t.len(), por_segundo(&t)), (101, Some(100.0)));
    }

    /// Con un juego delante: cargo test los_de_verdad -- --ignored --nocapture. Le quita la sesión al programa un momento.
    #[test]
    #[ignore]
    fn los_de_verdad() {
        for _ in 0..8 {
            println!("{:?}, programas {}", leer(), VISTOS.lock().unwrap().len());
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        parar();
    }
}
