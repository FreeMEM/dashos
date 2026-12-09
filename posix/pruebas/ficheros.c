/* P1b y P1c (docs/POSIX_LOOP.md): un programa de C con relibc lanzado por el Shell nativo, con argumentos, que usa
   ficheros y cajones por caminos POSIX (`/Home/...` es `Home:...`). Va al disco como `C:posix-ficheros`; lo ejecuta
   el guion de prueba del Shell (`S:Prueba-Shell`, make arranque-virt). Escribe por la consola del Shell y deja el
   disco como estaba. Cada comprobación dice "bien" o "MAL"; al final, "todo bien" y el código 0, o el código 10.
   SPDX-License-Identifier: MPL-2.0 */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

static int fallos = 0;

static void mira(const char *que, int bien) {
    printf("posix-ficheros: %s %s\n", que, bien ? "bien" : "MAL");
    if (!bien)
        fallos++;
}

/* Si el cajón `cajon` tiene una entrada `nombre`. */
static int tiene(const char *cajon, const char *nombre) {
    DIR *d = opendir(cajon);
    if (!d)
        return 0;
    int hay = 0;
    struct dirent *e;
    while ((e = readdir(d)) != NULL)
        if (strcmp(e->d_name, nombre) == 0)
            hay = 1;
    closedir(d);
    return hay;
}

int main(int argc, char **argv) {
    printf("posix-ficheros: %d argumentos:", argc - 1);
    for (int i = 1; i < argc; i++)
        printf(" [%s]", argv[i]);
    printf("\n");

    char cwd[256];
    mira("getcwd", getcwd(cwd, sizeof cwd) != NULL && cwd[0] == '/');
    printf("posix-ficheros: el cajón actual es %s\n", cwd);

    mira("mkdir", mkdir("PruebaPosix", 0755) == 0);
    mira("mkdir de uno que ya está da EEXIST", mkdir("PruebaPosix", 0755) == -1 && errno == EEXIST);
    mira("chdir", chdir("PruebaPosix") == 0);

    FILE *f = fopen("nota.txt", "w");
    mira("fopen para escribir", f != NULL);
    if (f) {
        fprintf(f, "línea uno\nlínea dos\n");
        fclose(f);
    }
    struct stat st;
    mira("stat de un fichero", stat("nota.txt", &st) == 0 && S_ISREG(st.st_mode) && st.st_size == 22);

    char linea[64] = "";
    f = fopen("nota.txt", "r");
    mira("fgets", f && fgets(linea, sizeof linea, f) && strcmp(linea, "línea uno\n") == 0);
    if (f)
        fclose(f);

    f = fopen("nota.txt", "a");
    if (f) {
        fputs("tres\n", f);
        fclose(f);
    }
    mira("añadir", stat("nota.txt", &st) == 0 && st.st_size == 27);

    int fd = open("nota.txt", O_RDONLY);
    char b[8] = "";
    mira("lseek y read", fd >= 0 && lseek(fd, 22, SEEK_SET) == 22 && read(fd, b, 5) == 5 && memcmp(b, "tres\n", 5) == 0);
    if (fd >= 0)
        close(fd);

    /* P4: mmap de un fichero. Privada: lo que tiene, y a cero lo que pasa del final. Compartida para escribir: lo
       cambiado vuelve al fichero con munmap, aunque el descriptor ya esté cerrado. */
    fd = open("nota.txt", O_RDWR);
    char *m = fd >= 0 ? mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, fd, 0) : MAP_FAILED;
    mira("mmap de un fichero", m != MAP_FAILED && memcmp(m, "línea uno\n", 11) == 0 && memcmp(m + 22, "tres\n", 5) == 0 && m[27] == 0 && m[4095] == 0);
    if (m != MAP_FAILED)
        munmap(m, 4096);
    m = fd >= 0 ? mmap(NULL, 27, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0) : MAP_FAILED;
    if (fd >= 0)
        close(fd);
    if (m != MAP_FAILED) {
        m[0] = 'L';
        munmap(m, 27);
    }
    f = fopen("nota.txt", "r");
    mira("mmap compartido: lo escrito vuelve al fichero", m != MAP_FAILED && f && fgets(linea, sizeof linea, f) && strcmp(linea, "Línea uno\n") == 0 && stat("nota.txt", &st) == 0 && st.st_size == 27);
    if (f)
        fclose(f);

    mira("un camino absoluto", snprintf(linea, sizeof linea, "%s/PruebaPosix/nota.txt", cwd) > 0 && stat(linea, &st) == 0);
    mira("open de lo que no está da ENOENT", open("no-esta", O_RDONLY) == -1 && errno == ENOENT);

    mira("rename", rename("nota.txt", "otra.txt") == 0 && stat("nota.txt", &st) == -1 && stat("otra.txt", &st) == 0);
    mira("readdir", tiene(".", "otra.txt") && !tiene(".", "nota.txt"));
    mira("readdir de la raíz (los volúmenes)", tiene("/", "SYS"));
    mira("stat de un cajón", stat("/SYS/C", &st) == 0 && S_ISDIR(st.st_mode));

    mira("unlink", unlink("otra.txt") == 0);
    mira("chdir ..", chdir("..") == 0);
    mira("rmdir", rmdir("PruebaPosix") == 0 && stat("PruebaPosix", &st) == -1);

    fprintf(stderr, "posix-ficheros: por la salida de errores\n");
    if (fallos == 0)
        printf("posix-ficheros: todo bien\n");
    return fallos ? 10 : 0;
}
