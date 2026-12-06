//! Memoria: `Allocate`/`Deallocate` sobre un `MemHeader`, y encima `AllocMem`, `AllocAbs`, `FreeMem`, `AllocVec`,
//! `FreeVec`, `AvailMem`, `TypeOfMem`, `AllocEntry`, `FreeEntry` y `CopyMem`.
//!
//! Como en exec, lo libre de cada región es una lista de `MemChunk` ordenada por dirección, en la propia memoria
//! libre, y todo va en bloques de 8 bytes (RKRM: Libraries, "Exec Memory Allocation"; autodocs de `Allocate`).
//! Los programas pueden recorrer `SysBase->MemList` y sus `MemHeader`, y ven lo mismo que en un Amiga.
//!
//! Lo que se añade: una tabla nativa con cada bloque reservado, su largo y su tarea dueña (S2). Con ella `FreeMem`
//! sabe si lo que le dan está reservado, y matar una tarea puede soltar lo suyo.

use crate::estructuras::{memchunk, memf, memheader, memlist, node};
use crate::{Bloque, Exec, Fallo, MAX_VUELTAS, Memoria, execbase};

fn redondear(n: u32) -> Option<u32> {
    n.checked_add(memf::MEM_BLOCKSIZE - 1).map(|x| x & !(memf::MEM_BLOCKSIZE - 1))
}

/// Un trozo libre: dónde está, cuánto mide y el sitio del enlace que apunta a él.
pub(crate) struct Trozo {
    pub(crate) dir: u32,
    pub(crate) largo: u32,
    pub(crate) enlace: u32,
}

/// Las direcciones del chipset y la ROM de un Amiga: las CIA ($A0_0000-$BF_FFFF), la RAM lenta y los registros del
/// chipset ($C0_0000-$DF_FFFF), la autoconfiguración y la ROM ($E0_0000-$FF_FFFF). La memoria de la caja que crece
/// hasta ahí se reserva para el sistema (`reservar_chipset`).
pub const HUECO_DEL_CHIPSET: (u32, u32) = (0x00A0_0000, 0x0100_0000);
/// El dueño de la reserva del hueco del chipset (no es una tarea: las tareas son direcciones pares de la memoria).
pub const DUENO_CHIPSET: u32 = 0xFFFF_FFFF;

impl<M: Memoria> Exec<M> {
    /// Recorre los trozos libres de un `MemHeader`, comprobando que están en orden y dentro de él.
    pub(crate) fn trozos(&self, mh: u32, mut f: impl FnMut(&Trozo) -> bool) -> Result<(), Fallo> {
        let abajo = self.lp(mh + memheader::MH_LOWER)?;
        let arriba = self.lp(mh + memheader::MH_UPPER)?;
        let mut enlace = mh + memheader::MH_FIRST;
        let mut c = self.l32(enlace)?;
        let mut fin_anterior = abajo;
        let mut vueltas = 0;
        while c != 0 {
            // Un enlace basura cerca de $FFFFFFFF (lo dejó un programa) es una lista rota, no un desbordamiento.
            let Some(dl) = c.checked_add(memchunk::MC_BYTES) else { return Err(Fallo::ListaRota { dir: c }) };
            let largo = self.l32(dl)?;
            let bien = c % 8 == 0
                && c >= fin_anterior
                && largo != 0
                && largo % 8 == 0
                && c.checked_add(largo).is_some_and(|f| f <= arriba);
            if !bien || vueltas > MAX_VUELTAS {
                return Err(Fallo::ListaRota { dir: c });
            }
            if !f(&Trozo { dir: c, largo, enlace }) {
                return Ok(());
            }
            fin_anterior = c + largo;
            enlace = c + memchunk::MC_NEXT;
            c = self.l32(enlace)?;
            vueltas += 1;
        }
        Ok(())
    }

    /// `Allocate`: `tamano` bytes de un `MemHeader`, el primer hueco que quepa (o el último, con `al_reves`, y su
    /// final). 0 si no cabe.
    pub fn allocate(&mut self, mh: u32, tamano: u32, al_reves: bool) -> Result<u32, Fallo> {
        if mh == 0 {
            return Err(Fallo::PunteroNulo);
        }
        self.tramo(mh, memheader::TAMANO)?;
        let Some(largo) = redondear(tamano) else { return Ok(0) };
        if largo == 0 {
            return Ok(0);
        }
        let mut elegido = None;
        self.trozos(mh, |t| {
            if t.largo >= largo {
                elegido = Some(Trozo { dir: t.dir, largo: t.largo, enlace: t.enlace });
                return al_reves;
            }
            true
        })?;
        let Some(t) = elegido else { return Ok(0) };
        let sig = self.lp(t.dir + memchunk::MC_NEXT)?;
        let dir = if t.largo == largo {
            self.e32(t.enlace, sig)?;
            t.dir
        } else if al_reves {
            self.e32(t.dir + memchunk::MC_BYTES, t.largo - largo)?;
            t.dir + t.largo - largo
        } else {
            let resto = t.dir + largo;
            self.e32(resto + memchunk::MC_NEXT, sig)?;
            self.e32(resto + memchunk::MC_BYTES, t.largo - largo)?;
            self.e32(t.enlace, resto)?;
            t.dir
        };
        let libre = self.l32(mh + memheader::MH_FREE)?;
        self.e32(mh + memheader::MH_FREE, libre.wrapping_sub(largo))?;
        Ok(dir)
    }

    /// `Deallocate`: devuelve `[dir, dir + tamano)` (ampliado a bloques de 8) a la lista de un `MemHeader`,
    /// juntándolo con los trozos libres de al lado.
    pub fn deallocate(&mut self, mh: u32, dir: u32, tamano: u32) -> Result<(), Fallo> {
        if mh == 0 {
            return Err(Fallo::PunteroNulo);
        }
        self.tramo(mh, memheader::TAMANO)?;
        if tamano == 0 {
            return Ok(());
        }
        let inicio = dir & !7;
        let fin = dir.checked_add(tamano).and_then(redondear).ok_or(Fallo::FueraDelBloque { dir })?;
        let abajo = self.lp(mh + memheader::MH_LOWER)?;
        let arriba = self.lp(mh + memheader::MH_UPPER)?;
        if inicio < abajo || fin > arriba {
            return Err(Fallo::FueraDelBloque { dir });
        }
        // El último trozo antes y el primero después.
        let mut antes: Option<(u32, u32)> = None;
        let mut enlace = mh + memheader::MH_FIRST;
        let mut despues = 0;
        self.trozos(mh, |t| {
            if t.dir < inicio {
                antes = Some((t.dir, t.largo));
                enlace = t.dir + memchunk::MC_NEXT;
                true
            } else {
                despues = t.dir;
                false
            }
        })?;
        if antes.is_some_and(|(a, l)| a + l > inicio) || (despues != 0 && despues < fin) {
            return Err(Fallo::YaLibre { dir });
        }
        // S28: lo que se suelta se borra. Así un programa no lee lo que dejó otro (textos, claves, código) en la
        // memoria libre, y lo que salte a memoria soltada encuentra ceros, no el código de antes. Un exec de verdad
        // solo pisa los 8 bytes del `MemChunk`; leer lo soltado ya era un fallo del programa.
        self.cero(inicio, fin - inicio)?;
        let (mut largo, mut sig) = (fin - inicio, despues);
        if despues != 0 && despues == fin {
            largo += self.l32(despues + memchunk::MC_BYTES)?;
            sig = self.lp(despues + memchunk::MC_NEXT)?;
        }
        match antes {
            Some((a, l)) if a + l == inicio => {
                self.e32(a + memchunk::MC_BYTES, l + largo)?;
                self.e32(a + memchunk::MC_NEXT, sig)?;
            }
            _ => {
                self.e32(inicio + memchunk::MC_NEXT, sig)?;
                self.e32(inicio + memchunk::MC_BYTES, largo)?;
                self.e32(enlace, inicio)?;
            }
        }
        let libre = self.l32(mh + memheader::MH_FREE)?;
        self.e32(mh + memheader::MH_FREE, libre.wrapping_add(fin - inicio))
    }

    /// El `MemHeader` del sistema en que está `dir`.
    fn region_de(&self, dir: u32) -> Result<Option<u32>, Fallo> {
        for mh in self.nodos(self.base + execbase::MEMLIST)? {
            let abajo = self.lp(mh + memheader::MH_LOWER)?;
            let arriba = self.lp(mh + memheader::MH_UPPER)?;
            if dir >= abajo && dir < arriba {
                return Ok(Some(mh));
            }
        }
        Ok(None)
    }

    /// Reserva con un dueño dado. La usan `AllocMem` (dueño, la tarea actual) y exec para lo suyo.
    pub(crate) fn reservar(&mut self, tamano: u32, req: u32, dueno: u32) -> Result<u32, Fallo> {
        if tamano == 0 {
            return Ok(0);
        }
        let Some(largo) = redondear(tamano) else { return Ok(0) };
        let atr = req & memf::ATRIBUTOS;
        let mut dir = 0;
        for mh in self.nodos(self.base + execbase::MEMLIST)? {
            let tiene = self.l16(mh + memheader::MH_ATTRIBUTES)? as u32;
            if tiene & atr != atr {
                continue;
            }
            dir = self.allocate(mh, largo, req & memf::REVERSE != 0)?;
            if dir != 0 {
                break;
            }
        }
        // No cabe: si la memoria puede crecer (la caja la pide a trozos), la región de arriba crece y se prueba otra
        // vez. La chip no crece.
        // Si lo crecido cae en el hueco del chipset (reservado), no basta: se crece otra vez, ya por encima.
        let mut veces = 0;
        while dir == 0 && atr & memf::CHIP == 0 && veces < 4 {
            let Some(mh) = self.crecer(largo)? else { break };
            dir = self.allocate(mh, largo, req & memf::REVERSE != 0)?;
            veces += 1;
        }
        if dir == 0 {
            return Ok(0);
        }
        if req & memf::CLEAR != 0 {
            self.cero(dir, largo)?;
        }
        self.bloques.insert(dir, Bloque { largo, dueno, vec: false });
        Ok(dir)
    }

    /// Pide a la memoria al menos `largo` bytes más y se los da a la región que acaba justo donde empieza lo nuevo
    /// (la de arriba): su `MH_UPPER` sube y el tramo nuevo entra en su lista de libres, junto al trozo libre de su
    /// final si lo hay (así cabe algo más grande que lo nuevo). Devuelve esa región, o `None`.
    fn crecer(&mut self, largo: u32) -> Result<Option<u32>, Fallo> {
        self.crecer_con(largo, true)
    }

    /// `crecer`; con `saltar`, si lo nuevo acaba dentro del hueco del chipset, sigue hasta pasarlo.
    fn crecer_con(&mut self, largo: u32, saltar: bool) -> Result<Option<u32>, Fallo> {
        let Some((antes, mut despues)) = self.mem.ampliar(largo) else { return Ok(None) };
        // Si lo nuevo acaba dentro del hueco del chipset (que se reserva), se pide de una vez lo que falta para
        // pasarlo y que quepa `largo` por encima.
        let (h0, h1) = HUECO_DEL_CHIPSET;
        if saltar && despues > h0 && despues < h1 {
            if let Some((a2, d2)) = self.mem.ampliar((h1 - despues).saturating_add(largo)) {
                if a2 == despues {
                    despues = d2;
                }
            }
        }
        let (antes, despues) = ((antes + 7) & !7, despues & !7);
        if despues <= antes {
            return Ok(None);
        }
        let mut region = None;
        for mh in self.nodos(self.base + execbase::MEMLIST)? {
            if self.lp(mh + memheader::MH_UPPER)? == antes {
                region = Some(mh);
            }
        }
        let Some(mh) = region else { return Ok(None) };
        self.e32(mh + memheader::MH_UPPER, despues)?;
        if let Some(r) = self.regiones.iter_mut().find(|r| r.1 == antes) {
            r.1 = despues;
        }
        self.deallocate(mh, antes, despues - antes)?;
        self.reservar_chipset(antes, despues)?;
        Ok(Some(mh))
    }

    /// Lo crecido que cae en las direcciones del chipset y la ROM de un Amiga (`HUECO_DEL_CHIPSET`) se reserva para
    /// el sistema en cuanto existe y no se da nunca: un programa que escribe en los registros de la CIA o de Paula
    /// (ProTracker, OctaMED) escribe ahí, en memoria de nadie, en vez de estropear la de otro. Y quien imite esos
    /// chips (una CIA, S18) puede leer ahí lo que escribió como si fueran sus registros.
    fn reservar_chipset(&mut self, antes: u32, despues: u32) -> Result<(), Fallo> {
        let (h0, h1) = HUECO_DEL_CHIPSET;
        let (a, b) = (antes.max(h0), despues.min(h1));
        if a >= b {
            return Ok(());
        }
        let sistema = self.memoria_del_sistema;
        self.memoria_del_sistema = true;
        let r = self.alloc_abs(b - a, a);
        self.memoria_del_sistema = sistema;
        // De un dueño propio, que no es ni el sistema (0) ni ninguna tarea: no cuenta como memoria del sistema que se
        // haya quedado (las pruebas de la caja la cuentan) y nadie la suelta al acabar.
        if let Ok(d) = r
            && d != 0
        {
            self.cambiar_dueno(d, DUENO_CHIPSET);
        }
        r.map(|_| ())
    }

    /// Que la memoria de la caja llegue al menos hasta `dir` (creciendo lo que haga falta, con el tope de siempre).
    /// Lo usan los recursos de la CIA: sus registros (`$BFD000`, `$BFE001`) tienen que existir, reservados, antes de
    /// que el programa escriba en ellos. Verdad si llega.
    pub fn cubrir_hasta(&mut self, dir: u32) -> Result<bool, Fallo> {
        for _ in 0..8 {
            let fin = self.regiones.iter().map(|r| r.1).max().unwrap_or(0);
            if fin >= dir {
                return Ok(true);
            }
            if self.crecer_con(dir - fin, false)?.is_none() {
                return Ok(false);
            }
        }
        Ok(self.regiones.iter().map(|r| r.1).max().unwrap_or(0) >= dir)
    }

    /// De quién es la memoria que se reserva ahora: de la tarea en marcha o, mientras corre código de una biblioteca
    /// cargada de disco (`memoria_del_sistema`), del sistema (0): la biblioteca sigue en memoria cuando acaba la tarea
    /// que la usó, y lo suyo no se puede soltar con ella.
    pub fn dueno_de_lo_nuevo(&self) -> u32 {
        if self.memoria_del_sistema { 0 } else { self.tarea_actual() }
    }

    /// Lo que se reserve desde ahora, del sistema (`si`) o de la tarea (la caja lo pone en cada llamada nativa según
    /// quién la hace).
    pub fn memoria_del_sistema(&mut self, si: bool) {
        self.memoria_del_sistema = si;
    }

    /// `AllocMem`. 0 si no hay sitio (sin llamar a los manejadores de poca memoria: aún no los hay).
    ///
    /// Si se pide chip y ya no queda, se da de la otra: en la caja no hay chipset que la lea (graphics, intuition y
    /// audio.device son nativos y ven toda la memoria), y la chip es poca (de `CHIP` de caja.h a los 2 MB, unos 700
    /// KB, frente a los casi 2 MB libres de un A1200). Titán Kaizark, con su pantalla de 640x512, se quedaba sin sitio
    /// para sus sonidos (14, unos 340 KB) y salía mudo. `AvailMem(MEMF_CHIP)` sigue diciendo la chip de verdad.
    pub fn alloc_mem(&mut self, tamano: u32, req: u32) -> Result<u32, Fallo> {
        let dueno = self.dueno_de_lo_nuevo();
        let d = self.reservar(tamano, req, dueno)?;
        if d == 0 && req & memf::CHIP != 0 {
            return self.reservar(tamano, req & !memf::CHIP, dueno);
        }
        Ok(d)
    }

    /// `AllocAbs`: reserva `[dir, dir + tamano)` (ampliado a bloques de 8) si está libre. Devuelve el principio
    /// redondeado hacia abajo, o 0.
    pub fn alloc_abs(&mut self, tamano: u32, dir: u32) -> Result<u32, Fallo> {
        if tamano == 0 {
            return Ok(0);
        }
        let inicio = dir & !7;
        let Some(fin) = dir.checked_add(tamano).and_then(redondear) else { return Ok(0) };
        let Some(mh) = self.region_de(inicio)? else { return Ok(0) };
        let mut hallado = None;
        self.trozos(mh, |t| {
            if t.dir <= inicio && t.dir + t.largo >= fin {
                hallado = Some(Trozo { dir: t.dir, largo: t.largo, enlace: t.enlace });
                return false;
            }
            t.dir < inicio
        })?;
        let Some(t) = hallado else { return Ok(0) };
        let mut sig = self.lp(t.dir + memchunk::MC_NEXT)?;
        if fin < t.dir + t.largo {
            self.e32(fin + memchunk::MC_NEXT, sig)?;
            self.e32(fin + memchunk::MC_BYTES, t.dir + t.largo - fin)?;
            sig = fin;
        }
        if inicio > t.dir {
            self.e32(t.dir + memchunk::MC_BYTES, inicio - t.dir)?;
            self.e32(t.dir + memchunk::MC_NEXT, sig)?;
        } else {
            self.e32(t.enlace, sig)?;
        }
        let libre = self.l32(mh + memheader::MH_FREE)?;
        self.e32(mh + memheader::MH_FREE, libre.wrapping_sub(fin - inicio))?;
        let dueno = self.dueno_de_lo_nuevo();
        self.bloques.insert(inicio, Bloque { largo: fin - inicio, dueno, vec: false });
        Ok(inicio)
    }

    /// `FreeMem`. Con `dir` 0 no hace nada. Lo no reservado, lo ya liberado o un tamaño que no es el reservado
    /// dan un fallo y no se toca nada (un exec de verdad corrompería su lista).
    pub fn free_mem(&mut self, dir: u32, tamano: u32) -> Result<(), Fallo> {
        if dir == 0 {
            return Ok(());
        }
        let Some(b) = self.bloques.get(&dir).copied() else {
            return Err(Fallo::NoReservado { dir });
        };
        let pedido = redondear(tamano).unwrap_or(0);
        if pedido != b.largo {
            return Err(Fallo::TamanoDistinto { dir, reservado: b.largo, pedido: tamano });
        }
        let mh = self.region_de(dir)?.ok_or(Fallo::NoReservado { dir })?;
        self.deallocate(mh, dir, b.largo)?;
        self.bloques.remove(&dir);
        Ok(())
    }

    /// `AllocVec`: como `AllocMem`, guardando el tamaño en el LONG de antes del bloque devuelto.
    pub fn alloc_vec(&mut self, tamano: u32, req: u32) -> Result<u32, Fallo> {
        let Some(total) = tamano.checked_add(4) else { return Ok(0) };
        if tamano == 0 {
            return Ok(0);
        }
        let d = self.alloc_mem(total, req)?;
        if d == 0 {
            return Ok(0);
        }
        self.e32(d, total)?;
        if let Some(b) = self.bloques.get_mut(&d) {
            b.vec = true;
        }
        Ok(d + 4)
    }

    /// `FreeVec`. Con 0 no hace nada.
    pub fn free_vec(&mut self, dir: u32) -> Result<(), Fallo> {
        if dir == 0 {
            return Ok(());
        }
        let d = dir.wrapping_sub(4);
        match self.bloques.get(&d) {
            Some(b) if b.vec => {
                let largo = b.largo;
                self.free_mem(d, largo)
            }
            Some(_) => Err(Fallo::NoEsDeAllocVec { dir }),
            None => Err(Fallo::NoReservado { dir }),
        }
    }

    /// `AvailMem`: lo libre de las regiones con esos atributos; con `MEMF_LARGEST`, el trozo libre mayor; con
    /// `MEMF_TOTAL`, el tamaño de las regiones. Si la memoria puede crecer (`Memoria::margen`), lo que no es chip
    /// cuenta también lo que le queda por crecer: un programa que mira cuánto hay antes de pedir no se asusta.
    pub fn avail_mem(&self, req: u32) -> Result<u32, Fallo> {
        let v = self.avail_mem_ahora(req)?;
        let margen = if req & memf::ATRIBUTOS & memf::CHIP == 0 { self.mem.margen() } else { 0 };
        Ok(if req & memf::LARGEST != 0 { v.max(margen) } else { v.saturating_add(margen) })
    }

    fn avail_mem_ahora(&self, req: u32) -> Result<u32, Fallo> {
        let atr = req & memf::ATRIBUTOS;
        let mut total: u32 = 0;
        for mh in self.nodos(self.base + execbase::MEMLIST)? {
            let tiene = self.l16(mh + memheader::MH_ATTRIBUTES)? as u32;
            if tiene & atr != atr {
                continue;
            }
            if req & memf::LARGEST != 0 {
                let mut mayor = 0;
                self.trozos(mh, |t| {
                    mayor = mayor.max(t.largo);
                    true
                })?;
                total = total.max(mayor);
            } else if req & memf::TOTAL != 0 {
                let abajo = self.lp(mh + memheader::MH_LOWER)?;
                let arriba = self.lp(mh + memheader::MH_UPPER)?;
                total = total.saturating_add(arriba.saturating_sub(abajo));
            } else {
                total = total.saturating_add(self.l32(mh + memheader::MH_FREE)?);
            }
        }
        Ok(total)
    }

    /// `TypeOfMem`: los atributos de la región en que está `dir`, o 0.
    pub fn type_of_mem(&self, dir: u32) -> Result<u32, Fallo> {
        match self.region_de(dir)? {
            Some(mh) => Ok(self.l16(mh + memheader::MH_ATTRIBUTES)? as u32),
            None => Ok(0),
        }
    }

    /// `AllocEntry`: reserva cada entrada de un `MemList` y devuelve una copia con las direcciones. Si una falla,
    /// suelta lo reservado y devuelve sus requisitos con el bit 31 puesto.
    pub fn alloc_entry(&mut self, ml: u32) -> Result<u32, Fallo> {
        if ml == 0 {
            return Err(Fallo::PunteroNulo);
        }
        self.tramo(ml, memlist::ML_ME)?;
        let n = self.l16(ml + memlist::ML_NUMENTRIES)? as u32;
        let largo = memlist::ML_ME + n * memlist::ME_TAMANO;
        self.tramo(ml, largo)?;
        let copia = self.alloc_mem(largo, memf::PUBLIC | memf::CLEAR)?;
        if copia == 0 {
            return Ok(0x8000_0000 | memf::PUBLIC);
        }
        self.e16(copia + memlist::ML_NUMENTRIES, n as u16)?;
        for i in 0..n {
            let e = ml + memlist::ML_ME + i * memlist::ME_TAMANO;
            let req = self.l32(e + memlist::ME_REQS)?;
            let tam = self.l32(e + memlist::ME_LENGTH)?;
            let d = if tam == 0 { 0 } else { self.alloc_mem(tam, req)? };
            if d == 0 && tam != 0 {
                for j in 0..i {
                    let c = copia + memlist::ML_ME + j * memlist::ME_TAMANO;
                    let (a, t) = (self.l32(c + memlist::ME_ADDR)?, self.l32(c + memlist::ME_LENGTH)?);
                    self.free_mem(a, t)?;
                }
                self.free_mem(copia, largo)?;
                return Ok(0x8000_0000 | req);
            }
            let c = copia + memlist::ML_ME + i * memlist::ME_TAMANO;
            self.e32(c + memlist::ME_ADDR, d)?;
            self.e32(c + memlist::ME_LENGTH, tam)?;
        }
        Ok(copia)
    }

    /// `FreeEntry`: libera cada entrada de un `MemList` y el propio `MemList`.
    pub fn free_entry(&mut self, ml: u32) -> Result<(), Fallo> {
        if ml == 0 {
            return Err(Fallo::PunteroNulo);
        }
        self.tramo(ml, memlist::ML_ME)?;
        let n = self.l16(ml + memlist::ML_NUMENTRIES)? as u32;
        self.tramo(ml, memlist::ML_ME + n * memlist::ME_TAMANO)?;
        let mut primero = Ok(());
        for i in 0..n {
            let e = ml + memlist::ML_ME + i * memlist::ME_TAMANO;
            let (a, t) = (self.l32(e + memlist::ME_ADDR)?, self.l32(e + memlist::ME_LENGTH)?);
            if let Err(f) = self.free_mem(a, t)
                && primero.is_ok()
            {
                primero = Err(f);
            }
        }
        self.free_mem(ml, memlist::ML_NODE + memlist::ML_ME + n * memlist::ME_TAMANO)?;
        primero
    }

    /// `CopyMem`: copia `largo` bytes. Si los tramos se solapan, copia bien (exec no lo promete).
    pub fn copy_mem(&mut self, origen: u32, destino: u32, largo: u32) -> Result<(), Fallo> {
        if largo == 0 {
            return Ok(());
        }
        self.tramo(origen, largo)?;
        self.tramo(destino, largo)?;
        let datos = alloc::vec::Vec::from(self.mem.leer(origen, largo)?);
        self.mem.leer_mut(destino, largo)?.copy_from_slice(&datos);
        Ok(())
    }

    /// Si `[dir, dir + largo)` está dentro de un bloque reservado, o fuera de la memoria repartible (la zona del
    /// sistema): lo que se puede usar. Si cae en memoria libre, no.
    pub(crate) fn memoria_viva(&self, dir: u32, largo: u32) -> bool {
        let Some(fin) = dir.checked_add(largo) else { return false };
        if self.tramo(dir, largo).is_err() {
            return false;
        }
        if !self.regiones.iter().any(|&(a, b)| dir < b && fin > a) {
            return true;
        }
        match self.bloques.range(..=dir).next_back() {
            Some((&d, b)) => fin <= d + b.largo,
            None => false,
        }
    }

    /// Tipo de nodo, para los avisos: lo que hay en `ln_Type`.
    pub(crate) fn tipo(&self, n: u32) -> Result<u8, Fallo> {
        self.l8(n + node::LN_TYPE)
    }
}
