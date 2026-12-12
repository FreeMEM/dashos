/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): escribir texto en el FreeBSD mínimo: kvprintf (el formateador
    del kernel de FreeBSD, que también usa sbuf(9)), printf, snprintf, log, panic. Escrito desde printf(9).
    Formatos: % [-+ #0] [ancho|*] [.precisión|.*] [hh h l ll j z t q] d i u o x X c s p %, y el %b de FreeBSD.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/syslog.h>
#include <machine/stdarg.h>
#include "../plataforma.h"
#include "fbsd.h"

static const char cifras[] = "0123456789abcdef0123456789ABCDEF";

int kvprintf(char const *fmt, void (*func)(int, void *), void *arg, int radix, va_list ap)
{
	int n = 0;
#define PON(c) do { func((c), arg); n++; } while (0)
	for (const char *p = fmt; *p; p++) {
		if (*p != '%') {
			PON(*p);
			continue;
		}
		const char *inicio = p;
		int izquierda = 0, mas = 0, espacio = 0, alterna = 0, ceros = 0, ancho = 0, prec = -1, largo = 0;
		for (;;) {
			p++;
			if (*p == '-') izquierda = 1;
			else if (*p == '+') mas = 1;
			else if (*p == ' ') espacio = 1;
			else if (*p == '#') alterna = 1;
			else if (*p == '0') ceros = 1;
			else break;
		}
		if (*p == '*') {
			ancho = va_arg(ap, int);
			if (ancho < 0) {
				izquierda = 1;
				ancho = -ancho;
			}
			p++;
		} else
			while (*p >= '0' && *p <= '9')
				ancho = ancho * 10 + (*p++ - '0');
		if (*p == '.') {
			p++;
			prec = 0;
			if (*p == '*') {
				prec = va_arg(ap, int);
				p++;
			} else
				while (*p >= '0' && *p <= '9')
					prec = prec * 10 + (*p++ - '0');
		}
		for (;; p++) {
			if (*p == 'h') largo = largo == -1 ? -2 : -1;
			else if (*p == 'l') largo = largo == 1 ? 2 : 1;
			else if (*p == 'q' || *p == 'j' || *p == 'L') largo = 2;
			else if (*p == 'z' || *p == 't') largo = 1;
			else break;
		}
		int base = 10, signo = 0, mayus = 0;
		uintmax_t v = 0;
		char buf[72];
		const char *s = NULL;
		int slen = 0;
		const char *prefijo = "";
		switch (*p) {
		case 'd':
		case 'i': {
			intmax_t x;
			if (largo == 2) x = va_arg(ap, long long);
			else if (largo == 1) x = va_arg(ap, long);
			else x = va_arg(ap, int);
			if (largo == -1) x = (short)x;
			if (largo == -2) x = (signed char)x;
			if (x < 0) {
				signo = '-';
				v = -(uintmax_t)x;
			} else {
				v = x;
				signo = mas ? '+' : espacio ? ' ' : 0;
			}
			goto numero;
		}
		case 'p':
			v = (uintptr_t)va_arg(ap, void *);
			base = 16;
			prefijo = "0x";
			goto numero_sin_signo_leido;
		case 'X':
			mayus = 16;
			/* fallthrough */
		case 'x':
			base = 16;
			goto sin_signo;
		case 'o':
			base = 8;
			goto sin_signo;
		case 'u':
		sin_signo:
			if (largo == 2) v = va_arg(ap, unsigned long long);
			else if (largo == 1) v = va_arg(ap, unsigned long);
			else v = va_arg(ap, unsigned int);
			if (largo == -1) v = (unsigned short)v;
			if (largo == -2) v = (unsigned char)v;
			if (alterna && v != 0)
				prefijo = base == 16 ? (mayus ? "0X" : "0x") : base == 8 ? "0" : "";
		numero_sin_signo_leido:
		numero: {
			int i = sizeof(buf);
			if (v == 0 && prec != 0)
				buf[--i] = '0';
			while (v) {
				buf[--i] = cifras[mayus + v % base];
				v /= base;
			}
			int cifras_n = sizeof(buf) - i;
			int relleno_prec = prec > cifras_n ? prec - cifras_n : 0;
			int total = cifras_n + relleno_prec + (signo != 0) + (int)strlen(prefijo);
			int con_ceros = ceros && !izquierda && prec < 0;
			if (!izquierda && !con_ceros)
				for (int k = total; k < ancho; k++) PON(' ');
			if (signo) PON(signo);
			for (const char *q = prefijo; *q; q++) PON(*q);
			if (con_ceros)
				for (int k = total; k < ancho; k++) PON('0');
			for (int k = 0; k < relleno_prec; k++) PON('0');
			for (; i < (int)sizeof(buf); i++) PON(buf[i]);
			if (izquierda)
				for (int k = total; k < ancho; k++) PON(' ');
			continue;
		}
		case 'c':
			buf[0] = (char)va_arg(ap, int);
			s = buf;
			slen = 1;
			goto cadena;
		case 's':
			s = va_arg(ap, const char *);
			if (s == NULL)
				s = "(null)";
			slen = 0;
			while (s[slen] && (prec < 0 || slen < prec))
				slen++;
		cadena:
			if (!izquierda)
				for (int k = slen; k < ancho; k++) PON(' ');
			for (int k = 0; k < slen; k++) PON(s[k]);
			if (izquierda)
				for (int k = slen; k < ancho; k++) PON(' ');
			continue;
		case 'b': {
			/* FreeBSD: %b toma un entero y una cadena: base y nombres de los bits ("\20\1UNO\2DOS"). */
			v = va_arg(ap, int);
			const char *bits = va_arg(ap, const char *);
			int b = *bits++;
			int i = sizeof(buf);
			uintmax_t w = v;
			if (w == 0)
				buf[--i] = '0';
			while (w) {
				buf[--i] = cifras[w % b];
				w /= b;
			}
			for (; i < (int)sizeof(buf); i++) PON(buf[i]);
			int hay = 0, bit;
			while (v && (bit = *bits++)) {
				if (v & (1u << (bit - 1))) {
					PON(hay ? ',' : '<');
					for (; *bits > 32; bits++) PON(*bits);
					hay = 1;
				} else
					for (; *bits > 32; bits++)
						;
			}
			if (hay) PON('>');
			continue;
		}
		case '%':
			PON('%');
			continue;
		default:
			/* Desconocido: se escribe tal cual. */
			for (const char *q = inicio; q <= p && *q; q++) PON(*q);
			if (*p == '\0')
				p--;
			continue;
		}
	}
#undef PON
	return n;
}

/* --- A una cadena --- */

struct en_cadena {
	char *buf;
	size_t largo, pos;
};

static void a_cadena(int c, void *arg)
{
	struct en_cadena *e = arg;
	if (e->pos + 1 < e->largo)
		e->buf[e->pos] = c;
	e->pos++;
}

int vsnprintf(char *str, size_t size, const char *fmt, va_list ap)
{
	struct en_cadena e = { str, size, 0 };
	int n = kvprintf(fmt, a_cadena, &e, 10, ap);
	if (size)
		str[e.pos < size ? e.pos : size - 1] = '\0';
	return n;
}

int snprintf(char *str, size_t size, const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	int n = vsnprintf(str, size, fmt, ap);
	va_end(ap);
	return n;
}

int vsprintf(char *buf, const char *cfmt, va_list ap)
{
	return vsnprintf(buf, SIZE_MAX, cfmt, ap);
}

int sprintf(char *buf, const char *cfmt, ...)
{
	va_list ap;
	va_start(ap, cfmt);
	int n = vsprintf(buf, cfmt, ap);
	va_end(ap);
	return n;
}

/* --- A la consola: cada llamada se junta y se escribe de una vez, para que no se mezclen hilos --- */

struct a_consola {
	char buf[256];
	size_t pos;
};

static void a_consola(int c, void *arg)
{
	struct a_consola *e = arg;
	e->buf[e->pos++] = c;
	if (e->pos == sizeof(e->buf) || c == '\n') {
		plat_escribir(e->buf, e->pos);
		e->pos = 0;
	}
}

int vprintf(const char *fmt, va_list ap)
{
	struct a_consola e = { .pos = 0 };
	int n = kvprintf(fmt, a_consola, &e, 10, ap);
	if (e.pos)
		plat_escribir(e.buf, e.pos);
	return n;
}

int printf(const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	int n = vprintf(fmt, ap);
	va_end(ap);
	return n;
}

void vlog(int level, const char *fmt, va_list ap)
{
	vprintf(fmt, ap);
}

void log(int level, const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	vprintf(fmt, ap);
	va_end(ap);
}

int uprintf(const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	int n = vprintf(fmt, ap);
	va_end(ap);
	return n;
}

static void parar(const char *fmt, va_list ap)
{
	printf("\n*** drm: pánico: ");
	vprintf(fmt, ap);
	printf("\n");
	plat_salir(70);
}

void panic(const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	panicstr = fmt;
	parar(fmt, ap);
}

void vpanic(const char *fmt, va_list ap)
{
	panicstr = fmt;
	parar(fmt, ap);
}

void fbsd_panico(const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	parar(fmt, ap);
}
