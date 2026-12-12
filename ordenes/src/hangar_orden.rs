//! El orden de lo hallado en la caja Linux al buscar en Hangar (pruebas de uso, vuelta 14): con "libreoffice", el
//! paquete principal (`libreoffice-fresh`) salía quinto, detrás de `libcdr`, que solo lo nombra en su descripción.
//!
//! Sin dependencias: se prueba en el PC con `rustc --edition 2024 --test ordenes/src/hangar_orden.rs`.

/// La clave para ordenar un hallado (`id`, el paquete o la aplicación de Flathub; `nombre`, el suyo, o vacío) al buscar
/// `busca` (en minúsculas): de menor a mayor, primero lo que se llama justo así, luego lo que empieza por ello, luego lo
/// que lo lleva dentro y al final lo que solo lo dice su descripción. Dentro de cada grupo, el nombre más corto antes
/// (`libreoffice-fresh` antes que `libreoffice-extension-texmaths`). Con la misma clave, se deja el orden en que llegó.
pub fn clave(busca: &str, id: &str, nombre: &str) -> (u8, usize) {
    let id = id.to_lowercase();
    let nombre = nombre.to_lowercase();
    // De una aplicación de Flathub (org.libreoffice.LibreOffice), lo que va tras el último punto también es su nombre.
    let corto = id.rsplit('.').next().unwrap_or(&id);
    if busca.is_empty() {
        return (0, 0);
    }
    if id == busca || nombre == busca || corto == busca {
        (0, 0)
    } else if id.starts_with(busca) || nombre.starts_with(busca) || corto.starts_with(busca) {
        (1, id.len())
    } else if id.contains(busca) || nombre.contains(busca) {
        (2, id.len())
    } else {
        (3, 0)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn libreoffice_en_su_sitio() {
        // Como llegaron de la caja Linux, y cómo tienen que salir.
        let llegan = [
            ("org.libreoffice.LibreOffice", "LibreOffice"),
            ("libcdr", ""),
            ("libreoffice-extension-texmaths", ""),
            ("libreoffice-extension-writer2latex", ""),
            ("libreoffice-fresh", ""),
            ("org.libreoffice.LibreOffice.BundledExtension.Voikko", "Voikko"),
        ];
        let mut v = llegan.to_vec();
        v.sort_by_key(|(id, n)| clave("libreoffice", id, n));
        let ids: Vec<&str> = v.iter().map(|x| x.0).collect();
        assert_eq!(
            ids,
            [
                "org.libreoffice.LibreOffice",
                "libreoffice-fresh",
                "libreoffice-extension-texmaths",
                "libreoffice-extension-writer2latex",
                "org.libreoffice.LibreOffice.BundledExtension.Voikko",
                "libcdr",
            ]
        );
    }

    #[test]
    fn exacto_y_sin_buscar() {
        assert_eq!(clave("gimp", "gimp", ""), (0, 0));
        assert_eq!(clave("gimp", "org.gimp.GIMP", "GNU Image Manipulation Program"), (0, 0));
        assert_eq!(clave("inkscape", "texlive-langenglish", ""), (3, 0));
        // Sin nada buscado, todos iguales: el orden de llegada.
        assert_eq!(clave("", "zz", ""), clave("", "aa", "x"));
    }
}
