#include "kbit.h"

#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <unistd.h>

#define KBIT_TOML_MAX_BYTES (1024u * 1024u)

static char *trim_ws_inplace(char *s) {
    while (*s && isspace((unsigned char)*s)) s++;
    size_t n = strlen(s);
    while (n > 0 && isspace((unsigned char)s[n - 1])) s[--n] = '\0';
    return s;
}

static bool unquote_toml_string(const char *src, char *dst, size_t cap) {
    if (!src || !dst || cap == 0) return false;
    size_t len = strlen(src);
    if (len < 2) {
        snprintf(dst, cap, "%s", src);
        return true;
    }
    char q = src[0];
    if (q != '"' && q != '\'') {
        snprintf(dst, cap, "%s", src);
        return true;
    }
    if (src[len - 1] != q) {
        snprintf(dst, cap, "%s", src);
        return true;
    }
    size_t o = 0;
    for (size_t i = 1; i + 1 < len && o + 1 < cap; i++) {
        if (q == '"' && src[i] == '\\' && i + 2 < len) {
            i++;
            switch (src[i]) {
                case 'n':  dst[o++] = '\n'; break;
                case 'r':  dst[o++] = '\r'; break;
                case 't':  dst[o++] = '\t'; break;
                case '\\': dst[o++] = '\\'; break;
                case '"':  dst[o++] = '"';  break;
                default:   dst[o++] = src[i]; break;
            }
        } else {
            dst[o++] = src[i];
        }
    }
    dst[o] = '\0';
    return true;
}

static void strip_comment_outside_quotes(char *line) {
    bool in_dq = false, in_sq = false;
    for (char *p = line; *p; p++) {
        if (in_dq) {
            if (*p == '\\' && p[1]) { p++; continue; }
            if (*p == '"') in_dq = false;
        } else if (in_sq) {
            if (*p == '\'') in_sq = false;
        } else {
            if (*p == '"') in_dq = true;
            else if (*p == '\'') in_sq = true;
            else if (*p == '#') { *p = '\0'; return; }
        }
    }
}

static char *find_eq_outside_quotes(char *line) {
    bool in_dq = false, in_sq = false;
    for (char *p = line; *p; p++) {
        if (in_dq) {
            if (*p == '\\' && p[1]) { p++; continue; }
            if (*p == '"') in_dq = false;
        } else if (in_sq) {
            if (*p == '\'') in_sq = false;
        } else {
            if (*p == '"') in_dq = true;
            else if (*p == '\'') in_sq = true;
            else if (*p == '=') return p;
        }
    }
    return NULL;
}

bool kbit_toml_parse_str(const char *data, size_t len, kbit_toml_kv_cb cb, void *user) {
    if (!data || !cb) return false;
    char section[128] = "";
    size_t pos = 0;
    char line[4096];
    char key_out[512];
    char val_out[2048];

    while (pos < len) {
        size_t start = pos;
        while (pos < len && data[pos] != '\n') pos++;
        size_t llen = pos - start;
        if (pos < len && data[pos] == '\n') pos++;
        if (llen > 0 && data[start + llen - 1] == '\r') llen--;
        if (llen >= sizeof(line)) llen = sizeof(line) - 1;
        memcpy(line, data + start, llen);
        line[llen] = '\0';

        strip_comment_outside_quotes(line);
        char *s = trim_ws_inplace(line);
        if (!*s) continue;

        if (*s == '[') {
            char *end = strrchr(s, ']');
            if (end && end > s + 1) {
                *end = '\0';
                char *sec = trim_ws_inplace(s + 1);
                unquote_toml_string(sec, section, sizeof(section));
            }
            continue;
        }

        char *eq = find_eq_outside_quotes(s);
        if (!eq) continue;
        *eq = '\0';
        char *k = trim_ws_inplace(s);
        char *v = trim_ws_inplace(eq + 1);
        if (!*k) continue;

        unquote_toml_string(k, key_out, sizeof(key_out));
        unquote_toml_string(v, val_out, sizeof(val_out));
        if (key_out[0]) {
            cb(section, key_out, val_out, user);
        }
    }
    return true;
}

bool kbit_toml_parse_file(const char *path, kbit_toml_kv_cb cb, void *user) {
    if (!path || !*path || !cb) return false;
    FILE *fp = fopen(path, "rb");
    if (!fp) return false;

    size_t cap = 4096;
    size_t len = 0;
    char *buf = malloc(cap);
    if (!buf) {
        fclose(fp);
        return false;
    }

    for (;;) {
        if (len >= KBIT_TOML_MAX_BYTES) break;
        if (cap - len < 1024) {
            size_t ncap = cap * 2;
            if (ncap > KBIT_TOML_MAX_BYTES + 1) ncap = KBIT_TOML_MAX_BYTES + 1;
            char *nb = realloc(buf, ncap);
            if (!nb) {
                free(buf);
                fclose(fp);
                return false;
            }
            buf = nb;
            cap = ncap;
        }
        size_t want = cap - len - 1;
        if (len + want > KBIT_TOML_MAX_BYTES) want = KBIT_TOML_MAX_BYTES - len;
        size_t n = fread(buf + len, 1, want, fp);
        len += n;
        if (n < want) break;
    }
    fclose(fp);
    buf[len] = '\0';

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
    for (char *p = tmp + 1; *p; p++) {
        if (*p == '/') {
            *p = '\0';
            if (mkdir(tmp, 0755) != 0 && errno != EEXIST) return false;
            *p = '/';
        }
    }
    if (mkdir(tmp, 0755) != 0 && errno != EEXIST) return false;
    struct stat st;
    return stat(tmp, &st) == 0 && S_ISDIR(st.st_mode);
}

void kbit_expand_tilde(const char *in, char *out, size_t cap) {
    if (!out || cap == 0) return;
    if (!in || !*in) {
        out[0] = '\0';
        return;
    }
    if (in[0] == '~' && (in[1] == '\0' || in[1] == '/')) {
        const char *home = getenv("HOME");
        if (home && *home) {
            snprintf(out, cap, "%s%s", home, in + 1);
            return;
        }
    }
    snprintf(out, cap, "%s", in);
}

bool kbit_config_path(const char *app_name, const char *filename, char *out, size_t cap) {
    if (!app_name || !*app_name || !filename || !*filename || !out || cap == 0) return false;
    const char *xdg = getenv("XDG_CONFIG_HOME");
    int n;
    if (xdg && *xdg) {
        n = snprintf(out, cap, "%s/%s/%s", xdg, app_name, filename);
    } else {
        const char *home = getenv("HOME");
        if (!home || !*home) return false;
        n = snprintf(out, cap, "%s/.config/%s/%s", home, app_name, filename);
    }
    return n > 0 && (size_t)n < cap;
}

bool kbit_toml_bootstrap(const char *user_path, const char *system_path,
                         const char *fallback_content) {
    if (!user_path || !*user_path) return false;
    char dir[4096];
    snprintf(dir, sizeof(dir), "%s", user_path);
    char *slash = strrchr(dir, '/');
    if (slash && slash > dir) {
        *slash = '\0';
        kbit_mkdir_p(dir);
    }

    FILE *dst = fopen(user_path, "wx");
    if (!dst) return errno == EEXIST;

    bool copied = false;
    if (system_path && *system_path) {
        FILE *src = fopen(system_path, "rb");
        if (src) {
            char tmp[4096];
            size_t n;
            while ((n = fread(tmp, 1, sizeof(tmp), src)) > 0) {
                if (fwrite(tmp, 1, n, dst) != n) break;
            }
            fclose(src);
            copied = true;
        }
    }
    if (!copied && fallback_content) {
        fputs(fallback_content, dst);
    }
    fclose(dst);
    return true;
}

bool kbit_toml_escape(const char *in, char *out, size_t cap) {
    if (!in || !out || cap == 0) return false;
    size_t o = 0;
    for (const unsigned char *p = (const unsigned char *)in; *p; p++) {
        const char *rep = NULL;
        char single[2] = { 0, 0 };
        switch (*p) {
            case '\\': rep = "\\\\"; break;
            case '"':  rep = "\\\""; break;
            case '\n': rep = "\\n";  break;
            case '\r': rep = "\\r";  break;
            case '\t': rep = "\\t";  break;
            default:
                if (*p < 0x20u) continue;
                single[0] = (char)*p;
                rep = single;
                break;
        }
        size_t rlen = strlen(rep);
        if (o + rlen >= cap) return false;
        memcpy(out + o, rep, rlen);
        o += rlen;
    }
    out[o] = '\0';
    return true;
}

bool kbit_parse_bool(const char *s, bool *out) {
    if (!s || !out) return false;
    if (strcasecmp(s, "true") == 0 || strcmp(s, "1") == 0 || strcasecmp(s, "yes") == 0) {
        *out = true;
        return true;
    }
    if (strcasecmp(s, "false") == 0 || strcmp(s, "0") == 0 || strcasecmp(s, "no") == 0) {
        *out = false;
        return true;
    }
    return false;
}

bool kbit_parse_int(const char *s, int *out, int min_v, int max_v) {
    if (!s || !*s || !out) return false;
    char *end = NULL;
    errno = 0;
    long v = strtol(s, &end, 10);
    if (errno != 0 || end == s || *end != '\0') return false;
    if (v < min_v) v = min_v;
    if (v > max_v) v = max_v;
    *out = (int)v;
    return true;
}

bool kbit_parse_double(const char *s, double *out, double min_v, double max_v) {
    if (!s || !*s || !out) return false;
    char *end = NULL;
    errno = 0;
    double v = strtod(s, &end);
    if (errno != 0 || end == s || *end != '\0' || !isfinite(v)) return false;
    if (v < min_v) v = min_v;
    if (v > max_v) v = max_v;
    *out = v;
    return true;
}

static bool parse_hex_n(const char *s, size_t n, uint32_t *out) {
    if (!s || !out) return false;
    uint32_t v = 0;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (!isxdigit(c)) return false;
        v = (v << 4) | (c <= '9' ? (uint32_t)(c - '0') : (uint32_t)((c | 32u) - 'a' + 10));
    }
    if (s[n] != '\0') return false;
    *out = v;
    return true;
}

bool kbit_parse_hex_rgb(const char *s, uint32_t *out) {
    if (!s || !out) return false;
    if (*s == '#') s++;
    return parse_hex_n(s, 6, out);
}

bool kbit_parse_hex_byte(const char *s, uint8_t *out) {
    if (!s || !out) return false;
    uint32_t v = 0;
    if (!parse_hex_n(s, 2, &v)) return false;
    *out = (uint8_t)v;
    return true;
}
