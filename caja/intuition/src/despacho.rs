//! La tabla de llamadas: número de función nativa → función de graphics o de intuition, con los registros del
//! `.fd`. Un fallo se apunta como aviso y la función devuelve lo que devolvería al fallar (0, o -1 en las que
//! lo dicen sus autodocs), sin tumbar la caja. Lo que aún no está hecho da el aviso `NoImplementada` y D0 = 0.

use caja_exec::{Accion, Exec, Memoria, Registros};

use crate::acceso::{Acceso, palabra};
use crate::estructuras::{rastport as rp_, window as win};
use crate::lvo::{GRAPHICS as G, INTUITION as I, fila};
use crate::regiones::Op;
use crate::{CajaGrafica, Compositor, Fallo};

macro_rules! filas {
    ($tabla:ident; $($c:ident = $n:literal),* $(,)?) => { $(const $c: usize = fila(&$tabla, $n);)* };
}

filas!(G;
    BLTBITMAP = "BltBitMap", BLTTEMPLATE = "BltTemplate", CLEAREOL = "ClearEOL", CLEARSCREEN = "ClearScreen",
    TEXTLENGTH = "TextLength", TEXT = "Text", SETFONT = "SetFont", OPENFONT = "OpenFont", CLOSEFONT = "CloseFont",
    ADDFONT = "AddFont", REMFONT = "RemFont", EXTENDFONT = "ExtendFont", STRIPFONT = "StripFont",
    BITMAPSCALE = "BitMapScale", SCALERDIV = "ScalerDiv",
    ASKSOFTSTYLE = "AskSoftStyle", SETSOFTSTYLE = "SetSoftStyle", LOADRGB4 = "LoadRGB4",
    INITRASTPORT = "InitRastPort", MOVE = "Move", DRAW = "Draw", RECTFILL = "RectFill", WRITEPIXEL = "WritePixel",
    READPIXEL = "ReadPixel", SETRAST = "SetRast", SCROLLRASTER = "ScrollRaster", SCROLLRASTERBF = "ScrollRasterBF",
    SETAPEN = "SetAPen", SETBPEN = "SetBPen", SETDRMD = "SetDrMd", SETRGB4 = "SetRGB4", INITBITMAP = "InitBitMap",
    ALLOCRASTER = "AllocRaster", FREERASTER = "FreeRaster", ASKFONT = "AskFont", GETRGB4 = "GetRGB4",
    POLYDRAW = "PolyDraw", BLTCLEAR = "BltClear", CLIPBLIT = "ClipBlit", WAITTOF = "WaitTOF", WAITBLIT = "WaitBlit",
    OWNBLITTER = "OwnBlitter", DISOWNBLITTER = "DisownBlitter", GETCOLORMAP = "GetColorMap",
    FREECOLORMAP = "FreeColorMap", BLTBITMAPRASTPORT = "BltBitMapRastPort", SETRGB4CM = "SetRGB4CM",
    SETRGB32 = "SetRGB32", GETRGB32 = "GetRGB32", LOADRGB32 = "LoadRGB32", SETRGB32CM = "SetRGB32CM",
    SETABPENDRMD = "SetABPenDrMd", GETAPEN = "GetAPen", GETBPEN = "GetBPen", GETDRMD = "GetDrMd",
    GETOUTLINEPEN = "GetOutlinePen", SETOUTLINEPEN = "SetOutlinePen", SETWRITEMASK = "SetWriteMask",
    SETMAXPEN = "SetMaxPen", ALLOCBITMAP = "AllocBitMap", FREEBITMAP = "FreeBitMap", GETBITMAPATTR = "GetBitMapAttr",
    RELEASEPEN = "ReleasePen", OBTAINPEN = "ObtainPen", OBTAINBESTPENA = "ObtainBestPenA", FINDCOLOR = "FindColor",
    WRITECHUNKYPIXELS = "WriteChunkyPixels", VBEAMPOS = "VBeamPos", GETVPMODEID = "GetVPModeID", VIDEOCONTROL = "VideoControl", GFXLOOKUP = "GfxLookUp",
    TEXTEXTENT = "TextExtent", TEXTFIT = "TextFit", LOCKLAYERROM = "LockLayerRom", UNLOCKLAYERROM = "UnlockLayerRom",
    ATTEMPTLOCKLAYERROM = "AttemptLockLayerRom", ERASERECT = "EraseRect", LOADVIEW = "LoadView",
    SETRPATTRSA = "SetRPAttrsA", GETDISPLAYINFODATA = "GetDisplayInfoData",
    WEIGHTAMATCH = "WeighTAMatch", NEWREGION = "NewRegion", DISPOSEREGION = "DisposeRegion",
    CLEARREGION = "ClearRegion", ORRECTREGION = "OrRectRegion", ANDRECTREGION = "AndRectRegion",
    CLEARRECTREGION = "ClearRectRegion", XORRECTREGION = "XorRectRegion", ORREGIONREGION = "OrRegionRegion",
    ANDREGIONREGION = "AndRegionRegion", XORREGIONREGION = "XorRegionRegion",
    BLTMASKBITMAPRASTPORT = "BltMaskBitMapRastPort", INITAREA = "InitArea", INITTMPRAS = "InitTmpRas",
    AREAMOVE = "AreaMove", AREADRAW = "AreaDraw", AREAELLIPSE = "AreaEllipse", AREAEND = "AreaEnd",
    DRAWELLIPSE = "DrawEllipse",
    READPIXELLINE8 = "ReadPixelLine8", WRITEPIXELLINE8 = "WritePixelLine8", READPIXELARRAY8 = "ReadPixelArray8",
    WRITEPIXELARRAY8 = "WritePixelArray8", FINDDISPLAYINFO = "FindDisplayInfo", NEXTDISPLAYINFO = "NextDisplayInfo",
    MODENOTAVAILABLE = "ModeNotAvailable", BESTMODEIDA = "BestModeIDA",
);

filas!(I;
    OPENWINDOW = "OpenWindow", CLOSEWINDOW = "CloseWindow", OPENWINDOWTAGLIST = "OpenWindowTagList",
    REFRESHWINDOWFRAME = "RefreshWindowFrame", SETWINDOWTITLES = "SetWindowTitles", MODIFYIDCMP = "ModifyIDCMP",
    ACTIVATEWINDOW = "ActivateWindow", WINDOWTOFRONT = "WindowToFront", WINDOWTOBACK = "WindowToBack",
    MOVEWINDOW = "MoveWindow", SIZEWINDOW = "SizeWindow", CHANGEWINDOWBOX = "ChangeWindowBox",
    WINDOWLIMITS = "WindowLimits", BEGINREFRESH = "BeginRefresh", ENDREFRESH = "EndRefresh",
    LOCKPUBSCREEN = "LockPubScreen", UNLOCKPUBSCREEN = "UnlockPubScreen", GETSCREENDATA = "GetScreenData",
    GETSCREENDRAWINFO = "GetScreenDrawInfo", FREESCREENDRAWINFO = "FreeScreenDrawInfo",
    VIEWPORTADDRESS = "ViewPortAddress", CURRENTTIME = "CurrentTime", DISPLAYBEEP = "DisplayBeep",
    SETMENUSTRIP = "SetMenuStrip", CLEARMENUSTRIP = "ClearMenuStrip", RESETMENUSTRIP = "ResetMenuStrip",
    SETPOINTER = "SetPointer", CLEARPOINTER = "ClearPointer", SETWINDOWPOINTERA = "SetWindowPointerA",
    SCREENTOFRONT = "ScreenToFront", SCREENTOBACK = "ScreenToBack", SCREENDEPTH = "ScreenDepth",
    MOVESCREEN = "MoveScreen", SCREENPOSITION = "ScreenPosition",
    ADDGADGET = "AddGadget", REMOVEGADGET = "RemoveGadget", ADDGLIST = "AddGList", REMOVEGLIST = "RemoveGList",
    REFRESHGLIST = "RefreshGList", REFRESHGADGETS = "RefreshGadgets", ONGADGET = "OnGadget", OFFGADGET = "OffGadget",
    ITEMADDRESS = "ItemAddress", ONMENU = "OnMenu", OFFMENU = "OffMenu", OPENSCREENTAGLIST = "OpenScreenTagList",
    OPENSCREEN = "OpenScreen", CLOSESCREEN = "CloseScreen", GETDEFAULTPUBSCREEN = "GetDefaultPubScreen",
    INTUITEXTLENGTH = "IntuiTextLength", EASYREQUESTARGS = "EasyRequestArgs", AUTOREQUEST = "AutoRequest",
    PRINTITEXT = "PrintIText", GETPREFS = "GetPrefs", GETDEFPREFS = "GetDefPrefs", MODIFYPROP = "ModifyProp",
    NEWMODIFYPROP = "NewModifyProp", DRAWIMAGE = "DrawImage", DISPLAYALERT = "DisplayAlert",
    TIMEDDISPLAYALERT = "TimedDisplayAlert", INITREQUESTER = "InitRequester", REQUEST = "Request",
    ENDREQUEST = "EndRequest",
    PUBSCREENSTATUS = "PubScreenStatus", LOCKPUBSCREENLIST = "LockPubScreenList",
    UNLOCKPUBSCREENLIST = "UnlockPubScreenList", NEXTPUBSCREEN = "NextPubScreen", SETDEFAULTPUBSCREEN = "SetDefaultPubScreen",
    SETPUBSCREENMODES = "SetPubScreenModes", LOCKIBASE = "LockIBase", UNLOCKIBASE = "UnlockIBase", REPORTMOUSE = "ReportMouse", DOUBLECLICK = "DoubleClick",
    DRAWBORDER = "DrawBorder", OBTAINGIRPORT = "ObtainGIRPort", RELEASEGIRPORT = "ReleaseGIRPort",
    ACTIVATEGADGET = "ActivateGadget",
    ALLOCSCREENBUFFER = "AllocScreenBuffer", FREESCREENBUFFER = "FreeScreenBuffer", CHANGESCREENBUFFER = "ChangeScreenBuffer",
);

/// Las funciones que devuelven -1 al fallar.
fn falla_con_menos_uno(lib_gfx: bool, f: usize) -> bool {
    lib_gfx && matches!(f, READPIXEL | WRITEPIXEL | OBTAINPEN | OBTAINBESTPENA | GETRGB4 | AREAMOVE | AREADRAW | AREAELLIPSE | AREAEND)
}

impl<C: Compositor> CajaGrafica<C> {
    /// Llama a la función nativa `n` con los registros de la tarea actual. Es lo que hace la caja cuando exec
    /// devuelve `Accion::Ajena` y `n` es de graphics o de intuition; con otro número devuelve `Accion::Ajena`.
    /// La caja no tiene que repetir ninguna: no bloquean (el `Accion::Ceder` es por haber despertado a otra).
    pub fn llamar<M: Memoria>(&mut self, ex: &mut Exec<M>, n: u16, r: &mut Registros) -> Accion {
        let (g0, i0) = (self.numeros.graphics, self.numeros.intuition);
        if n == self.numeros.intuition + EASYREQUESTARGS as u16 {
            // Bloquea a la tarea hasta que pulsen un botón (requester.rs).
            return self.easy_request(ex, r);
        }
        if n == self.numeros.intuition + AUTOREQUEST as u16 {
            return self.auto_request(ex, r);
        }
        if n == self.numeros.intuition + DISPLAYALERT as u16 || n == self.numeros.intuition + TIMEDDISPLAYALERT as u16 {
            return self.display_alert(ex, r);
        }
        if let Some(f) = self.es_gadtools(n) {
            match self.llamar_gadtools(ex, f, r) {
                Ok(v) => r.d[0] = v,
                Err(e) => {
                    self.avisar(ex, crate::lvo::GADTOOLS[f].0, e);
                    r.d[0] = 0;
                }
            }
            return Accion::Seguir;
        }
        if let Some(f) = self.es_cgx(n) {
            match self.llamar_cgx(ex, f, r) {
                Ok(v) => r.d[0] = v,
                Err(e) => {
                    self.avisar(ex, crate::cgx::FUNCIONES[f], e);
                    // WriteRGBPixel dice -1 al fallar; las demás, 0.
                    r.d[0] = if crate::cgx::FUNCIONES[f] == "WriteRGBPixel" { u32::MAX } else { 0 };
                }
            }
            return Accion::Seguir;
        }
        if let Some(f) = self.es_p96(n) {
            match self.llamar_p96(ex, f, r) {
                Ok(v) => r.d[0] = v,
                Err(e) => {
                    self.avisar(ex, crate::p96::FUNCIONES[f], e);
                    r.d[0] = 0;
                }
            }
            return Accion::Seguir;
        }
        if let Some((de_layers, f)) = self.es_capas(n) {
            let res = if de_layers { self.llamar_layers(ex, f, r) } else { self.llamar_keymap(ex, f, r) };
            match res {
                Ok(v) => r.d[0] = v,
                Err(e) => {
                    let nombre = if de_layers { crate::capas::LAYERS[f] } else { crate::capas::KEYMAP[f] };
                    self.avisar(ex, nombre, e);
                    r.d[0] = 0;
                }
            }
            return Accion::Seguir;
        }
        let (gfx, f) = if n >= g0 && ((n - g0) as usize) < G.len() {
            (true, (n - g0) as usize)
        } else if n >= i0 && ((n - i0) as usize) < I.len() {
            (false, (n - i0) as usize)
        } else {
            return Accion::Ajena;
        };
        let res = if gfx { self.llamar_graphics(ex, f, r) } else { self.llamar_intuition(ex, f, r) };
        match res {
            Ok(v) => {
                r.d[0] = v;
                Accion::Seguir
            }
            Err(e) => {
                let nombre = if gfx { G[f].0 } else { I[f].0 };
                self.avisar(ex, nombre, e);
                r.d[0] = if falla_con_menos_uno(gfx, f) { u32::MAX } else { 0 };
                Accion::Seguir
            }
        }
    }

    fn llamar_graphics<M: Memoria>(&mut self, ex: &mut Exec<M>, f: usize, r: &mut Registros) -> Result<u32, Fallo> {
        let (d, a) = (r.d, r.a);
        let w = |i: usize| palabra(d[i]);
        Ok(match f {
            BLTBITMAP => {
                self.blt_bit_map(ex, a[0], w(0), w(1), a[1], w(2), w(3), w(4), w(5), d[6] as u8, d[7] as u8)?
            }
            BLTTEMPLATE => {
                self.blt_template(ex, a[0], d[0], palabra(d[1]), a[1], w(2), w(3), w(4), w(5))?;
                0
            }
            CLEAREOL => {
                self.clear_eol(ex, a[1])?;
                0
            }
            CLEARSCREEN => {
                self.clear_screen(ex, a[1])?;
                0
            }
            TEXTLENGTH => self.text_length(ex, a[1], a[0], d[0])?,
            // El relleno de áreas (areas.rs). InitArea(areainfo, buffer, max)(a0/a1/d0); InitTmpRas(tmpras, buffer,
            // size)(a0/a1/d0); AreaMove/AreaDraw(rp, x, y)(a1/d0/d1); AreaEllipse(rp, cx, cy, a, b)(a1/d0-d3);
            // AreaEnd(rp)(a1).
            INITAREA => {
                self.init_area(ex, a[0], a[1], d[0])?;
                0
            }
            INITTMPRAS => self.init_tmp_ras(ex, a[0], a[1], d[0])?,
            AREAMOVE => self.area_move(ex, a[1], w(0), w(1))?,
            AREADRAW => self.area_draw(ex, a[1], w(0), w(1))?,
            AREAELLIPSE => self.area_ellipse(ex, a[1], w(0), w(1), w(2), w(3))?,
            // DrawEllipse(rp, cx, cy, a, b)(a1/d0-d3): el borde, con la pluma A (el radar de Titán Kaizark).
            DRAWELLIPSE => {
                self.draw_ellipse(ex, a[1], w(0), w(1), w(2), w(3))?;
                0
            }
            AREAEND => self.area_end(ex, a[1])?,
            // Las regiones (regiones.rs): la región en a0 y el rectángulo (o la región de origen) en a1.
            NEWREGION => self.new_region(ex)?,
            DISPOSEREGION => {
                self.dispose_region(ex, a[0])?;
                0
            }
            CLEARREGION => {
                self.clear_region(ex, a[0])?;
                0
            }
            ORRECTREGION => self.rect_region(ex, a[0], a[1], Op::O)?,
            // AndRectRegion no devuelve nada (V39: void).
            ANDRECTREGION => {
                self.rect_region(ex, a[0], a[1], Op::Y)?;
                0
            }
            CLEARRECTREGION => self.rect_region(ex, a[0], a[1], Op::Menos)?,
            XORRECTREGION => self.rect_region(ex, a[0], a[1], Op::Xor)?,
            // OrRegionRegion(srcRegion, destRegion)(a0/a1): dest = dest op src.
            ORREGIONREGION => self.region_region(ex, a[0], a[1], Op::O)?,
            ANDREGIONREGION => self.region_region(ex, a[0], a[1], Op::Y)?,
            XORREGIONREGION => self.region_region(ex, a[0], a[1], Op::Xor)?,
            // GetDisplayInfoData(handle, buf, size, tagID, displayID)(a0/a1/d0/d1/d2): bytes copiados, o 0.
            // GetDisplayInfoData(handle, buf, size, tagID, displayID)(a0/a1/d0/d1/d2): el handle, si lo hay, manda.
            GETDISPLAYINFODATA => {
                let id = if a[0] != 0 { a[0] } else { d[2] };
                self.get_display_info_data(ex, a[1], d[0], d[1], id)?
            }
            FINDDISPLAYINFO => self.find_display_info(d[0]),
            NEXTDISPLAYINFO => self.next_display_info(d[0]),
            MODENOTAVAILABLE => self.mode_not_available(d[0]),
            BESTMODEIDA => self.best_mode_id_a(ex, a[0])?,
            // WeighTAMatch(reqTextAttr, targetTextAttr, targetTags)(a0/a1/a2): cuánto se parecen dos fuentes.
            WEIGHTAMATCH => self.weigh_ta_match(ex, a[0], a[1])?,
            // TextExtent(rp, string, count, textExtent)(a1/a0/d0/a2)
            TEXTEXTENT => {
                self.text_extent(ex, a[1], a[0], d[0], a[2])?;
                0
            }
            // TextFit(rp, string, strLen, textExtent, constrainingExtent, strDirection, constrainingBitWidth,
            // constrainingBitHeight)(a1/a0/d0/a2/a3/d1/d2/d3)
            TEXTFIT => self.text_fit(ex, a[1], a[0], d[0], a[2], a[3], w(1), d[2], d[3])?,
            // EraseRect(rp, xMin, yMin, xMax, yMax)(a1/d0/d1/d2/d3)
            ERASERECT => {
                self.erase_rect(ex, a[1], crate::lienzo::Rect::nuevo(w(0), w(1), w(2), w(3)))?;
                0
            }
            // LockLayerRom(layer)(a5), UnlockLayerRom(layer)(a5), AttemptLockLayerRom(layer)(a5): como los cerrojos de
            // layers.library (`capas.rs`), no esperan (en la caja hay una sola tarea 68k a la vez); el intento siempre
            // consigue el cerrojo (TRUE). Lo dice el oráculo (`pruebas68k/capa2.c`): libre o ya de la misma tarea, TRUE.
            // ProTracker 4.1 no pintaba su pantalla RTG sin él.
            LOCKLAYERROM | UNLOCKLAYERROM => 0,
            ATTEMPTLOCKLAYERROM => (a[5] != 0) as u32,
            // LoadView(view)(a1)
            LOADVIEW => {
                self.load_view(ex, a[1])?;
                0
            }
            // SetRPAttrsA(rp, tags)(a0/a1): fuente y plumas (lo demás de rpattr.h no cambia nada aquí: la máscara de
            // escritura y la pluma máxima no se usan, y DrawBounds es solo para leer).
            SETRPATTRSA => {
                self.leer_rp(ex, a[0])?;
                for (tag, v) in crate::gadtools::leer_etiquetas(ex, a[1])? {
                    match tag {
                        0x8000_0000 => self.set_font(ex, a[0], v)?,
                        0x8000_0002 => self.set_a_pen(ex, a[0], v)?,
                        0x8000_0003 => self.set_b_pen(ex, a[0], v)?,
                        0x8000_0004 => self.set_dr_md(ex, a[0], v)?,
                        _ => {}
                    }
                }
                0
            }
            TEXT => {
                self.text(ex, a[1], a[0], d[0])?;
                0
            }
            SETFONT => {
                self.set_font(ex, a[1], a[0])?;
                0
            }
            OPENFONT => self.open_font(ex, a[0])?,
            // BitMapScale(bitScaleArgs)(a0) y ScalerDiv(factor, numerator, denominator)(d0/d1/d2): graphics.rs.
            BITMAPSCALE => {
                self.bit_map_scale(ex, a[0])?;
                0
            }
            SCALERDIV => crate::graphics::scaler_div(d[0], d[1], d[2]),
            // ExtendFont(font, fontTags)(a0/a1) y StripFont(font)(a0): graphics.rs.
            EXTENDFONT => self.extend_font(ex, a[0], a[1])?,
            STRIPFONT => {
                self.strip_font(ex, a[0])?;
                0
            }
            // AddFont(textFont)(a1): a la lista de fuentes del sistema (la que mira OpenFont); RemFont la quita. Una
            // fuente que no se puede leer entera, o que ya está en la lista, no entra.
            ADDFONT => {
                self.leer_fuente(ex, a[1])?;
                if ex.nodos(self.gfx.base + crate::estructuras::gfxbase::TEXTFONTS)?.contains(&a[1]) {
                    return Err(Fallo::FuenteMala { dir: a[1] });
                }
                ex.add_head(self.gfx.base + crate::estructuras::gfxbase::TEXTFONTS, a[1])?;
                0
            }
            REMFONT => {
                if !ex.nodos(self.gfx.base + crate::estructuras::gfxbase::TEXTFONTS)?.contains(&a[1]) {
                    return Err(Fallo::FuenteMala { dir: a[1] });
                }
                ex.remove(a[1])?;
                0
            }
            CLOSEFONT => {
                self.close_font(ex, a[1])?;
                0
            }
            // Sin estilos algorítmicos todavía (negrita, cursiva, subrayado): ninguno disponible.
            // AskSoftStyle(rp)(a1)
            ASKSOFTSTYLE => self.ask_soft_style(ex, a[1])?,
            // SetSoftStyle(rp, style, enable)(a1/d0/d1)
            SETSOFTSTYLE => self.set_soft_style(ex, a[1], d[0], d[1])?,
            LOADRGB4 => {
                self.load_rgb4(ex, a[0], a[1], d[0])?;
                0
            }
            INITRASTPORT => {
                self.init_rast_port(ex, a[1])?;
                0
            }
            MOVE => {
                self.mover(ex, a[1], w(0), w(1))?;
                0
            }
            DRAW => {
                self.draw(ex, a[1], w(0), w(1))?;
                0
            }
            RECTFILL => {
                self.rect_fill(ex, a[1], w(0), w(1), w(2), w(3))?;
                0
            }
            WRITEPIXEL => self.write_pixel(ex, a[1], w(0), w(1))? as u32,
            READPIXEL => self.read_pixel(ex, a[1], w(0), w(1))? as u32,
            READPIXELLINE8 | WRITEPIXELLINE8 | READPIXELARRAY8 | WRITEPIXELARRAY8 => {
                // Las de una línea: (x, y, ancho); las de un rectángulo: (x0, y0, x1, y1), filas de 16 en 16 bytes.
                let linea = matches!(f, READPIXELLINE8 | WRITEPIXELLINE8);
                let (an, al) = if linea { (d[2] as u16 as i32, 1) } else { (w(2) - w(0) + 1, w(3) - w(1) + 1) };
                let leer = matches!(f, READPIXELLINE8 | READPIXELARRAY8);
                self.pixeles8(ex, a[0], w(0), w(1), an, al, a[2], leer)?
            }
            SETRAST => {
                self.set_rast(ex, a[1], d[0])?;
                0
            }
            SCROLLRASTER | SCROLLRASTERBF => {
                self.scroll_raster(ex, a[1], w(0), w(1), w(2), w(3), w(4), w(5))?;
                0
            }
            SETAPEN => {
                self.set_a_pen(ex, a[1], d[0])?;
                0
            }
            SETBPEN => {
                self.set_b_pen(ex, a[1], d[0])?;
                0
            }
            SETDRMD => {
                self.set_dr_md(ex, a[1], d[0])?;
                0
            }
            SETABPENDRMD => {
                self.set_a_pen(ex, a[1], d[0])?;
                self.set_b_pen(ex, a[1], d[1])?;
                self.set_dr_md(ex, a[1], d[2])?;
                0
            }
            GETAPEN | GETBPEN | GETDRMD | GETOUTLINEPEN => {
                let i = self.leer_rp(ex, a[0])?;
                match f {
                    GETAPEN => i.fg as u32,
                    GETBPEN => i.bg as u32,
                    GETDRMD => i.modo as u32,
                    _ => ex.l8(a[0] + rp_::AOLPEN)? as u32,
                }
            }
            SETOUTLINEPEN => self.set_outline_pen(ex, a[0], d[0])?,
            SETWRITEMASK => self.set_write_mask(ex, a[0], d[0])?,
            SETMAXPEN => {
                self.leer_rp(ex, a[0])?;
                0
            }
            SETRGB4 => {
                self.set_rgb4(ex, a[0], d[0], d[1], d[2], d[3])?;
                0
            }
            SETRGB4CM => {
                self.set_rgb4_cm(ex, a[0], d[0], d[1], d[2], d[3])?;
                0
            }
            SETRGB32 => {
                self.set_rgb32(ex, a[0], d[0], d[1], d[2], d[3])?;
                0
            }
            SETRGB32CM => {
                self.set_rgb32_cm(ex, a[0], d[0], d[1], d[2], d[3])?;
                0
            }
            LOADRGB32 => {
                self.load_rgb32(ex, a[0], a[1])?;
                0
            }
            GETRGB4 => self.get_rgb4(ex, a[0], d[0])? as u32,
            GETRGB32 => {
                self.get_rgb32(ex, a[0], d[0], d[1], a[1])?;
                0
            }
            GETCOLORMAP => self.get_color_map(ex, d[0])?,
            FREECOLORMAP => {
                self.free_color_map(ex, a[0])?;
                0
            }
            OBTAINPEN => self.obtain_pen(ex, a[0], d[0] as i32, d[1], d[2], d[3])? as u32,
            OBTAINBESTPENA => self.find_color(a[0], d[1], d[2], d[3], -1)?,
            FINDCOLOR => self.find_color(a[3], d[1], d[2], d[3], d[4] as i32)?,
            RELEASEPEN => {
                self.release_pen(a[0], d[0]);
                0
            }
            INITBITMAP => {
                self.init_bit_map(ex, a[0], d[0], d[1], d[2])?;
                0
            }
            ALLOCRASTER => self.alloc_raster(ex, d[0], d[1])?,
            FREERASTER => {
                self.free_raster(ex, a[0], d[0], d[1])?;
                0
            }
            ALLOCBITMAP => self.alloc_bit_map(ex, d[0], d[1], d[2], d[3], a[0])?,
            FREEBITMAP => {
                self.free_bit_map(ex, a[0])?;
                0
            }
            GETBITMAPATTR => self.get_bit_map_attr(ex, a[0], d[1])?,
            ASKFONT => {
                self.ask_font(ex, a[1], a[0])?;
                0
            }
            POLYDRAW => {
                self.poly_draw(ex, a[1], d[0], a[0])?;
                0
            }
            BLTCLEAR => {
                self.blt_clear(ex, a[1], d[0], d[1])?;
                0
            }
            CLIPBLIT => {
                self.clip_blit(ex, a[0], true, w(0), w(1), a[1], w(2), w(3), w(4), w(5), d[6] as u8)?;
                0
            }
            // BltMaskBitMapRastPort(srcbm, x, y, destrp, x, y, w, h, minterm, bltmask)(a0/d0/d1/a1/d2/d3/d4/d5/d6/a2)
            BLTMASKBITMAPRASTPORT => {
                self.blt_mask_bit_map_rast_port(ex, a[0], w(0), w(1), a[1], w(2), w(3), w(4), w(5), d[6] as u8, a[2])?;
                0
            }
            BLTBITMAPRASTPORT => {
                self.clip_blit(ex, a[0], false, w(0), w(1), a[1], w(2), w(3), w(4), w(5), d[6] as u8)?;
                0
            }
            WRITECHUNKYPIXELS => {
                self.write_chunky_pixels(ex, a[0], w(0), w(1), w(2), w(3), a[2], d[4] as i32)?;
                0
            }
            // No hay blitter ni barrido: no se espera a nada (provisional: WaitTOF debería esperar al cuadro).
            WAITTOF | WAITBLIT | OWNBLITTER | DISOWNBLITTER | VBEAMPOS => 0,
            // El modo de la pantalla: "PAL:HighRes" (PAL_MONITOR_ID | HIRES_KEY), el del Workbench de un A1200.
            GETVPMODEID => self.modo_de_vp(a[0]),
            // VideoControl(colorMap, tags)(a0/a1): `video_control`.
            VIDEOCONTROL => self.video_control(ex, a[0], a[1])?,
            // GfxLookUp(node)(a0): lo que se asoció a `node` con GfxAssociate, que la caja no tiene: nada (el oráculo,
            // `pruebas68k/video.c`: con el ViewPort de la pantalla de Workbench, NULL también en el Kickstart).
            GFXLOOKUP => 0,
            _ => return Err(Fallo::NoImplementada { n: self.numeros.graphics + f as u16 }),
        })
    }

    fn llamar_intuition<M: Memoria>(&mut self, ex: &mut Exec<M>, f: usize, r: &mut Registros) -> Result<u32, Fallo> {
        let (d, a) = (r.d, r.a);
        let w = |i: usize| palabra(d[i]);
        let hecho = |res: Result<(), Fallo>| res.map(|_| 0u32);
        match f {
            OPENWINDOW => self.open_window_tag_list(ex, a[0], 0),
            OPENWINDOWTAGLIST => self.open_window_tag_list(ex, a[0], a[1]),
            CLOSEWINDOW => {
                if a[0] == 0 {
                    return Ok(0);
                }
                hecho(self.close_window(ex, a[0]))
            }
            REFRESHWINDOWFRAME => hecho(self.refresh_window_frame(ex, a[0])),
            SETWINDOWTITLES => hecho(self.set_window_titles(ex, a[0], a[1], a[2])),
            MODIFYIDCMP => self.modify_idcmp(ex, a[0], d[0]),
            ACTIVATEWINDOW => hecho(self.activate_window(a[0])),
            WINDOWTOFRONT => hecho(self.window_to_front(a[0])),
            WINDOWTOBACK => hecho(self.window_to_back(a[0])),
            MOVEWINDOW => hecho(self.move_window(ex, a[0], w(0), w(1))),
            SIZEWINDOW => hecho(self.size_window(a[0], w(0), w(1))),
            CHANGEWINDOWBOX => hecho(self.change_window_box(a[0], w(0), w(1), w(2), w(3))),
            WINDOWLIMITS => self.window_limits(ex, a[0], w(0), w(1), w(2), w(3)),
            BEGINREFRESH => hecho(self.ventana(a[0]).map(|_| ())),
            ENDREFRESH => hecho(self.end_refresh(ex, a[0], d[0] != 0)),
            LOCKPUBSCREEN => self.lock_pub_screen(ex, a[0]),
            UNLOCKPUBSCREEN => hecho(self.unlock_pub_screen(ex, a[0], a[1])),
            GETSCREENDATA => self.get_screen_data(ex, a[0], d[0], d[1], a[1]),
            GETSCREENDRAWINFO => self.get_screen_draw_info(a[0]),
            FREESCREENDRAWINFO => Ok(0),
            VIEWPORTADDRESS => self.view_port_address(a[0]),
            CURRENTTIME => hecho(self.current_time(ex, a[0], a[1])),
            DISPLAYBEEP => {
                self.comp.pitido();
                Ok(0)
            }
            // Los menús salen con el botón derecho (menus.rs).
            SETMENUSTRIP | RESETMENUSTRIP => {
                self.ventana(a[0])?;
                ex.e32(a[0] + win::MENUSTRIP, a[1])?;
                Ok(1)
            }
            CLEARMENUSTRIP => {
                self.ventana(a[0])?;
                self.menu_ventana_cerrada(a[0]);
                ex.e32(a[0] + win::MENUSTRIP, 0)?;
                Ok(0)
            }
            // El puntero es el del escritorio (provisional).
            SETPOINTER | CLEARPOINTER | SETWINDOWPOINTERA => hecho(self.ventana(a[0]).map(|_| ())),
            // ScreenToFront(screen)(a0), ScreenToBack(screen)(a0), ScreenDepth(screen, flags, reserved)(a0/d0/a1):
            // `apilado.rs`.
            SCREENTOFRONT | SCREENTOBACK => hecho(self.screen_depth(ex, a[0], f == SCREENTOFRONT)),
            SCREENDEPTH => hecho(self.screen_depth_flags(ex, a[0], d[0])),
            // MoveScreen(screen, dx, dy)(a0/d0/d1), ScreenPosition(screen, flags, x1, y1, x2, y2)(a0/d0/d1/d2/d3/d4).
            MOVESCREEN => hecho(self.move_screen(ex, a[0], w(0), w(1))),
            SCREENPOSITION => hecho(self.screen_position(ex, a[0], d[0], d[1] as i32, d[2] as i32)),
            ADDGADGET => self.add_g_list(ex, a[0], a[1], palabra(d[0]), 1),
            ADDGLIST => self.add_g_list(ex, a[0], a[1], palabra(d[0]), palabra(d[1])),
            REMOVEGADGET => self.remove_g_list(ex, a[0], a[1], 1),
            REMOVEGLIST => self.remove_g_list(ex, a[0], a[1], palabra(d[0])),
            REFRESHGLIST => {
                self.ventana(a[1])?;
                self.dibujar_lista(ex, a[1], a[0], palabra(d[0]), false);
                Ok(0)
            }
            REFRESHGADGETS => {
                self.ventana(a[1])?;
                self.dibujar_lista(ex, a[1], a[0], -1, false);
                Ok(0)
            }
            ONGADGET | OFFGADGET => hecho(self.on_off_gadget(ex, a[0], a[1], f == ONGADGET)),
            // ActivateGadget(gadget, window, requester)(a0/a1/a2): el cursor en un campo de texto (`gadtools.rs`).
            ACTIVATEGADGET => self.activate_gadget(ex, a[0], a[1]).map(|b| b as u32),
            ITEMADDRESS => self.item_address(ex, a[0], d[0]),
            ONMENU | OFFMENU => hecho(self.on_off_menu(ex, a[0], d[0], f == ONMENU)),
            // Una pantalla propia es, de momento, el Workbench (cada ventana ya es una del escritorio): se cuenta
            // como un bloqueo, y CloseScreen lo suelta. Provisional (ver la bitácora).
            // OpenScreen(newScreen)(a0) y OpenScreenTagList(newScreen, tagList)(a0/a1): `pantallas.rs`.
            OPENSCREEN => self.open_screen(ex, a[0], 0),
            OPENSCREENTAGLIST => self.open_screen(ex, a[0], a[1]),
            CLOSESCREEN => self.close_screen(ex, a[0]),
            // AllocScreenBuffer(screen, bitmap, flags)(a0/a1/d0), FreeScreenBuffer(screen, sb)(a0/a1) y
            // ChangeScreenBuffer(screen, sb)(a0/a1): el doble búfer (`pantallas.rs`).
            ALLOCSCREENBUFFER => self.alloc_screen_buffer(ex, a[0], a[1], d[0]),
            FREESCREENBUFFER => hecho(self.free_screen_buffer(ex, a[0], a[1])),
            CHANGESCREENBUFFER => self.change_screen_buffer(ex, a[0], a[1]),
            // PubScreenStatus(screen, flags)(a0/d0).
            PUBSCREENSTATUS => self.pub_screen_status(a[0], d[0] & 0xFFFF),
            // La lista de pantallas públicas y la de serie (`publicas.rs`): LockPubScreenList(), UnlockPubScreenList(),
            // NextPubScreen(screen, namebuff)(a0/a1), SetDefaultPubScreen(name)(a0), GetDefaultPubScreen(namebuff)(a0),
            // SetPubScreenModes(modes)(d0).
            LOCKPUBSCREENLIST => self.lock_pub_screen_list(ex),
            UNLOCKPUBSCREENLIST => hecho(self.unlock_pub_screen_list(ex)),
            NEXTPUBSCREEN => self.next_pub_screen(ex, a[0], a[1]),
            SETDEFAULTPUBSCREEN => hecho(self.set_default_pub_screen(ex, a[0])),
            GETDEFAULTPUBSCREEN => self.get_default_pub_screen(ex, a[0]),
            SETPUBSCREENMODES => Ok(self.set_pub_screen_modes(d[0] & 0xFFFF)),
            // DoubleClick(sSecs, sMicros, cSecs, cMicros)(d0-d3): si caben en el doble clic de DashOS (500 ms, el de
            // MUI y Workbench de serie). Al revés, o con microsegundos imposibles, no.
            DOUBLECLICK => {
                let t = |s: u32, m: u32| s as i64 * 1_000_000 + m as i64;
                let dif = t(d[2], d[3]) - t(d[0], d[1]);
                Ok((d[1] < 1_000_000 && d[3] < 1_000_000 && (0..=crate::DOBLE_CLIC_US).contains(&dif)) as u32)
            }
            // LockIBase(dontknow)(d0) y UnlockIBase(ibLock)(a0): con una sola tarea 68k a la vez, nada que esperar.
            LOCKIBASE | UNLOCKIBASE => Ok(0),
            // ReportMouse(flag, window)(d0/a0): WFLG_REPORTMOUSE de la ventana (los IDCMP_MOUSEMOVE de su ventana).
            REPORTMOUSE => {
                let w = a[0];
                if !self.intui.ventanas.contains_key(&w) {
                    return Err(Fallo::VentanaDesconocida { dir: w });
                }
                let f = ex.l32(w + crate::estructuras::window::FLAGS)?;
                let f = if d[0] & 0xFFFF != 0 { f | crate::estructuras::wflg::REPORTMOUSE } else { f & !crate::estructuras::wflg::REPORTMOUSE };
                ex.e32(w + crate::estructuras::window::FLAGS, f)?;
                Ok(0)
            }
            // PrintIText, DrawImage y DrawBorder(rp, x, left, top)(a0/a1/d0/d1): `itexto.rs`.
            PRINTITEXT => hecho(self.print_i_text(ex, a[0], a[1], w(0), w(1))),
            GETPREFS | GETDEFPREFS => self.get_prefs(ex, a[0], d[0]),
            // InitRequester(req)(a0): la estructura Requester (112 bytes) a cero.
            INITREQUESTER => {
                ex.tramo(a[0], 112)?;
                for k in 0..28 {
                    ex.e32(a[0] + 4 * k, 0)?;
                }
                Ok(0)
            }
            // Request(req, window)(a0/a1): el requester se pone en la ventana (que deja de atender al ratón dentro) y,
            // si la ventana lo pidió, recibe IDCMP_REQSET; EndRequest lo quita (IDCMP_REQCLEAR). Lo que dibuje el
            // requester (sus gadgets y su borde) aún no se pinta: MUI lo usa sin nada dentro, para "ocupado".
            REQUEST => {
                ex.tramo(a[0], 112)?;
                self.ventana(a[1])?;
                if self.bloqueos.len() >= 256 || self.bloqueos.contains(&(a[1], a[0])) {
                    return Ok(0);
                }
                self.bloqueos.push((a[1], a[0]));
                let n = ex.l16(a[1] + crate::estructuras::window::REQCOUNT)?;
                ex.e16(a[1] + crate::estructuras::window::REQCOUNT, n.saturating_add(1))?;
                let _ = self.enviar(ex, a[1], crate::estructuras::idcmp::REQSET, 0, 0)?;
                Ok(1)
            }
            ENDREQUEST => {
                let Some(k) = self.bloqueos.iter().position(|&b| b == (a[1], a[0])) else { return Ok(0) };
                self.bloqueos.remove(k);
                let n = ex.l16(a[1] + crate::estructuras::window::REQCOUNT)?;
                ex.e16(a[1] + crate::estructuras::window::REQCOUNT, n.saturating_sub(1))?;
                let _ = self.enviar(ex, a[1], crate::estructuras::idcmp::REQCLEAR, 0, 0)?;
                Ok(0)
            }
            DRAWBORDER => hecho(self.draw_border(ex, a[0], a[1], d[0] as i32, d[1] as i32)),
            DRAWIMAGE => hecho(self.draw_image(ex, a[0], a[1], w(0), w(1))),
            // ObtainGIRPort(gInfo)(a0), ReleaseGIRPort(rp)(a0)
            OBTAINGIRPORT => self.obtain_gir_port(ex, a[0]),
            RELEASEGIRPORT => {
                self.release_gir_port(a[0]);
                Ok(0)
            }
            // ModifyProp y NewModifyProp(gadget, window, req, flags, horizPot, vertPot, horizBody, vertBody[, n]):
            // los valores nuevos a su PropInfo (gadget->SpecialInfo). Los gadgets de proporción clásicos aún no se
            // pintan (solo los de GadTools y BOOPSI): se apunta el valor, como pide el programa.
            MODIFYPROP | NEWMODIFYPROP => {
                ex.tramo(a[0], 38)?;
                let pi = ex.l32(a[0] + 34)?;
                if pi == 0 {
                    return Err(Fallo::Exec(caja_exec::Fallo::PunteroNulo));
                }
                ex.tramo(pi, 22)?;
                ex.e16(pi, d[0] as u16)?;
                ex.e16(pi + 2, d[1] as u16)?;
                ex.e16(pi + 4, d[2] as u16)?;
                ex.e16(pi + 6, d[3] as u16)?;
                ex.e16(pi + 8, d[4] as u16)?;
                Ok(0)
            }
            INTUITEXTLENGTH => {
                let t = ex.l32(a[0].wrapping_add(12))?;
                Ok(ex.cadena(t)?.len() as u32 * crate::fuente::ANCHO)
            }
            _ => Err(Fallo::NoImplementada { n: self.numeros.intuition + f as u16 }),
        }
    }
}
