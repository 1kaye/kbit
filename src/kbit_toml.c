#include "kbit.h"

#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <unistd.h>

#define KBIT_TOML_MAX_BYTES (1024u * 1024u)

static inline bool is_ws(unsigned char c) { return c == ' ' || c == '\t' || c == '\r' || c == '\v' || c == '\f'; }
static inline const char *skip_ws(const char *p, const char *e) { while (p < e && is_ws((unsigned char)*p)) p++; return p; }
static inline const char *trim_ws(const char *s, const char *e) { while (e > s && is_ws((unsigned char)e[-1])) e--; return e; }

static void copy_span(const char *src, size_t len, char *dst, size_t cap) {
    size_t n = len < cap - 1 ? len : cap - 1;
    memcpy(dst, src, n); dst[n] = '\0';
}

static void unquote_span(const char *src, size_t len, char *dst, size_t cap) {
    if (!dst || cap == 0) return;
    char q = (len >= 2) ? src[0] : '\0';
    if ((q != '"' && q != '\'') || src[len - 1] != q) { copy_span(src, len, dst, cap); return; }
    src++; len -= 2;
    if (q == '\'' || !memchr(src, '\\', len)) { copy_span(src, len, dst, cap); return; }
    size_t o = 0;
    for (size_t i = 0; i < len && o + 1 < cap; i++) {
        char c = src[i];
        if (c == '\\' && i + 1 < len) { c = src[++i]; c = (c == 'n') ? '\n' : (c == 'r') ? '\r' : (c == 't') ? '\t' : c; }
        dst[o++] = c;
    }
    dst[o] = '\0';
}

bool kbit_toml_parse_str(const char *data, size_t len, kbit_toml_kv_cb cb, void *user) {
    if (!data || !cb) return false;
    char section[128] = "", key_out[512], val_out[2048];
    for (const char *p = data, *end = data + len; p < end; ) {
        const char *nl = memchr(p, '\n', (size_t)(end - p));
        const char *le = nl ? nl : end, *next = nl ? nl + 1 : end;
        if (le > p && le[-1] == '\r') le--;
        p = skip_ws(p, le);
        if (p == le || *p == '#') { p = next; continue; }

        if (*p != '[' && *p != '"' && *p != '\'') {
            const char *eq = memchr(p, '=', (size_t)(le - p));
            if (!eq || memchr(p, '#', (size_t)(eq - p))) { p = next; continue; }
            const char *k1 = trim_ws(p, eq), *v0 = skip_ws(eq + 1, le);
            if (k1 == p) { p = next; continue; }
            copy_span(p, (size_t)(k1 - p), key_out, sizeof(key_out));
            if (v0 < le && *v0 == '"') {
                const char *q = v0 + 1;
                char *dst = val_out, *dend = val_out + sizeof(val_out) - 1;
                while (q < le) {
                    char c = *q++;
                    if (c == '"') {
                        const char *r = skip_ws(q, le);
                        if (r == le || *r == '#') { *dst = '\0'; if (key_out[0]) cb(section, key_out, val_out, user); goto next_line; }
                        break;
                    }
                    if (c == '\\' && q < le) { c = *q++; c = (c == 'n') ? '\n' : (c == 'r') ? '\r' : (c == 't') ? '\t' : c; }
                    if (dst < dend) *dst++ = c;
                }
            } else if (v0 < le && *v0 == '\'') {
                const char *q = memchr(v0 + 1, '\'', (size_t)(le - (v0 + 1)));
                if (q) {
                    const char *r = skip_ws(q + 1, le);
                    if (r == le || *r == '#') { copy_span(v0 + 1, (size_t)(q - (v0 + 1)), val_out, sizeof(val_out)); if (key_out[0]) cb(section, key_out, val_out, user); goto next_line; }
                }
            } else {
                const char *hash = memchr(v0, '#', (size_t)(le - v0)), *v1 = trim_ws(v0, hash ? hash : le);
                copy_span(v0, (size_t)(v1 - v0), val_out, sizeof(val_out));
                if (key_out[0]) cb(section, key_out, val_out, user);
                goto next_line;
            }
        }

        const char *eq = NULL, *ce = le;
        bool in_dq = false, in_sq = false;
        for (const char *q = p; q < le; q++) {
            char c = *q;
            if (in_dq) { if (c == '\\' && q + 1 < le) q++; else if (c == '"') in_dq = false; }
            else if (in_sq) { if (c == '\'') in_sq = false; }
            else if (c == '"') in_dq = true;
            else if (c == '\'') in_sq = true;
            else if (c == '#') { ce = q; break; }
            else if (c == '=' && !eq) eq = q;
        }
        ce = trim_ws(p, ce);
        if (*p == '[') {
            const char *rb = ce;
            while (rb > p + 1 && rb[-1] != ']') rb--;
            if (rb > p + 2 && rb[-1] == ']') {
                const char *s0 = skip_ws(p + 1, rb - 1), *s1 = trim_ws(s0, rb - 1);
                unquote_span(s0, (size_t)(s1 - s0), section, sizeof(section));
            }
        } else if (eq) {
            const char *k1 = trim_ws(p, eq), *v0 = skip_ws(eq + 1, ce);
            if (k1 > p) {
                unquote_span(p, (size_t)(k1 - p), key_out, sizeof(key_out));
                unquote_span(v0, (size_t)(ce - v0), val_out, sizeof(val_out));
                if (key_out[0]) cb(section, key_out, val_out, user);
            }
        }
next_line:
        p = next;
    }
    return true;
}

bool kbit_toml_parse_file(const char *path, kbit_toml_kv_cb cb, void *user) {
    if (!path || !*path || !cb) return false;
    FILE *fp = fopen(path, "rb");
    if (!fp) return false;
    size_t cap = 4096, len = 0;
    char *buf = malloc(cap);
    if (!buf) { fclose(fp); return false; }
    while (len < KBIT_TOML_MAX_BYTES) {
        if (cap - len < 1024) {
            size_t ncap = cap * 2 > KBIT_TOML_MAX_BYTES + 1 ? KBIT_TOML_MAX_BYTES + 1 : cap * 2;
            char *nb = realloc(buf, ncap);
            if (!nb) { free(buf); fclose(fp); return false; }
            buf = nb; cap = ncap;
        }
        size_t want = cap - len - 1;
        if (len + want > KBIT_TOML_MAX_BYTES) want = KBIT_TOML_MAX_BYTES - len;
        size_t n = fread(buf + len, 1, want, fp);
        len += n;
        if (n < want) break;
    }
    fclose(fp); buf[len] = '\0';
    bool ok = kbit_toml_parse_str(buf, len, cb, user);
    free(buf);
    return ok;
}

bool kbit_mkdir_p(const char *dir) {
    if (!dir || !*dir) return false;
    char tmp[4096];
    size_t len = strlen(dir);
    if (len >= sizeof(tmp)) return false;
    memcpy(tmp, dir, len + 1);
    while (len > 1 && tmp[len - 1] == '/') tmp[--len] = '\0';
    for (char *p = tmp + 1; *p; p++)
        if (*p == '/') { *p = '\0'; if (mkdir(tmp, 0755) != 0 && errno != EEXIST) return false; *p = '/'; }
    if (mkdir(tmp, 0755) != 0 && errno != EEXIST) return false;
    struct stat st;
    return stat(tmp, &st) == 0 && S_ISDIR(st.st_mode);
}

void kbit_expand_tilde(const char *in, char *out, size_t cap) {
    if (!out || cap == 0) return;
    if (!in || !*in) { out[0] = '\0'; return; }
    const char *home = (in[0] == '~' && (in[1] == '\0' || in[1] == '/')) ? getenv("HOME") : NULL;
    if (home && *home) snprintf(out, cap, "%s%s", home, in + 1);
    else snprintf(out, cap, "%s", in);
}

bool kbit_config_path(const char *app_name, const char *filename, char *out, size_t cap) {
    if (!app_name || !*app_name || !filename || !*filename || !out || cap == 0) return false;
    const char *xdg = getenv("XDG_CONFIG_HOME"), *home = (xdg && *xdg) ? NULL : getenv("HOME");
    if (!(xdg && *xdg) && !(home && *home)) return false;
    int n = (xdg && *xdg) ? snprintf(out, cap, "%s/%s/%s", xdg, app_name, filename)
                          : snprintf(out, cap, "%s/.config/%s/%s", home, app_name, filename);
    return n > 0 && (size_t)n < cap;
}

bool kbit_toml_bootstrap(const char *user_path, const char *system_path, const char *fallback) {
    if (!user_path || !*user_path) return false;
    char dir[4096];
    int dn = snprintf(dir, sizeof(dir), "%s", user_path);
    if (dn <= 0 || (size_t)dn >= sizeof(dir)) return false;
    char *slash = strrchr(dir, '/');
    if (slash && slash > dir) { *slash = '\0'; kbit_mkdir_p(dir); }
    FILE *dst = fopen(user_path, "wx");
    if (!dst) return errno == EEXIST;
    bool ok = true, copied = false;
    if (system_path && *system_path) {
        FILE *src = fopen(system_path, "rb");
        if (src) {
            char tmp[4096];
            for (size_t n; (n = fread(tmp, 1, sizeof(tmp), src)) > 0; )
                if (fwrite(tmp, 1, n, dst) != n) { ok = false; break; }
            if (ferror(src)) ok = false;
            fclose(src); copied = true;
        }
    }
    if (ok && !copied && fallback) {
        size_t flen = strlen(fallback);
        if (flen > 0 && fwrite(fallback, 1, flen, dst) != flen) ok = false;
    }
    if (fclose(dst) != 0) ok = false;
    if (!ok) unlink(user_path);
    return ok;
}

bool kbit_toml_escape(const char *in, char *out, size_t cap) {
    if (!out || cap == 0) return false;
    out[0] = '\0';
    if (!in) return false;
    size_t o = 0;
    for (const unsigned char *p = (const unsigned char *)in; *p; p++) {
        unsigned char c = *p;
        char esc = (c == '\\') ? '\\' : (c == '"') ? '"' :
                   (c == '\n') ? 'n'  : (c == '\r') ? 'r' : (c == '\t') ? 't' : '\0';
        if (esc) { if (o + 2 >= cap) { out[o] = '\0'; return false; } out[o++] = '\\'; out[o++] = esc; }
        else if (c >= 0x20u) { if (o + 1 >= cap) { out[o] = '\0'; return false; } out[o++] = (char)c; }
    }
    out[o] = '\0';
    return true;
}

bool kbit_parse_bool(const char *s, bool *out) {
    if (!s || !out) return false;
    if (!strcasecmp(s, "true") || !strcmp(s, "1") || !strcasecmp(s, "yes")) return (*out = true, true);
    if (!strcasecmp(s, "false") || !strcmp(s, "0") || !strcasecmp(s, "no")) return (*out = false, true);
    return false;
}

bool kbit_parse_int(const char *s, int *out, int min_v, int max_v) {
    if (!s || !*s || !out) return false;
    char *end = NULL; errno = 0;
    long v = strtol(s, &end, 10);
    if (errno != 0 || end == s || *end != '\0') return false;
    return (*out = (int)(v < min_v ? min_v : v > max_v ? max_v : v), true);
}

bool kbit_parse_double(const char *s, double *out, double min_v, double max_v) {
    if (!s || !*s || !out) return false;
    char *end = NULL; errno = 0;
    double v = strtod(s, &end);
    if (errno != 0 || end == s || *end != '\0' || !isfinite(v)) return false;
    return (*out = v < min_v ? min_v : v > max_v ? max_v : v, true);
}

static bool parse_hex_n(const char *s, size_t n, uint32_t *out) {
    if (!s || !out) return false;
    uint32_t v = 0;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (!isxdigit(c)) return false;
        v = (v << 4) | (c <= '9' ? (uint32_t)(c - '0') : (uint32_t)((c | 32u) - 'a' + 10));
    }
    return s[n] == '\0' ? (*out = v, true) : false;
}

bool kbit_parse_hex_rgb(const char *s, uint32_t *out) { return s && parse_hex_n(*s == '#' ? s + 1 : s, 6, out); }
bool kbit_parse_hex_byte(const char *s, uint8_t *out) { uint32_t v; return out && parse_hex_n(s, 2, &v) && (*out = (uint8_t)v, true); }
