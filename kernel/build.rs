//! Elige el guion de enlace según la placa (U3): la Pi carga el kernel en 0x80000 y el cargador UEFI de QEMU `virt`,
//! en 0x40200000. En x86-64 (S30, X1), `enlace_x86.ld`: el cargador UEFI lo pone en 0x4000000 (64 MB).
fn main() {
    let x86 = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    let guion = if x86 {
        "enlace_x86.ld"
    } else if std::env::var_os("CARGO_FEATURE_VIRT").is_some() {
        "enlace_virt.ld"
    } else {
        "enlace.ld"
    };
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=-T{}/{}", dir, guion);
    println!("cargo:rerun-if-changed=enlace.ld");
    println!("cargo:rerun-if-changed=enlace_virt.ld");
    println!("cargo:rerun-if-changed=enlace_x86.ld");
    // Los programas comprimidos son los de la imagen de ARM (`src/inicio.rs`) y los de la de usar de x86
    // (`src/inicio_x86_uso.rs`); la de las pruebas de x86 los lleva sin comprimir (`src/inicio_x86.rs`).
    if !x86 {
        comprimir_programas(&dir, "src/inicio.rs", "aarch64-unknown-none-softfloat");
        roms_amiga(&dir);
    } else {
        firmware_rtl8125(&dir);
        linux_x86(&dir);
        let con = |f: &str| std::env::var_os(format!("CARGO_FEATURE_{}", f)).is_some();
        if con("USO") {
            // La imagen de usar de x86 (`make x86-uso`) lleva todo el escritorio: sin comprimir no cabe por debajo de lo
            // que ocupa OVMF desde 8 MB (el kernel de x86 se cargaba en 1 MB; desde el 2026-11-22, en 64 MB). Sus programas, como los de ARM.
            comprimir_programas(&dir, "src/inicio_x86_uso.rs", "x86_64-unknown-none");
        } else if !con("GRAFICOS") && !con("CAJA") && !con("PRUEBAS") {
            // X7, paso 4: la de `arranque-x86`, con el escritorio de `arranque-virt`, también comprimida.
            comprimir_programas(&dir, "src/inicio_x86.rs", "x86_64-unknown-none");
        }
    }
    // U7: con DASHOS_CAJA_ORDEN=le (`make CAJA_ORDEN=le`), `inicio` da la caja Amiga en little-endian aunque la CPU
    // tenga big-endian en EL0 (QEMU lo tiene): para probar en `virt` lo que harán las CPU sin él.
    println!("cargo::rustc-check-cfg=cfg(caja_le)");
    println!("cargo:rerun-if-env-changed=DASHOS_CAJA_ORDEN");
    if std::env::var("DASHOS_CAJA_ORDEN").as_deref() == Ok("le") {
        println!("cargo:rustc-cfg=caja_le");
    }
    // La prueba de kit-c va en la imagen solo si se pudo compilar (hace falta Dash: `make kit-c`, y `make kit-c-x86` la
    // de x86, en `build/x64`).
    // La lista de servicios del escritorio entero (`inicio.rs`): `entero` en `virt` y en la Pi 5 con `pi5_entero`;
    // `en_uso`, lo de `uso` (el escritorio de usar), también en esa Pi 5.
    println!("cargo::rustc-check-cfg=cfg(entero)");
    println!("cargo::rustc-check-cfg=cfg(en_uso)");
    if std::env::var_os("CARGO_FEATURE_VIRT").is_some() || std::env::var_os("CARGO_FEATURE_PI5_ENTERO").is_some() {
        println!("cargo:rustc-cfg=entero");
    }
    if en_uso() {
        println!("cargo:rustc-cfg=en_uso");
    }
    println!("cargo::rustc-check-cfg=cfg(dash_ventana)");
    if std::path::Path::new(&format!("{}/../build/{}dash-ventana", dir, if x86 { "x64/" } else { "" })).exists() {
        println!("cargo:rustc-cfg=dash_ventana");
    }
}

/// L1 (`docs/CAJA_LINUX_X86_LOOP.md`): el kernel de la caja Linux de x86 (`target/linux-x86/bzImage`, que deja el
/// Makefile con LINUX_X86; no va en git), para `src/inicio_x86.rs` (llave "linux"). Sin él, vacío: no hay caja Linux.
fn linux_x86(dir: &str) {
    let ruta = format!("{}/target/linux-x86/bzImage", dir);
    println!("cargo:rerun-if-changed={}", ruta);
    let datos = std::fs::read(&ruta).unwrap_or_default();
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{}/linux-x86.bz", out), datos).unwrap();
}

/// X5c: el firmware del PHY de la RTL8125B para `src/inicio_x86.rs`. El Makefile lo deja descomprimido en
/// `target/firmware/rtl8125b-2.fw` (vacío si el sistema no lo tiene); sin él, uno vacío: el controlador sigue sin
/// firmware.
fn firmware_rtl8125(dir: &str) {
    let ruta = format!("{}/target/firmware/rtl8125b-2.fw", dir);
    println!("cargo:rerun-if-changed={}", ruta);
    let datos = std::fs::read(&ruta).unwrap_or_default();
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{}/rtl8125b-2.fw", out), datos).unwrap();
}

/// M4b (`docs/CHIPS_LOOP.md`): las ROM de la máquina entera de la caja Amiga, para `src/inicio.rs` (llaves "rom-amiga"
/// y "kickstart"). Ninguna va en git (`AGENTS.md`, regla 2): se toman al construir, de fuera.
/// - La de AROS, de la caché de `tools/rom_aros.sh` (`$DASHOS_ROM_AROS` o `~/.cache/dashos-rom-aros`), si está y su
///   huella cuadra (`rom_aros.sh --mirar`; aquí no se baja nada): las dos de 512 KB juntas (la de extensión primero, como
///   las lee `caja/maquina_comun.c`) y su `LEEME` (de dónde sale su código fuente). Sin ella, `rom-amiga.lz4` lleva los
///   largos a 0 y la caja dice que se salta.
/// - El Kickstart del usuario, solo si lo da `DASHOS_KICKSTART=<ruta>` al construir (256 o 512 KB): `kickstart.lz4` y
///   el cfg `kickstart_usuario`, que lanza otra caja con él. Sin probar de serie.
/// Formato de los datos (como los lee `caja/plataforma_dashos.c`, `plat_fichero_leer`): u64 el largo de la ROM y u64
/// el del texto, en little-endian, y detrás la ROM y el texto; comprimido como un programa (ver `comprimir_programas`).
fn roms_amiga(dir: &str) {
    let out = std::env::var("OUT_DIR").unwrap();
    println!("cargo::rustc-check-cfg=cfg(kickstart_usuario)");
    println!("cargo:rerun-if-env-changed=DASHOS_ROM_AROS");
    println!("cargo:rerun-if-env-changed=HOME");
    println!("cargo:rerun-if-env-changed=DASHOS_KICKSTART");
    let cache = std::env::var("DASHOS_ROM_AROS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| format!("{}/.cache/dashos-rom-aros", std::env::var("HOME").unwrap_or_default()));
    for f in ["aros-rom.bin", "aros-ext.bin", "LEEME"] {
        println!("cargo:rerun-if-changed={}/{}", cache, f);
    }
    let bien = std::process::Command::new("sh")
        .arg(format!("{}/../tools/rom_aros.sh", dir))
        .arg("--mirar")
        .env("DASHOS_ROM_AROS", &cache)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let (mut rom, mut leeme) = (Vec::new(), Vec::new());
    if bien
        && let (Ok(principal), Ok(ext)) = (std::fs::read(format!("{}/aros-rom.bin", cache)), std::fs::read(format!("{}/aros-ext.bin", cache)))
        && principal.len() == 512 << 10
        && ext.len() == 512 << 10
    {
        rom = ext;
        rom.extend_from_slice(&principal);
        leeme = std::fs::read(format!("{}/LEEME", cache)).unwrap_or_default();
    }
    escribir_rom(&format!("{}/rom-amiga.lz4", out), &rom, &leeme);
    if let Ok(ruta) = std::env::var("DASHOS_KICKSTART")
        && !ruta.is_empty()
    {
        println!("cargo:rerun-if-changed={}", ruta);
        match std::fs::read(&ruta) {
            Ok(k) if k.len() == 256 << 10 || k.len() == 512 << 10 => {
                escribir_rom(&format!("{}/kickstart.lz4", out), &k, b"El Kickstart de quien construye la imagen (DASHOS_KICKSTART). No se reparte.\n");
                println!("cargo:rustc-cfg=kickstart_usuario");
            }
            _ => println!("cargo:warning=DASHOS_KICKSTART={}: no se puede leer o no mide 256 ni 512 KB; la imagen va sin él", ruta),
        }
    }
}

fn escribir_rom(ruta: &str, rom: &[u8], texto: &[u8]) {
    let mut datos = Vec::with_capacity(16 + rom.len() + texto.len());
    datos.extend_from_slice(&(rom.len() as u64).to_le_bytes());
    datos.extend_from_slice(&(texto.len() as u64).to_le_bytes());
    datos.extend_from_slice(rom);
    datos.extend_from_slice(texto);
    std::fs::write(ruta, comprimido(&datos)).unwrap();
}

/// Como un programa: el tamaño original (u32), su huella FNV-1a de 64 bits y el bloque de LZ4 (`src/lz4.rs`).
fn comprimido(datos: &[u8]) -> Vec<u8> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in datos {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let mut salida = Vec::with_capacity(datos.len() / 2);
    salida.extend_from_slice(&(datos.len() as u32).to_le_bytes());
    salida.extend_from_slice(&h.to_le_bytes());
    salida.extend_from_slice(&lz4_flex::block::compress(datos));
    salida
}

/// Si la imagen es la de usar el escritorio: `uso`, o `pi5_entero` en la Pi 5. De aquí salen la lista de servicios (`en_uso`)
/// y la caja Amiga sin pruebas: con una condición para cada cosa, la Pi 5 abría al arrancar las ventanas de las pruebas.
fn en_uso() -> bool {
    std::env::var_os("CARGO_FEATURE_USO").is_some() || std::env::var_os("CARGO_FEATURE_PI5_ENTERO").is_some()
}

/// Los programas que nombra `fuente` (`src/inicio.rs`) con `programa!("...")`, de `usuario/target/<destino>`,
/// comprimidos con LZ4 en OUT_DIR (`nombre.lz4`): el tamaño original (u32), su huella FNV-1a de 64 bits y el bloque. Los
/// descomprime `src/lz4.rs` al arrancar. Uno que no esté compilado se salta (el `programa!` que lo nombra no llega a
/// usarse: es de otra placa o de otra prueba).
fn comprimir_programas(dir: &str, fuente: &str, destino: &str) {
    let usuario = format!("{}/../usuario/target/{}/release", dir, destino);
    let uso_x86 = fuente == "src/inicio_x86_uso.rs";
    let uso_arm = !destino.starts_with("x86_64") && en_uso() && std::env::var_os("CARGO_FEATURE_DEMO").is_none();
    println!("cargo:rerun-if-changed={}", fuente);
    let fuente = std::fs::read_to_string(format!("{}/{}", dir, fuente)).unwrap();
    let out = std::env::var("OUT_DIR").unwrap();
    let mut nombres: Vec<&str> = fuente.split("programa!(\"").skip(1).filter_map(|t| t.split('"').next()).collect();
    nombres.sort();
    nombres.dedup();
    for nombre in nombres {
        // H4: la caja Amiga es un programa de C aparte (`caja/`), no de `usuario/`.
        // La prueba de kit-c, un programa de Dash (`make kit-c`): en `build/`.
        // La demo (`make demo`) lleva la caja de las capturas, compilada aparte en caja/build-demo.
        let ruta = if nombre == "caja-amiga" && std::env::var_os("CARGO_FEATURE_DEMO").is_some() {
            format!("{}/../caja/build-demo/{}", dir, nombre)
        } else if (nombre == "caja-amiga" || nombre == "caja-amiga-le") && uso_arm {
            // A3: la de la imagen de usar de ARM, sin sus pruebas (`make -C caja uso`); sin ella, vacía (`inicio` no la
            // puede lanzar y lo dice).
            let ruta = format!("{}/../caja/build-uso{}/caja-amiga", dir, if nombre == "caja-amiga-le" { "-le" } else { "" });
            println!("cargo:rerun-if-changed={}", ruta);
            let datos = std::fs::read(&ruta).unwrap_or_default();
            std::fs::write(format!("{}/{}.lz4", out, nombre), comprimido(&datos)).unwrap();
            continue;
        } else if nombre == "caja-amiga" && uso_x86 {
            // A1 (`docs/CAJA_LINUX_X86_LOOP.md`): la de la imagen de usar de x86, sin sus pruebas (`make -C caja x86-uso`).
            format!("{}/../caja/build-x86-uso/{}", dir, nombre)
        } else if nombre == "caja-amiga" && destino.starts_with("x86_64") {
            // X7: la de x86-64, con RelevoJIT (`make -C caja x86`).
            format!("{}/../caja/build-x86/{}", dir, nombre)
        } else if nombre == "caja-amiga" {
            format!("{}/../caja/build/{}", dir, nombre)
        } else if nombre == "caja-amiga-le" {
            // U7: la caja en little-endian (`make -C caja ORDEN=le`), para las CPU sin big-endian en EL0.
            format!("{}/../caja/build-le/caja-amiga", dir)
        } else if nombre == "dash-ventana" && destino.starts_with("x86_64") {
            format!("{}/../build/x64/{}", dir, nombre)
        } else if nombre == "dash-ventana" {
            format!("{}/../build/{}", dir, nombre)
        } else if nombre == "drm-v3d" {
            // G3 (docs/GPU_NATIVA_LOOP.md): el controlador de la V3D, de drm/ (`make -C drm`), con v3d de Linux (gpl/).
            format!("{}/../drm/target/aarch64/drm-v3d", dir)
        } else if nombre == "prueba-drm" {
            // G4: un programa de C con relibc que usa la GPU por `/dev/dri/renderD128` (posix/pruebas/drm.c).
            format!("{}/../posix/target/aarch64/drm", dir)
        } else if nombre == "prueba-vulkan" {
            // G6: Vulkan con v3dv de Mesa, dentro del programa (posix/mesa/hacer.sh).
            format!("{}/../posix/target/aarch64/mesa/vulkan", dir)
        } else if nombre == "prueba-ventana" {
            // G7: lo mismo, en una ventana del escritorio.
            format!("{}/../posix/target/aarch64/mesa/ventana", dir)
        } else if nombre == "paq" {
            // S8: el servicio de paquetes está en `ordenes/` (con la orden `Paq`, que comparte su biblioteca).
            format!("{}/../ordenes/target/{}/release/{}", dir, destino, nombre)
        } else {
            format!("{}/{}", usuario, nombre)
        };
        println!("cargo:rerun-if-changed={}", ruta);
        let Ok(datos) = std::fs::read(&ruta) else { continue };
        std::fs::write(format!("{}/{}.lz4", out, nombre), comprimido(&datos)).unwrap();
    }
}
