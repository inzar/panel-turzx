// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana con todas las opciones y una vista previa. Nada cambia en la pantalla hasta pulsar Aplicar.
use crate::brillo::{self, Brillo, NIVELES};
use crate::diseno::{self, Diseno};
use crate::icono::{self, Pedido};
use crate::recorte::{escala_windows, hijo, volcar};
use crate::tema::{self, Tema};
use crate::{Previa, datos, medidas, tiempo, web};
use image::{Rgb, RgbImage, imageops};
use panel_turzx::idioma::tr;
use panel_turzx::trf;
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const LISTA: i32 = 100;
const ANADIR: i32 = 101;
const BORRAR: i32 = 102;
const BORRAR_TODOS: i32 = 103;
const RECUADROS: i32 = 104;
const POSTURA: i32 = 105;
const AVISO: i32 = 106;
const PARAR: i32 = 107;
const ANADIR_TEMA: i32 = 108;
const UBICACION: i32 = 109;
const ENCIMA: i32 = 110;
/// Casillas de las cajas, en el orden de diseno::nombres().
const VER: i32 = 111;
const NIVEL: i32 = 120;
const APAGAR: i32 = 121;
const DESDE: i32 = 122;
const HASTA: i32 = 123;
const CIUDAD: i32 = 124;
const DISCO: i32 = 125;
const WEB: i32 = 126;
const ABRIR_WEB: i32 = 127;
/// Más el número del dato.
const MEDIDA: i32 = 200;

/// Reloj que mueve el dibujo del tiempo.
const ANIMAR: usize = 2;
/// Lo que ocupan los controles, y los márgenes, sin contar la escala de Windows.
const CONTROLES: (i32, i32) = (960, 436);
const MARGEN: i32 = 16;
/// SS_CENTER, que el crate windows trae en otro módulo.
const CENTRADO: u32 = 1;

/// Lo que no depende de qué se está viendo.
#[derive(Clone, PartialEq)]
struct General {
    /// Ruta del vídeo o nombre del tema; None = el panel.
    que: Option<String>,
    vistos: u64,
    encima: bool,
    brillo: Brillo,
    /// La del tiempo que hace.
    ciudad: String,
    /// 2 es C:.
    disco: u32,
}

impl General {
    fn real() -> Self {
        let que = icono::ESTADO.lock().unwrap().actual.clone();
        General { que, vistos: medidas::VISTOS.load(Relaxed), encima: icono::DATOS.load(Relaxed), brillo: brillo::actual(), ciudad: tiempo::ciudad(), disco: medidas::DISCO.load(Relaxed) }
    }
}

struct Ajustes {
    hwnd: HWND,
    letra: HFONT,
    /// Los controles y su sitio dentro de CONTROLES.
    controles: Vec<(HWND, [i32; 4])>,
    videos: Vec<String>,
    temas: Vec<String>,
    /// El elegido, ya leído.
    tema: Option<Tema>,
    /// Se ha pedido una postura en la que el tema no cabe.
    no_cabe: bool,
    /// Lo que hay de verdad, según la última vez que se miró.
    real: General,
    /// Lo guardado para `elegido.que`.
    guardado: Diseno,
    /// Lo que se ha marcado en la ventana.
    elegido: General,
    giro: u8,
    visibles: [bool; 4],
    /// Hasta cuándo se espera a que lo aplicado sea verdad.
    espera: Option<Instant>,
    /// De lo que sale `previa`; None si es un tema.
    viva: Option<Previa>,
    previa: RgbImage,
    /// Falta convertir el vídeo para la postura elegida.
    falta: bool,
}

thread_local!(static AJUSTES: RefCell<Option<Ajustes>> = const { RefCell::new(None) });

fn px(v: i32) -> i32 {
    (v as f64 * escala_windows()) as i32
}

fn guardado(que: &Option<String>) -> Diseno {
    diseno::leer(que.as_deref().unwrap_or(diseno::PANEL))
}

/// Tamaño de la vista previa según la postura, sin contar la escala.
fn hueco(giro: u8) -> (i32, i32) {
    if giro % 2 == 0 { (960, 240) } else { (150, 600) }
}

impl Ajustes {
    fn pendiente(&self) -> bool {
        self.elegido != self.real || self.giro != self.guardado.giro || self.visibles != self.guardado.visibles
    }

    /// Los que salen en la lista después del panel.
    fn todos(&self) -> impl Iterator<Item = &String> {
        self.videos.iter().chain(&self.temas)
    }

    /// El vídeo elegido, si no es el panel ni un tema.
    fn video(&self) -> Option<String> {
        self.elegido.que.clone().filter(|q| !tema::es(q))
    }

    fn elegir(&mut self, que: Option<String>) {
        self.guardado = guardado(&que);
        // si no se puede leer, la vista previa sale vacía y al aplicarlo se dice por qué
        self.tema = que.as_deref().filter(|q| tema::es(q)).and_then(|q| Tema::abrir(q).ok());
        if let Some(t) = &mut self.tema {
            t.inventar();
            self.guardado.giro = t.giro(self.guardado.giro);
        }
        self.no_cabe = false;
        (self.giro, self.visibles, self.elegido.que) = (self.guardado.giro, self.guardado.visibles, que);
    }

    /// Recoge lo que haya cambiado fuera de la ventana, sin tocar lo que se ha marcado en ella. True si algo cambió.
    fn poner_al_dia(&mut self) -> bool {
        let real = General::real();
        if self.espera.is_some_and(|t| Instant::now() < t) && real != self.elegido {
            return false;
        }
        self.espera = None;
        let videos = icono::ESTADO.lock().unwrap().videos.clone();
        let temas = tema::lista();
        let mut nuevo = guardado(&self.elegido.que);
        if let Some(t) = &self.tema {
            nuevo.giro = t.giro(nuevo.giro);
        }
        if real == self.real && videos == self.videos && temas == self.temas && nuevo == self.guardado {
            return false;
        }
        (self.videos, self.temas) = (videos, temas);
        let borrado = self.elegido.que.as_ref().is_some_and(|v| !self.todos().any(|t| t == v));
        if (self.elegido.que == self.real.que && real.que != self.real.que) || borrado {
            self.elegir(real.que.clone());
        } else {
            if self.giro == self.guardado.giro {
                self.giro = nuevo.giro;
            }
            if self.visibles == self.guardado.visibles {
                self.visibles = nuevo.visibles;
            }
            self.guardado = nuevo;
        }
        let e = &mut self.elegido;
        if e.vistos == self.real.vistos {
            e.vistos = real.vistos;
        }
        if e.encima == self.real.encima {
            e.encima = real.encima;
        }
        if e.brillo == self.real.brillo {
            e.brillo = real.brillo;
        }
        if e.disco == self.real.disco {
            e.disco = real.disco;
        }
        self.real = real;
        true
    }

    fn dibujar_previa(&mut self) {
        let e = &self.elegido;
        if e.que.as_deref().is_some_and(tema::es) {
            (self.falta, self.viva) = (false, None);
            let ahora = unsafe { GetLocalTime() };
            let img = self.tema.as_ref().map(|t| t.dibujar(&ahora, &medidas::ejemplo(t.vistos)));
            return self.encoger(img.unwrap_or_default());
        }
        let version = e.que.as_ref().and_then(|v| diseno::version(&self.videos, v, self.giro));
        self.falta = e.que.is_some() && version.is_none();
        let archivo = version.or(e.que.clone());
        let mut d = match &archivo {
            None => diseno::leer_panel(Some(self.giro), Some(self.visibles), !e.ciudad.is_empty()),
            _ => guardado(&archivo).con_giro(self.giro),
        };
        d.vistos = e.vistos;
        let fondo = archivo.map(|v| {
            d.visibles = self.visibles;
            let liso = || RgbImage::from_pixel(16, 16, Rgb([90, 100, 120]));
            image::open(diseno::vista(&v)).map_or_else(|_| liso(), |i| i.into_rgb8())
        });
        self.viva = Previa::new(d, fondo, e.encima, !e.ciudad.is_empty()).ok(); // sin fuentes no habría panel
        self.encoger(self.viva.as_ref().map(Previa::dibujar).unwrap_or_default());
    }

    fn encoger(&mut self, mut img: RgbImage) {
        // derecha, como se mira ahora; solo la media vuelta respecto a lo que hay se nota
        if self.giro.abs_diff(self.guardado.giro) == 2 {
            img = imageops::rotate180(&img);
        }
        let (w, h) = hueco(self.giro);
        img = imageops::resize(&img, px(w) as u32, px(h) as u32, imageops::FilterType::Triangle);
        // al 10 % aún se tiene que distinguir
        let luz = 0.3 + 0.7 * self.elegido.brillo.nivel.unwrap_or(100) as f32 / 100.0;
        img.iter_mut().for_each(|c| *c = (*c as f32 * luz) as u8);
        self.previa = img;
    }

    /// La ventana y los controles, según la postura.
    fn colocar(&self) {
        let (w, h) = hueco(self.giro);
        let (cx, cy, ancho, alto) = if self.giro % 2 == 0 {
            (MARGEN, h + 2 * MARGEN, CONTROLES.0, h + MARGEN + CONTROLES.1)
        } else {
            (w + 2 * MARGEN, MARGEN, w + MARGEN + CONTROLES.0, h.max(CONTROLES.1))
        };
        let mut r = RECT { left: 0, top: 0, right: px(ancho + 2 * MARGEN), bottom: px(alto + 2 * MARGEN) };
        unsafe {
            let _ = AdjustWindowRect(&mut r, WINDOW_STYLE(GetWindowLongW(self.hwnd, GWL_STYLE) as u32), false);
            let (vw, vh) = (r.right - r.left, r.bottom - r.top);
            let mut antes = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut antes);
            if (antes.right - antes.left, antes.bottom - antes.top) != (vw, vh) {
                let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - vw) / 2, (GetSystemMetrics(SM_CYSCREEN) - vh) / 2);
                let _ = SetWindowPos(self.hwnd, None, x, (y - px(20)).max(0), vw, vh, SWP_NOZORDER | SWP_NOACTIVATE);
                for (c, [x, y, w, h]) in &self.controles {
                    let _ = SetWindowPos(*c, None, px(cx + x), px(cy + y), px(*w), px(*h), SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
    }

    fn mandar(&self, id: i32, msg: u32, wp: usize, lp: isize) -> isize {
        unsafe { GetDlgItem(Some(self.hwnd), id).map_or(0, |c| SendMessageW(c, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0) }
    }

    fn marcar(&self, id: i32, si: bool) {
        self.mandar(id, BM_SETCHECK, si as usize, 0);
    }

    fn activar(&self, id: i32, si: bool) {
        let _ = unsafe { GetDlgItem(Some(self.hwnd), id).map(|c| EnableWindow(c, si)) };
    }

    /// Deja los controles y la vista previa como lo elegido.
    fn refrescar(&mut self) {
        let e = self.elegido.clone();
        self.mandar(LISTA, WM_SETREDRAW, 0, 0);
        let arriba = self.mandar(LISTA, LB_GETTOPINDEX, 0, 0);
        self.mandar(LISTA, LB_RESETCONTENT, 0, 0);
        let nombre = |v: &String| {
            let n = icono::nombre_corto(v);
            if tema::es(v) { trf!("Tema: {n}", "Theme: {n}") } else { n.into() }
        };
        for n in std::iter::once("Panel".into()).chain(self.todos().map(nombre)) {
            self.mandar(LISTA, LB_ADDSTRING, 0, HSTRING::from(n).as_ptr() as isize);
        }
        let cual = e.que.as_ref().and_then(|q| self.todos().position(|v| v == q)).map_or(0, |i| i + 1);
        self.mandar(LISTA, LB_SETTOPINDEX, arriba.max(0) as usize, 0);
        self.mandar(LISTA, LB_SETCURSEL, cual, 0);
        self.mandar(LISTA, WM_SETREDRAW, 1, 0);
        let _ = unsafe { GetDlgItem(Some(self.hwnd), LISTA).map(|c| InvalidateRect(Some(c), None, true)) };
        self.mandar(POSTURA, CB_SETCURSEL, self.giro as usize, 0);
        for &id in medidas::catalogo() {
            self.marcar(MEDIDA + id as i32, medidas::esta(e.vistos, id));
            self.activar(MEDIDA + id as i32, self.tema.is_none()); // un tema trae los suyos
        }
        self.marcar(MEDIDA + medidas::MANANA as i32, medidas::esta(e.vistos, medidas::MANANA));
        self.activar(MEDIDA + medidas::MANANA as i32, self.tema.is_none());
        let video = self.video().is_some();
        self.marcar(ENCIMA, e.encima);
        self.activar(ENCIMA, video);
        for i in 0..4 {
            self.marcar(VER + i, self.visibles[i as usize]);
            self.activar(VER + i, e.que.is_none() || video && e.encima);
        }
        let nivel = e.brillo.nivel.and_then(|n| NIVELES.iter().position(|v| *v == n)).unwrap_or(usize::MAX);
        self.mandar(NIVEL, CB_SETCURSEL, nivel, 0);
        let cual = datos::discos().position(|d| d == e.disco).unwrap_or(usize::MAX);
        self.mandar(DISCO, CB_SETCURSEL, cual, 0);
        self.marcar(APAGAR, e.brillo.apagar);
        for (id, hora) in [(DESDE, e.brillo.desde), (HASTA, e.brillo.hasta)] {
            self.mandar(id, CB_SETCURSEL, hora as usize, 0);
            self.activar(id, e.brillo.apagar);
        }
        self.dibujar_previa();
        self.colocar();
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, true) };
        self.informar();
    }

    /// Lo que cambia solo: el aviso de abajo y los botones que se pueden pulsar.
    fn informar(&self) {
        let (ocupado, progreso, convierte) = icono::ocupado();
        self.activar(ANADIR, !ocupado);
        self.activar(RECUADROS, (self.elegido.que.is_none() || self.video().is_some()) && !ocupado);
        self.activar(BORRAR, self.elegido.que.is_some());
        self.activar(BORRAR_TODOS, self.videos.len() > 1);
        self.activar(IDOK.0, self.pendiente());
        let aviso = if icono::FALLOS.load(Relaxed) >= icono::MUCHOS_FALLOS {
            icono::no_responde().into()
        } else if ocupado {
            progreso
        } else if self.no_cabe {
            if self.giro % 2 == 0 {
                tr("Este tema solo se puede ver en horizontal.", "This theme can only be shown horizontally.").into()
            } else {
                tr("Este tema solo se puede ver en vertical.", "This theme can only be shown vertically.").into()
            }
        } else if self.falta {
            tr("Este vídeo no está preparado para esa postura: al aplicar se convertirá.", "This video is not ready for that orientation: it will be converted when you apply.").into()
        } else if self.pendiente() {
            tr("Vista previa: pulsa Aplicar para verlo en la pantalla.", "Preview: press Apply to see it on the screen.").into()
        } else {
            String::new()
        };
        unsafe {
            if let Ok(c) = GetDlgItem(Some(self.hwnd), AVISO) {
                let mut antes = [0u16; 300];
                let n = GetWindowTextW(c, &mut antes) as usize;
                if String::from_utf16_lossy(&antes[..n]) != aviso {
                    let _ = SetWindowTextW(c, &HSTRING::from(aviso));
                }
            }
            if let Ok(c) = GetDlgItem(Some(self.hwnd), PARAR) {
                let _ = ShowWindow(c, if convierte { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }
}

fn con<T>(f: impl FnOnce(&mut Ajustes) -> T) -> Option<T> {
    AJUSTES.with_borrow_mut(|a| a.as_mut().map(f))
}

fn cambiar(f: impl FnOnce(&mut Ajustes)) {
    con(|a| {
        f(a);
        a.refrescar();
    });
}

/// Manda a la pantalla lo elegido. Sin tener cogido AJUSTES: puede abrir preguntas, y con ellas la ventana sigue viva.
fn aplicar(hwnd: HWND) {
    let Some((e, real, giro, visibles, mut d)) = con(|a| (a.elegido.clone(), a.real.clone(), a.giro, a.visibles, a.guardado.clone())) else { return };
    if e.brillo != real.brillo {
        icono::avisar_si(brillo::cambiar(e.brillo));
    }
    if e.ciudad != real.ciudad {
        icono::avisar_si(tiempo::cambiar(&e.ciudad));
        icono::pedir(Pedido::Colocado(diseno::PANEL.into())); // con tiempo, la hora va más arriba
    }
    if e.vistos != real.vistos {
        icono::pedir(Pedido::Medidas(e.vistos));
    }
    if e.encima != real.encima {
        icono::pedir(Pedido::Datos);
    }
    let es_tema = e.que.as_deref().is_some_and(tema::es);
    if e.disco != real.disco {
        medidas::DISCO.store(e.disco, Relaxed);
        icono::avisar_si(diseno::guardar_disco(e.disco));
        if let Some(t) = real.que.clone().filter(|q| tema::es(q) && e.que == real.que) {
            icono::pedir(Pedido::Ver(t)); // el disco se mira al abrir el tema
        }
    }
    if visibles != d.visibles {
        let que = e.que.as_deref().unwrap_or(diseno::PANEL);
        d = d.con_visibles(visibles);
        icono::avisar_si(diseno::guardar(que, Some(&d)));
        icono::pedir(Pedido::Colocado(que.into()));
    }
    if e.que != real.que {
        icono::pedir(e.que.clone().map_or(Pedido::Panel, Pedido::Ver));
    }
    if es_tema && giro != d.giro {
        // se mira en cada dibujo: no hace falta pedir nada
        icono::avisar_si(diseno::guardar(e.que.as_ref().unwrap(), Some(&d.con_giro(giro))));
    } else if giro != d.giro {
        icono::girar(hwnd, e.que.clone(), giro);
    }
    con(|a| {
        a.real = a.elegido.clone();
        a.espera = Some(Instant::now() + Duration::from_secs(3));
        a.guardado = guardado(&a.elegido.que);
        if let Some(t) = &a.tema {
            a.guardado.giro = t.giro(a.guardado.giro);
        }
    });
    cambiar(|_| ());
}

unsafe extern "system" fn mensajes(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let elegido = |mensaje: u32| unsafe { SendMessageW(HWND(lp.0 as _), mensaje, None, None) }.0;
    match msg {
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut p);
            con(|a| {
                let bits: Vec<u8> = a.previa.pixels().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
                let (w, h) = (a.previa.width() as i32, a.previa.height() as i32);
                volcar(dc, &bits, (w, h), (px(MARGEN), px(MARGEN), w, h));
            });
            let _ = EndPaint(hwnd, &p);
        },
        WM_TIMER if wp.0 == ANIMAR => {
            if unsafe { IsIconic(hwnd) }.as_bool() {
                return LRESULT(0);
            }
            let sitio = con(|a| {
                let img = a.viva.as_ref().filter(|v| v.se_mueve())?.dibujar();
                a.encoger(img);
                let (x, w, h) = (px(MARGEN), a.previa.width() as i32, a.previa.height() as i32);
                Some(RECT { left: x, top: x, right: x + w, bottom: x + h })
            });
            if let Some(r) = sitio.flatten() {
                let _ = unsafe { InvalidateRect(Some(hwnd), Some(&r), false) };
            }
        }
        WM_TIMER => {
            con(|a| if a.poner_al_dia() { a.refrescar() } else { a.informar() });
        }
        WM_COMMAND => {
            let (id, aviso) = ((wp.0 & 0xffff) as i32, (wp.0 >> 16) as u32);
            match id {
                LISTA if aviso == LBN_SELCHANGE => {
                    let i = elegido(LB_GETCURSEL);
                    cambiar(|a| {
                        let que = usize::try_from(i - 1).ok().and_then(|i| a.todos().nth(i).cloned());
                        a.elegir(que);
                    });
                }
                ANADIR => icono::anadir(hwnd),
                ANADIR_TEMA => {
                    if let Some(t) = icono::anadir_tema(hwnd) {
                        if General::real().que.as_ref() == Some(&t) {
                            icono::pedir(Pedido::Ver(t.clone())); // puede haber cambiado
                        }
                        cambiar(|a| {
                            a.temas = tema::lista();
                            a.elegir(Some(t));
                        });
                    }
                }
                BORRAR => match con(|a| a.elegido.que.clone()).flatten() {
                    Some(t) if tema::es(&t) => icono::borrar_tema(hwnd, &t),
                    v => icono::borrar(hwnd, v.into_iter().collect()),
                },
                UBICACION => icono::ubicacion(hwnd, con(|a| a.elegido.que.clone()).flatten()),
                BORRAR_TODOS => icono::borrar(hwnd, con(|a| a.videos.clone()).unwrap_or_default()),
                RECUADROS => {
                    let que = con(|a| a.elegido.que.clone()).flatten().unwrap_or(diseno::PANEL.into());
                    if !tema::es(&que) {
                        icono::editar(que);
                    }
                }
                PARAR => icono::parar(),
                POSTURA if aviso == CBN_SELCHANGE => {
                    let i = elegido(CB_GETCURSEL) as u8;
                    cambiar(|a| {
                        a.giro = a.tema.as_ref().map_or(i, |t| t.giro(i));
                        a.no_cabe = a.giro != i;
                    });
                }
                ENCIMA => cambiar(|a| a.elegido.encima ^= true),
                _ if (VER..VER + 4).contains(&id) => cambiar(|a| a.visibles[(id - VER) as usize] ^= true),
                NIVEL if aviso == CBN_SELCHANGE => {
                    let i = elegido(CB_GETCURSEL) as usize;
                    cambiar(|a| a.elegido.brillo.nivel = NIVELES.get(i).copied());
                }
                CIUDAD if aviso == EN_CHANGE => {
                    let mut t = [0u16; 100];
                    let n = unsafe { GetWindowTextW(HWND(lp.0 as _), &mut t) } as usize;
                    con(|a| {
                        a.elegido.ciudad = String::from_utf16_lossy(&t[..n]).trim().into();
                        a.dibujar_previa(); // sin refrescar, que movería la lista en cada letra
                        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                        a.informar();
                    });
                }
                DISCO if aviso == CBN_SELCHANGE => {
                    let i = elegido(CB_GETCURSEL) as usize;
                    cambiar(|a| a.elegido.disco = datos::discos().nth(i).unwrap_or(a.elegido.disco));
                }
                ABRIR_WEB => {
                    let mut t = [0u16; 1000];
                    let n = unsafe { GetDlgItem(Some(hwnd), WEB).map_or(0, |c| GetWindowTextW(c, &mut t)) } as usize;
                    web::abrir(&String::from_utf16_lossy(&t[..n]));
                }
                APAGAR => cambiar(|a| a.elegido.brillo.apagar ^= true),
                DESDE | HASTA if aviso == CBN_SELCHANGE => {
                    let i = elegido(CB_GETCURSEL) as u16;
                    cambiar(|a| *(if id == DESDE { &mut a.elegido.brillo.desde } else { &mut a.elegido.brillo.hasta }) = i);
                }
                _ if (MEDIDA..MEDIDA + 64).contains(&id) => cambiar(|a| a.elegido.vistos ^= 1 << (id - MEDIDA)),
                _ if id == IDOK.0 => aplicar(hwnd),
                _ if id == IDCANCEL.0 => {
                    let _ = unsafe { DestroyWindow(hwnd) };
                }
                _ => {}
            }
        }
        WM_DESTROY => {
            if let Some(a) = AJUSTES.take() {
                let _ = unsafe { DeleteObject(a.letra.into()) };
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Tabulador, flechas, Intro y Escape. True si el mensaje era para la ventana.
pub fn teclado(m: &MSG) -> bool {
    // sin tener cogido AJUSTES, que esto llama a mensajes()
    let hwnd = con(|a| a.hwnd);
    hwnd.is_some_and(|h| unsafe { IsDialogMessageW(h, m) }.as_bool())
}

/// Abre la ventana o, si ya lo está, la trae delante.
pub fn abrir() -> Result<()> {
    unsafe {
        if let Some(h) = con(|a| a.hwnd) {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            return Ok(());
        }
        let programa = GetModuleHandleW(None)?.into();
        let clase = w!("PanelTurzxAjustes");
        // la segunda vez ya existe y falla sin más
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(mensajes),
            hInstance: programa,
            lpszClassName: clase,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        });
        // sin WS_CLIPCHILDREN: los marcos de los grupos no pintan su fondo
        let estilo = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let titulo = HSTRING::from(tr("Pantalla TURZX: ajustes", "TURZX screen: settings"));
        let hwnd = CreateWindowExW(Default::default(), clase, &titulo, estilo, 0, 0, 10, 10, None, None, Some(programa), None)?;
        let letra = CreateFontW(-px(14), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let mut controles = Vec::new();
        let mut nuevo = |tipo: PCWSTR, texto: &str, extra: u32, id: i32, sitio: [i32; 4]| {
            let c = hijo(hwnd, letra, tipo, &texto.into(), extra, id, (0, 0, px(sitio[2]), px(sitio[3])))?;
            controles.push((c, sitio));
            Result::Ok(c)
        };
        let (boton, casilla, lista) = (WS_TABSTOP.0, WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32);
        let (b, s) = (w!("BUTTON"), w!("STATIC"));
        let grupo = BS_GROUPBOX as u32;

        nuevo(b, tr("Qué se ve", "What is shown"), grupo, -1, [0, 0, 300, 350])?;
        nuevo(w!("LISTBOX"), "", boton | WS_BORDER.0 | WS_VSCROLL.0 | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32, LISTA, [14, 24, 272, 138])?;
        nuevo(b, tr("Añadir vídeo o fotos…", "Add video or photos…"), boton, ANADIR, [14, 168, 164, 28])?;
        nuevo(b, tr("Añadir tema…", "Add theme…"), boton, ANADIR_TEMA, [184, 168, 102, 28])?;
        nuevo(b, tr("Editar pase o recuadros…", "Edit slideshow or boxes…"), boton, RECUADROS, [14, 202, 182, 28])?;
        nuevo(b, tr("Ubicación…", "Location…"), boton, UBICACION, [202, 202, 84, 28])?;
        nuevo(b, tr("Borrar…", "Delete…"), boton, BORRAR, [14, 236, 132, 28])?;
        nuevo(b, tr("Borrar vídeos…", "Delete videos…"), boton, BORRAR_TODOS, [154, 236, 132, 28])?;
        nuevo(s, tr("Postura:", "Orientation:"), 0, -1, [14, 284, 80, 22])?;
        // el alto de las listas incluye lo desplegado
        let posturas = nuevo(w!("COMBOBOX"), "", lista, POSTURA, [100, 280, 186, 200])?;
        nuevo(s, tr("Disco:", "Disk:"), 0, -1, [14, 316, 80, 22])?;
        let unidades = nuevo(w!("COMBOBOX"), "", lista, DISCO, [100, 312, 186, 200])?;

        nuevo(b, tr("Datos del PC", "PC stats"), grupo, -1, [316, 0, 364, 350])?;
        let filas = medidas::catalogo().len().div_ceil(2);
        let paso = (318 / filas as i32).min(24); // con muchos discos, más juntos
        for (i, &id) in medidas::catalogo().iter().enumerate() {
            let sitio = [330 + (i / filas) as i32 * 172, 24 + (i % filas) as i32 * paso, 168, paso.min(22)];
            nuevo(b, &medidas::etiqueta(id), casilla, MEDIDA + id as i32, sitio)?;
        }

        nuevo(b, tr("Recuadros", "Boxes"), grupo, -1, [696, 0, 264, 108])?;
        nuevo(b, tr("Mostrar sobre el vídeo", "Show over the video"), casilla, ENCIMA, [710, 24, 236, 22])?;
        for (i, nombre) in diseno::nombres().into_iter().enumerate() {
            nuevo(b, nombre, casilla, VER + i as i32, [730 + i as i32 % 2 * 110, 50 + i as i32 / 2 * 26, 104, 22])?;
        }
        nuevo(b, tr("Brillo", "Brightness"), grupo, -1, [696, 116, 264, 116])?;
        let niveles = nuevo(w!("COMBOBOX"), "", lista, NIVEL, [710, 138, 110, 200])?;
        nuevo(b, tr("Apagarla a unas horas", "Turn it off at certain hours"), casilla, APAGAR, [710, 170, 236, 22])?;
        nuevo(s, tr("de", "from"), 0, -1, [710, 202, 34, 22])?;
        let desde = nuevo(w!("COMBOBOX"), "", lista, DESDE, [746, 198, 78, 260])?;
        nuevo(s, tr("a", "to"), CENTRADO, -1, [826, 202, 24, 22])?;
        let hasta = nuevo(w!("COMBOBOX"), "", lista, HASTA, [852, 198, 78, 260])?;

        nuevo(b, tr("Tiempo: ciudad, región, país", "Weather: city, region, country"), grupo, -1, [696, 238, 264, 84])?;
        // no se vuelve a escribir desde el programa: avisaría de un cambio con AJUSTES cogido
        nuevo(w!("EDIT"), &tiempo::ciudad(), WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, CIUDAD, [710, 262, 236, 24])?;
        nuevo(b, tr("Mostrar también mañana", "Show tomorrow too"), casilla, MEDIDA + medidas::MANANA as i32, [710, 293, 236, 22])?;

        nuevo(s, tr("Página web:", "Web page:"), 0, -1, [0, 366, 84, 22])?;
        nuevo(w!("EDIT"), &web::direccion(), WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, WEB, [88, 363, 592, 24])?;
        nuevo(b, tr("Ver en la pantalla", "Show on the screen"), boton, ABRIR_WEB, [696, 361, 264, 28])?;
        nuevo(s, tr("Como al clonar ventanas: para avisos o progresos, no para vídeos (menos de 20 FPS).", "As when mirroring windows: for alerts or progress, not for videos (under 20 FPS)."), 0, -1, [88, 389, 592, 19])?;

        nuevo(s, "", 0, AVISO, [0, 408, 560, 22])?;
        nuevo(b, tr("Cancelar", "Cancel"), boton, PARAR, [566, 402, 150, 30])?;
        nuevo(b, tr("Aplicar", "Apply"), boton | BS_DEFPUSHBUTTON as u32, IDOK.0, [732, 402, 110, 30])?;
        nuevo(b, tr("Cerrar", "Close"), boton, IDCANCEL.0, [850, 402, 110, 30])?;

        let anotar = |c: HWND, t: &str| SendMessageW(c, CB_ADDSTRING, None, Some(LPARAM(HSTRING::from(t).as_ptr() as isize)));
        for n in diseno::giros() {
            anotar(posturas, n);
        }
        for d in datos::discos() {
            let l = medidas::letra(medidas::DISCOS + d);
            anotar(unidades, &trf!("{l}: (temas y temperatura)", "{l}: (themes, temperature)"));
        }
        for n in NIVELES {
            anotar(niveles, &format!("{n} %"));
        }
        for h in 0..24 {
            anotar(desde, &format!("{h}:00"));
            anotar(hasta, &format!("{h}:00"));
        }

        let real = General::real();
        let (d, que) = (guardado(&real.que), real.que.clone());
        AJUSTES.set(Some(Ajustes {
            hwnd,
            letra,
            controles,
            videos: icono::ESTADO.lock().unwrap().videos.clone(),
            temas: tema::lista(),
            tema: None,
            no_cabe: false,
            elegido: real.clone(),
            real,
            giro: d.giro,
            visibles: d.visibles,
            guardado: d,
            espera: None,
            viva: None,
            previa: RgbImage::default(),
            falta: false,
        }));
        cambiar(|a| a.elegir(que));
        SetTimer(Some(hwnd), 1, 400, None);
        SetTimer(Some(hwnd), ANIMAR, 100, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}
