#!/usr/bin/env bash
# Quien pide algo a `sesiones` o a `archivos` lo hace con `canal_pedir`, que espera sitio en la cola: con `canal_escribir`,
# si la cola está llena, el pedido no sale y el programa se queda sin el servicio (docs/bitacoras/cola-llena.md).
#
#   tools/pedir_espera.sh        termina con error y dice dónde si alguno no espera
cd "$(dirname "$0")/.." || exit 2
MAL=$(git grep -nE 'canal_escribir\((crate::)?(SESIONES|ARCHIVOS|ARCHIVOS_ALTAS|sesiones|llave_sesiones|ses|altas)(\(\))?,' -- \
    'usuario/*.rs' 'ordenes/*.rs' 'kit-c/*.rs' 'posix/*.rs' 'caja/pegamento/*.rs')
[ -z "$MAL" ] && exit 0
echo "MAL: piden a un servicio sin esperar sitio en su cola (canal_pedir, no canal_escribir):"
echo "$MAL" | cut -c1-160
exit 1
