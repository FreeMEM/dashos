//! E6 (`docs/REVISION_ARQUITECTURA.md`): un servicio de prueba que se cae a propósito, solo en `virt`. Nombra el canal
//! "caida" antes que nadie, así que para `inicio` es un servicio: cuando acaba, lo relanza con las mismas llaves, con
//! espera creciente y como mucho tres veces. Cada arranque mira lo que hay ya en su canal: antes de relanzarlo, `inicio`
//! le deja un aviso de que es un relanzado y le vuelve a dar el directorio de sus clientes (uno: `caida-cliente`).
//! Así se comprueba que el canal es el mismo y que un servicio relanzado sabe quién es quién. También es cliente del
//! servicio de archivos: cada vez abre su sesión y busca un fichero de su cajón (clave-perdida: al caer, `sesiones` da su
//! baja en archivos, y el relanzado se quedaba sin ellos).

#![no_std]
#![no_main]

use dashos::println;

dashos::programa!(principal);

/// Abre su sesión con el servicio de archivos (la llave `servicio`) y busca `frio.bin` en su cajón: el estado de la sesión y el de
/// la búsqueda. Sale sin cerrar nada: lo suelta su baja.
fn archivos(servicio: u32) -> (i32, i32) {
    use dashos::protocolo::archivos as a;
    let (lectura, suyo) = dashos::canal_crear();
    let mut pedir = |orden: u32, nombre: &[u8], llaves: &[u32]| {
        let mut p = [0u8; 64];
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[24..28].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
        p[32..32 + nombre.len()].copy_from_slice(nombre);
        if dashos::canal_escribir(servicio, &p[..32 + nombre.len()], llaves) != 0 {
            return i32::MIN;
        }
        let mut r = [0u8; 32];
        let (n, _) = dashos::canal_leer(lectura, &mut r, &mut [0]);
        if n == 32 { i32::from_le_bytes(r[..4].try_into().unwrap()) } else { i32::MIN }
    };
    let sesion = pedir(a::SESION, b"", &[suyo]);
    (sesion, if sesion == a::BIEN { pedir(a::BUSCAR, b"frio.bin", &[]) } else { i32::MIN })
}

fn principal() -> u64 {
    let mut b = [0u8; 64];
    // Por su nombre: el orden de las llaves es el de los canales, y "archivos" se crea antes que "caida".
    let (suyo, servicio) = (dashos::llaves::buscar("caida").unwrap_or(1), dashos::llaves::buscar("archivos").unwrap_or(0));
    let (mut relanzado, mut directorio) = (false, 0);
    // Lo que ya haya en el canal, sin esperar: un plazo de 1 ms (K7). Lo de `inicio` llega sin marca.
    loop {
        let (n, _, marca) = dashos::canal_leer_plazo(suyo, &mut b, &mut [], 1_000);
        if n < 0 {
            break;
        }
        if marca == 0 && &b[..n as usize] == b"inicio: relanzado" {
            relanzado = true;
        } else if marca == 0 && n == 24 && &b[8..21] == b"caida-cliente" {
            directorio += 1;
        }
    }
    // En el primer arranque, la entrada de su cliente puede llegar antes o después: solo cuenta en los relanzados.
    if relanzado {
        println!("  [caida] relanzado, con {} cliente en el directorio; cae a propósito", directorio);
    } else {
        println!("  [caida] arranca y cae a propósito");
    }
    let (sesion, busca) = archivos(servicio);
    println!("  [caida] {}: sus archivos: {}", if relanzado { "relanzado" } else { "recién lanzado" }, if (sesion, busca) == (0, 0) { "bien" } else { "MAL" });
    if (sesion, busca) != (0, 0) {
        println!("  [caida] (la sesión {}, buscar {})", sesion, busca);
    }
    3
}
