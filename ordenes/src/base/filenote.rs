//! `Filenote`: pone (o quita) el comentario de un fichero. `Filenote fichero [comentario]`.

use crate::Orden;

pub fn principal(o: &mut Orden) -> u64 {
    let args = o.repartir(shell::ordenes::FILENOTE);
    let fichero = args.texto("FILE").unwrap_or("");
    let comentario = args.texto("COMMENT").unwrap_or("");
    if comentario.len() > 224 {
        o.error(format_args!("{}", crate::tr(215, "the comment is too long (224 bytes at most)")));
        return o.fin(shell::RC_FALLO);
    }
    match o.s.comentar(fichero, comentario) {
        Ok(()) => o.fin(shell::RC_BIEN),
        Err(e) => {
            o.error_de(e, fichero);
            o.fin(shell::RC_FALLO)
        }
    }
}
