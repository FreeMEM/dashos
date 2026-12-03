//! Los mensajes IDCMP: de los eventos del compositor a `IntuiMessage`s en el `UserPort` de la ventana (RKRM:
//! Libraries, "Intuition Input and Output Methods").
//!
//! Intuition reparte el mensaje (un `ExtIntuiMessage`, en memoria del sistema), lo manda con `PutMsg` al
//! `UserPort` y apunta que está fuera. El programa lo contesta con `ReplyMsg`, que lo devuelve al `WindowPort`
//! (sin señal: `PA_IGNORE`), e intuition lo recoge y lo suelta la próxima vez que mira (`reclamar`). Como en el
//! Amiga, los `MOUSEMOVE` y las repeticiones de tecla sin contestar tienen tope (`WA_MouseQueue`, `WA_RptQueue`):
//! los que pasan del tope se pierden.

use alloc::vec::Vec;

use caja_exec::estructuras::{memf, message};
use caja_exec::{Accion, Exec, Memoria};

use crate::acceso::Acceso;
use crate::lienzo::Pinta;
use crate::compositor::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, Evento};
use crate::estructuras::{idcmp, ie, intuimessage as im, intuitionbase as ib, screen as sc, wflg, window as win};
use crate::marco::Gadget;
use crate::teclado;
use crate::{CajaGrafica, Compositor, Fallo, Superficie};

/// Las teclas que se guardan para commodities entre dos `tomar_sucesos`.
const MAX_SUCESOS: usize = 64;

impl<C: Compositor> CajaGrafica<C> {
    /// Manda un mensaje de clase `clase` a la ventana, si la ventana lo pidió (`IDCMPFlags`) y tiene `UserPort`.
    /// Devuelve si ha despertado a una tarea de más prioridad (la caja tiene que replanificar).
    pub(crate) fn enviar<M: Memoria>(
        &mut self,
        ex: &mut Exec<M>,
        w: u32,
        clase: u32,
        codigo: u16,
        iaddr: u32,
    ) -> Result<bool, Fallo> {
        let v = self.ventana(w)?;
        let (respuesta, cola_raton, cola_rep) = (v.respuesta, v.cola_raton, v.cola_repeticion);
        let calif = self.intui.calif.bits;
        if ex.l32(w + win::IDCMPFLAGS)? & clase == 0 {
            return Ok(false);
        }
        let puerto = ex.l32(w + win::USERPORT)?;
        if puerto == 0 {
            return Ok(false);
        }
        // Topes de la cola.
        if clase == idcmp::MOUSEMOVE {
            let fuera = v.pendientes.values().filter(|&&c| c == idcmp::MOUSEMOVE).count();
            if fuera >= cola_raton as usize {
                return Ok(false);
            }
        }
        if calif & ie::REPEAT != 0 && (clase == idcmp::RAWKEY || clase == idcmp::VANILLAKEY) {
            let fuera = v.pendientes.values().filter(|&&c| c == idcmp::RAWKEY || c == idcmp::VANILLAKEY).count();
            if fuera >= cola_rep as usize {
                return Ok(false);
            }
        }
        let m = ex.reservar(im::TAMANO_EXT, memf::CLEAR)?;
        let (mx, my) = (ex.l16(w + win::MOUSEX)?, ex.l16(w + win::MOUSEY)?);
        let (s, us) = self.intui.hora;
        ex.e32(m + message::MN_REPLYPORT, respuesta)?;
        ex.e16(m + message::MN_LENGTH, im::TAMANO_EXT as u16)?;
        ex.e32(m + im::CLASS, clase)?;
        ex.e16(m + im::CODE, codigo)?;
        ex.e16(m + im::QUALIFIER, calif)?;
        ex.e32(m + im::IADDRESS, iaddr)?;
        ex.e16(m + im::MOUSEX, mx)?;
        ex.e16(m + im::MOUSEY, my)?;
        ex.e32(m + im::SECONDS, s)?;
        ex.e32(m + im::MICROS, us)?;
        ex.e32(m + im::IDCMPWINDOW, w)?;
        match ex.put_msg(puerto, m) {
            Ok(a) => {
                if let Some(v) = self.intui.ventanas.get_mut(&w) {
                    v.pendientes.insert(m, clase);
                }
                Ok(a == Accion::Ceder)
            }
            Err(f) => {
                ex.soltar(m, im::TAMANO_EXT)?;
                Err(f.into())
            }
        }
    }

    /// Lo que la caja llama cuando el compositor tiene algo: recoge los mensajes contestados, reparte los eventos
    /// en mensajes IDCMP y manda al compositor lo que ha cambiado. Devuelve si alguna tarea de más prioridad se ha
    /// despertado (la caja tiene que pasar el testigo con `Exec::elegir_siguiente`).
    pub fn atender<M: Memoria>(&mut self, ex: &mut Exec<M>) -> bool {
        self.reclamar_todo(ex);
        let mut replan = false;
        let mut eventos = self.comp.sacar_eventos();
        self.apuntar_botones(&eventos);
        // Con manejadores de input.device, los eventos esperan a la cadena de entrada (`entrada.rs`).
        if self.entrada.retener {
            self.entrada.retenidos.append(&mut eventos);
        }
        for (s, e) in eventos {
            match self.evento(ex, s, e) {
                Ok(r) => replan |= r,
                Err(f) => self.avisar(ex, "(evento)", f),
            }
        }
        // S26: si ha cambiado el tema de DashOS o el ajuste del aspecto, se repintan las ventanas.
        let v = self.comp.version_tema();
        if v != self.version_tema {
            self.version_tema = v;
            if let Err(f) = self.bordes_pantalla(ex) {
                self.avisar(ex, "(tema)", f);
            }
            self.repintar_tema(ex);
        }
        self.presentar(ex);
        replan
    }

    /// Repinta lo que pinta intuition en cada ventana con el tema que le toca ahora: los bordes, los gadgets de
    /// GadTools y los requesters. Lo de dentro que era del color de fondo de antes pasa al de ahora (lo que pintó el
    /// programa con otros colores se queda; un menú abierto se ve como estaba hasta que se mueva).
    pub(crate) fn repintar_tema<M: Memoria>(&mut self, ex: &mut Exec<M>) {
        for w in self.ventanas() {
            let Some(v) = self.intui.ventanas.get(&w) else { continue };
            let (bm, viejo, [bi, ba, bd, bb]) = (v.bm, v.fondo, v.geometria.bordes);
            let programa = v.programa.clone();
            // Si para esta ventana no ha cambiado nada (otro evento del tema con lo mismo), no se toca.
            let aspecto = self.comp.tema_amiga(&programa);
            if aspecto == v.aspecto {
                continue;
            }
            if let Some(v) = self.intui.ventanas.get_mut(&w) {
                v.aspecto = aspecto;
            }
            // Los textos nítidos se apuntan otra vez al repintar (solo "como DashOS").
            if let Some(mut l) = crate::graphics::vista(&mut self.gfx.lienzos, ex, bm) {
                let l = &mut l;
                l.l.olvidar_textos();
                l.l.nitido = aspecto.is_some() || self.comp.letra_nitida(&programa);
            }
            let nuevo = match self.tema_de(w).como().fondo_ventana() {
                Some(f) => f | 0xFF00_0000,
                None => self.color(self.pantalla_de(w).cm, 0) | 0xFF00_0000,
            };
            if nuevo != viejo {
                if let Some(mut l) = crate::graphics::vista(&mut self.gfx.lienzos, ex, bm) {
                    let l = &mut l;
                    let (an, al) = (l.ancho() as i32, l.alto() as i32);
                    for y in ba.max(0)..(al - bb).min(al) {
                        for x in bi.max(0)..(an - bd).min(an) {
                            if l.pixel(x, y) | 0xFF00_0000 == viejo {
                                l.poner(x, y, nuevo);
                            }
                        }
                    }
                    l.poner_fondo(nuevo);
                }
                if let Some(v) = self.intui.ventanas.get_mut(&w) {
                    v.fondo = nuevo;
                }
            }
            self.dibujar_marco(ex, w);
            let primero = ex.l32(w.wrapping_add(win::FIRSTGADGET)).unwrap_or(0);
            self.dibujar_lista(ex, w, primero, -1, true);
            if self.requesters.iter().any(|q| q.w == w) {
                self.dibujar_requester(ex, w);
            }
            if self.es_pedidor(w) {
                self.dibujar_pedidor(ex, w);
            }
        }
    }

    /// Cerrar la ventana o pantalla `obj` (de la tarea `tarea`) desde la barra de DashOS. La primera vez se apunta y se
    /// pide al programa (verdad: no). Si ya se pidió hace `ESPERA_FORZAR_US` o más y sigue abierta, el programa no
    /// responde (o no escucha `CLOSEWINDOW`): se apunta para cerrarlo a la fuerza y da verdad (lo contó el usuario).
    pub(crate) fn pedir_cierre(&mut self, obj: u32, tarea: u32) -> bool {
        let ahora = self.intui.hora.0 as u64 * 1_000_000 + self.intui.hora.1 as u64;
        match self.intui.cierres.get(&obj) {
            Some(&antes) if ahora.saturating_sub(antes) >= crate::ESPERA_FORZAR_US => {
                self.intui.cierres.remove(&obj);
                if tarea != 0 && !self.intui.forzar.contains(&tarea) {
                    self.intui.forzar.push(tarea);
                }
                true
            }
            Some(_) => false,
            None => {
                self.intui.cierres.insert(obj, ahora);
                false
            }
        }
    }

    /// Las tareas de los programas que hay que cerrar a la fuerza (`pedir_cierre`). Olvida los cierres pedidos de lo que
    /// ya se cerró.
    pub fn tomar_forzados(&mut self) -> Vec<u32> {
        let (ventanas, pantallas) = (&self.intui.ventanas, &self.intui.pantallas);
        self.intui.cierres.retain(|o, _| ventanas.contains_key(o) || pantallas.contains_key(o));
        core::mem::take(&mut self.intui.forzar)
    }

    /// Las teclas que llegaron desde la última vez (código del Amiga, $80 al soltar; calificadores): para commodities.
    pub fn tomar_sucesos(&mut self) -> alloc::vec::Vec<(u16, u16)> {
        core::mem::take(&mut self.intui.sucesos)
    }

    /// Un evento del compositor para la ventana de la superficie `s`.
    pub fn evento<M: Memoria>(&mut self, ex: &mut Exec<M>, s: Superficie, e: Evento) -> Result<bool, Fallo> {
        let Some(&w) = self.intui.por_superficie.get(&s) else { return self.evento_pantalla(ex, s, e) };
        match e {
            Evento::Raton { x, y } => self.raton(ex, w, x, y),
            Evento::Boton { boton, pulsado } => self.boton(ex, w, boton, pulsado),
            Evento::Tecla { codigo, pulsada, repeticion, caracter } => {
                self.tecla(ex, w, codigo, pulsada, repeticion, caracter)
            }
            Evento::Foco(si) => self.activar(ex, w, si),
            Evento::Tamano { ancho, alto } => self.nuevo_tamano(ex, w, ancho, alto),
            Evento::Posicion { x, y } => {
                ex.e16(w + win::LEFTEDGE, x as u16)?;
                ex.e16(w + win::TOPEDGE, y as u16)?;
                self.enviar(ex, w, idcmp::CHANGEWINDOW, 0, 0)
            }
            Evento::Cerrar => match self.requester_cerrar(ex, w).or_else(|| self.pedidor_cerrado(ex, w)) {
                Some(r) => r,
                None => {
                    let tarea = self.ventana(w)?.tarea;
                    if self.pedir_cierre(w, tarea) {
                        return Ok(false);
                    }
                    self.enviar(ex, w, idcmp::CLOSEWINDOW, 0, 0)
                }
            },
            Evento::Exponer => {
                let bm = self.ventana(w)?.bm;
                if let Some(mut l) = crate::graphics::vista(&mut self.gfx.lienzos, ex, bm) {
                    let l = &mut l;
                    let r = l.rect();
                    l.danar(r);
                }
                Ok(false)
            }
        }
    }

    fn raton<M: Memoria>(&mut self, ex: &mut Exec<M>, w: u32, x: i32, y: i32) -> Result<bool, Fallo> {
        let v = self.ventana(w)?;
        let [bi, ba, _, _] = v.geometria.bordes;
        let arrastrando = v.pulsado.is_some();
        let s = v.pantalla;
        ex.e16(w + win::MOUSEX, x as u16)?;
        ex.e16(w + win::MOUSEY, y as u16)?;
        ex.e16(w + win::GZZMOUSEX, x.saturating_sub(bi) as u16)?;
        ex.e16(w + win::GZZMOUSEY, y.saturating_sub(ba) as u16)?;
        let (wx, wy) = (ex.l16(w + win::LEFTEDGE)? as i16 as i32, ex.l16(w + win::TOPEDGE)? as i16 as i32);
        ex.e16(s + sc::MOUSEX, x.saturating_add(wx) as u16)?;
        ex.e16(s + sc::MOUSEY, y.saturating_add(wy) as u16)?;
        ex.e16(self.intui.base + ib::MOUSEX, x.saturating_add(wx) as u16)?;
        ex.e16(self.intui.base + ib::MOUSEY, y.saturating_add(wy) as u16)?;
        if self.mover_menu(ex, w, x, y) {
            return Ok(false);
        }
        if let Some(r) = self.gadget_mover(ex, w, x, y) {
            return r;
        }
        if arrastrando || ex.l32(w + win::FLAGS)? & wflg::REPORTMOUSE == 0 {
            return Ok(false);
        }
        self.enviar(ex, w, idcmp::MOUSEMOVE, ie::IECODE_NOBUTTON, 0)
    }

    fn boton<M: Memoria>(&mut self, ex: &mut Exec<M>, w: u32, boton: u32, pulsado: bool) -> Result<bool, Fallo> {
        self.intui.calif.boton(boton, pulsado);
        let v = self.ventana(w)?;
        let (s, g) = (v.superficie, v.geometria);
        // En una pantalla propia, el compositor da el foco a la pantalla y no a sus ventanas: se activa al pulsarla, como
        // en el Amiga.
        let mut replan = false;
        if pulsado && !v.activa && self.pantalla(v.pantalla).is_some_and(|p| p.superficie != 0) {
            replan = self.activar(ex, w, true)?;
        }
        self.boton_en(ex, w, s, g, boton, pulsado).map(|r| r | replan)
    }

    fn boton_en<M: Memoria>(
        &mut self,
        ex: &mut Exec<M>,
        w: u32,
        s: Superficie,
        g: crate::marco::Geometria,
        boton: u32,
        pulsado: bool,
    ) -> Result<bool, Fallo> {
        let (x, y) = (ex.l16(w + win::MOUSEX)? as i16 as i32, ex.l16(w + win::MOUSEY)? as i16 as i32);
        if boton == BTN_LEFT
            && let Some(r) = self.requester_boton(ex, w, x, y, pulsado)
        {
            return r;
        }
        if boton == BTN_LEFT && self.es_pedidor(w) {
            let (s, us) = self.intui.hora;
            let ahora = s as u64 * 1_000_000 + us as u64;
            if let Some(r) = self.pedidor_boton(ex, w, x, y, pulsado, ahora) {
                return r;
            }
        }
        // Con un requester clásico puesto (`Request`: MUI lo pone mientras el programa está ocupado), dentro de la
        // ventana no se atiende al ratón; los bordes (mover, cerrar) sí.
        if self.bloqueos.iter().any(|&(x, _)| x == w) && g.zona(x, y).is_none() {
            return Ok(false);
        }
        match boton {
            BTN_LEFT if pulsado => match g.zona(x, y) {
                Some(Gadget::Arrastre) => {
                    self.comp.arrastrar(s);
                    self.marcar(w, Some(Gadget::Arrastre));
                    Ok(false)
                }
                Some(Gadget::Tamano) => {
                    self.comp.redimensionar(s);
                    self.marcar(w, Some(Gadget::Tamano));
                    Ok(false)
                }
                Some(z) => {
                    self.marcar(w, Some(z));
                    Ok(false)
                }
                None => match self.gadget_pulsar(ex, w, x, y) {
                    Some(r) => r,
                    None => self.enviar(ex, w, idcmp::MOUSEBUTTONS, ie::SELECTDOWN, 0),
                },
            },
            BTN_LEFT => {
                let antes = self.intui.ventanas.get_mut(&w).and_then(|v| v.pulsado.take());
                match antes {
                    Some(Gadget::Cerrar) if g.zona(x, y) == Some(Gadget::Cerrar) => {
                        self.enviar(ex, w, idcmp::CLOSEWINDOW, 0, 0)
                    }
                    Some(Gadget::Profundidad) if g.zona(x, y) == Some(Gadget::Profundidad) => {
                        self.comp.cambiar_profundidad(s);
                        Ok(false)
                    }
                    Some(_) => Ok(false),
                    None => match self.gadget_soltar(ex, w, x, y) {
                        Some(r) => r,
                        None => self.enviar(ex, w, idcmp::MOUSEBUTTONS, ie::SELECTUP, 0),
                    },
                }
            }
            // El botón derecho: los menús de la ventana (menus.rs), o el botón tal cual con `RMBTRAP`.
            BTN_RIGHT => {
                if ex.l32(w + win::FLAGS)? & wflg::RMBTRAP == 0 {
                    if pulsado {
                        self.abrir_menu(ex, w);
                        return Ok(false);
                    }
                    return self.soltar_menu(ex).unwrap_or(Ok(false));
                }
                self.enviar(ex, w, idcmp::MOUSEBUTTONS, if pulsado { ie::MENUDOWN } else { ie::MENUUP }, 0)
            }
            BTN_MIDDLE => {
                self.enviar(ex, w, idcmp::MOUSEBUTTONS, if pulsado { ie::MIDDLEDOWN } else { ie::MIDDLEUP }, 0)
            }
            _ => Ok(false),
        }
    }

    fn marcar(&mut self, w: u32, g: Option<Gadget>) {
        if let Some(v) = self.intui.ventanas.get_mut(&w) {
            v.pulsado = g;
        }
    }

    pub(crate) fn tecla<M: Memoria>(
        &mut self,
        ex: &mut Exec<M>,
        w: u32,
        codigo: u32,
        pulsada: bool,
        repeticion: bool,
        caracter: Option<char>,
    ) -> Result<bool, Fallo> {
        self.intui.calif.tecla(codigo, pulsada);
        let crudo = teclado::crudo(codigo);
        let base = self.intui.calif.bits & !(ie::REPEAT | ie::NUMERICPAD);
        let mut q = base;
        if repeticion {
            q |= ie::REPEAT;
        }
        if crudo.is_some_and(|(_, num)| num) {
            q |= ie::NUMERICPAD;
        }
        self.intui.calif.bits = q;
        if let Some((c, _)) = crudo
            && self.intui.sucesos.len() < MAX_SUCESOS
        {
            self.intui.sucesos.push((c as u16 | if pulsada { 0 } else { 0x80 }, q));
        }
        if pulsada {
            let ch = match caracter {
                Some(c) if (c as u32) <= 0xFF => Some(c as u32 as u8),
                Some(_) => None,
                None => teclado::caracter_por_defecto(codigo, self.intui.calif),
            };
            if self.es_pedidor(w)
                && let Some(r) = self.pedidor_tecla(ex, w, crudo.map(|(c, _)| c), ch)
            {
                self.intui.calif.bits = base;
                return r;
            }
            if let Some(r) = self.gadget_tecla(ex, w, crudo.map(|(c, _)| c), ch) {
                self.intui.calif.bits = base;
                return r;
            }
        }
        let flags = ex.l32(w + win::IDCMPFLAGS)?;
        let r = (|| {
            if pulsada && flags & idcmp::VANILLAKEY != 0 {
                let c = match caracter {
                    Some(c) if (c as u32) <= 0xFF => Some(c as u32 as u8),
                    Some(_) => None,
                    None => teclado::caracter_por_defecto(codigo, self.intui.calif),
                };
                if let Some(c) = c {
                    return self.enviar(ex, w, idcmp::VANILLAKEY, c as u16, 0);
                }
            }
            if flags & idcmp::RAWKEY != 0
                && let Some((c, _)) = crudo
            {
                let codigo = c as u16 | if pulsada { 0 } else { ie::IECODE_UP_PREFIX };
                let ceros = self.intui.ceros;
                return self.enviar(ex, w, idcmp::RAWKEY, codigo, ceros);
            }
            Ok(false)
        })();
        self.intui.calif.bits = base;
        r
    }

    /// Los mensajes que una ventana tiene fuera (sin recoger), por clase.
    pub fn mensajes_fuera(&self, w: u32) -> Vec<u32> {
        self.intui.ventanas.get(&w).map(|v| v.pendientes.values().copied().collect()).unwrap_or_default()
    }
}
