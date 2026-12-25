// Loads a CLAP plugin on Linux and measures the processor time and memory it takes. See README.md.
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <clap/clap.h>
#include <dlfcn.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#define BL 256
static double cpu(clockid_t c) {
    struct timespec t;
    clock_gettime(c, &t);
    return t.tv_sec + t.tv_nsec * 1e-9;
}
static void mem(const char *w) {
    FILE *f = fopen("/proc/self/smaps_rollup", "r");
    char l[200];
    long pss = 0, anon = 0;
    while (fgets(l, 200, f)) {
        sscanf(l, "Pss: %ld", &pss);
        sscanf(l, "Anonymous: %ld", &anon);
    }
    fclose(f);
    printf("mem %-14s total %.1f MB, own data %.1f MB\n", w, pss / 1024., anon / 1024.);
}
static volatile int want;
static pthread_t mainid;
static const clap_plugin_t *P;
static void n1(const clap_host_t *h) {}
static void cb(const clap_host_t *h) { want = 1; }
static struct {
    int fd;
    clap_posix_fd_flags_t fl;
} F[32];
static int nf;
static struct {
    clap_id id;
    unsigned ms;
    double nx;
} Tm[32];
static int nt;
static clap_id nid = 1;
static bool fr(const clap_host_t *h, int fd, clap_posix_fd_flags_t f) {
    F[nf].fd = fd;
    F[nf++].fl = f;
    return 1;
}
static bool fm(const clap_host_t *h, int fd, clap_posix_fd_flags_t f) { return 1; }
static bool fu(const clap_host_t *h, int fd) {
    for (int i = 0; i < nf; i++)
        if (F[i].fd == fd) {
            F[i] = F[--nf];
            return 1;
        }
    return 0;
}
static bool tr(const clap_host_t *h, uint32_t ms, clap_id *id) {
    Tm[nt].id = *id = nid++;
    Tm[nt].ms = ms;
    Tm[nt++].nx = 0;
    return 1;
}
static bool tu(const clap_host_t *h, clap_id id) {
    for (int i = 0; i < nt; i++)
        if (Tm[i].id == id) {
            Tm[i] = Tm[--nt];
            return 1;
        }
    return 0;
}
static bool b1(const clap_host_t *h) { return 1; }
static bool rr(const clap_host_t *h, uint32_t a, uint32_t b) { return 1; }
static void cl(const clap_host_t *h, bool d) {}
static const clap_host_gui_t HG = {n1, rr, b1, b1, cl};
static const clap_host_posix_fd_support_t HF = {fr, fm, fu};
static const clap_host_timer_support_t HT = {tr, tu};
static __thread int isaudio;
static bool im(const clap_host_t *h) { return !isaudio; }
static bool ia(const clap_host_t *h) { return isaudio; }
static const clap_host_thread_check_t TC = {im, ia};
static const void *ext(const clap_host_t *h, const char *i) {
    if (!strcmp(i, CLAP_EXT_GUI))
        return &HG;
    if (!strcmp(i, CLAP_EXT_POSIX_FD_SUPPORT))
        return &HF;
    if (!strcmp(i, CLAP_EXT_TIMER_SUPPORT))
        return &HT;
    if (!strcmp(i, CLAP_EXT_THREAD_CHECK))
        return &TC;
    return 0;
}
static clap_host_t H = {CLAP_VERSION_INIT, 0, "bench", "x", "x", "1", ext, n1, n1, cb};
static clap_event_midi_t E[64];
static int ne;
static clap_event_param_value_t E_param[8];
static int np;
static double song_beat = -1;
static uint32_t es(const clap_input_events_t *l) { return np + ne; }
static const clap_event_header_t *eg(const clap_input_events_t *l, uint32_t i) {
    return (int)i < np ? &E_param[i].header : &E[i - np].header;
}
static bool tp(const clap_output_events_t *l, const clap_event_header_t *e) { return 1; }
static void ev(int a, int b, int c) {
    clap_event_midi_t m = {{sizeof m, 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, 0}, 0, {a, b, c}};
    E[ne++] = m;
}
static float L[BL], R[BL];
static unsigned long long hash;
static double energy;
static void run(const clap_plugin_t *p) {
    float *o[2] = {L, R};
    clap_audio_buffer_t O = {o, 0, 2};
    clap_input_events_t I = {0, es, eg};
    clap_output_events_t U = {0, tp};
    static clap_event_transport_t T = {{sizeof T, 0, 0, CLAP_EVENT_TRANSPORT, 0}};
    clap_process_t q = {0};
    q.transport = &T;
    T.flags = song_beat < 0 ? 0 : CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_HAS_BEATS_TIMELINE | CLAP_TRANSPORT_IS_PLAYING;
    T.tempo = 120;
    T.song_pos_beats = song_beat < 0 ? 0 : llround(song_beat * CLAP_BEATTIME_FACTOR);
    q.frames_count = BL;
    q.audio_outputs = &O;
    q.audio_outputs_count = 1;
    q.in_events = &I;
    q.out_events = &U;
    isaudio = 1;
    p->process(p, &q);
    isaudio = 0;
    ne = np = 0;
}
static void obs(void) {
    for (int i = 0; i < BL; i++) {
        unsigned u;
        memcpy(&u, &L[i], 4);
        if (L[i] == 0)
            u = 0;
        hash = hash * 1099511628211ull ^ u;
        energy += L[i] * L[i];
    }
}
static void pump(double s) {
    double e = cpu(CLOCK_MONOTONIC) + s;
    const clap_plugin_posix_fd_support_t *pf = P->get_extension(P, CLAP_EXT_POSIX_FD_SUPPORT);
    const clap_plugin_timer_support_t *pt = P->get_extension(P, CLAP_EXT_TIMER_SUPPORT);
    while (cpu(CLOCK_MONOTONIC) < e) {
        struct pollfd p[32];
        int n = nf;
        for (int i = 0; i < n; i++) {
            p[i].fd = F[i].fd;
            p[i].events = POLLIN;
        }
        poll(p, n, 4);
        for (int i = 0; i < n; i++)
            if (p[i].revents && pf)
                pf->on_fd(P, p[i].fd, CLAP_POSIX_FD_READ);
        double t = cpu(CLOCK_MONOTONIC);
        for (int i = 0; i < nt; i++)
            if (t >= Tm[i].nx) {
                Tm[i].nx = t + Tm[i].ms / 1000.;
                pt->on_timer(P, Tm[i].id);
            }
        if (want) {
            want = 0;
            P->on_main_thread(P);
        }
    }
}
static int xe(Display *d, XErrorEvent *e) { return 0; }
int main(int c, char **v) {
    setvbuf(stdout, 0, _IONBF, 0);
    const char *mode = v[2];
    mem("host alone");
    void *d = dlopen(v[1], RTLD_NOW);
    if (!d) {
        puts(dlerror());
        return 1;
    }
    const clap_plugin_entry_t *e = dlsym(d, "clap_entry");
    e->init(v[1]);
    const clap_plugin_factory_t *f = e->get_factory(CLAP_PLUGIN_FACTORY_ID);
    const char *id = f->get_plugin_descriptor(f, 0)->id;
    int N = !strcmp(mode, "mem") ? 9 : 1;
    const clap_plugin_t *A[9];
    for (int i = 0; i < N; i++) {
        A[i] = f->create_plugin(f, &H, id);
        A[i]->init(A[i]);
        A[i]->activate(A[i], 48000, 1, BL);
        A[i]->start_processing(A[i]);
        P = A[i];
        pump(.3);
        for (int k = 0; k < 100; k++) {
            if (!k)
                ev(0x90, 60, 90);
            if (k == 50)
                ev(0x80, 60, 0);
            run(A[i]);
        }
        if (!i)
            mem("1 plugin");
    }
    if (N > 1)
        mem("9 plugins");
    P = A[0];
    if (!strcmp(mode, "cpu")) {
        int secs = 20, B = secs * 48000 / BL;
        for (int voices = 0; voices <= 16; voices = voices ? voices * (voices == 1 ? 8 : 2) : 1) {
            double best = 1e9;
            for (int rep = 0; rep < 5; rep++) {
                for (int k = 0; k < 3000; k++)
                    run(P);
                for (int i = 0; i < voices; i++)
                    ev(0x90, 36 + 3 * i, 100);
                run(P);
                double t = cpu(CLOCK_THREAD_CPUTIME_ID);
                for (int k = 0; k < B; k++)
                    run(P);
                t = cpu(CLOCK_THREAD_CPUTIME_ID) - t;
                if (t < best)
                    best = t;
                for (int i = 0; i < voices; i++)
                    ev(0x80, 36 + 3 * i, 0);
                run(P);
            }
            printf("cpu %2d notes  %.3f %% of one core\n", voices, 100 * best / secs);
        }
        double tot = 0;
        for (int g = 0; g < 32; g++) {
            ev(0xC0, g, 0);
            run(P);
            pump(.02);
            for (int k = 0; k < 1500; k++)
                run(P);
            hash = 1469598103934665603ull;
            energy = 0;
            for (int i = 0; i < 16; i++)
                ev(0x90, 36 + 3 * i, 100);
            double t = cpu(CLOCK_THREAD_CPUTIME_ID);
            double tt = 0;
            for (int k = 0; k < 1875; k++) {
                t = cpu(CLOCK_THREAD_CPUTIME_ID);
                run(P);
                tt += cpu(CLOCK_THREAD_CPUTIME_ID) - t;
                obs();
            }
            tot += tt;
            printf("sound %d %016llx energy %.1f\n", g, hash, energy);
            for (int i = 0; i < 16; i++)
                ev(0x80, 36 + 3 * i, 0);
            run(P);
        }
        printf("cpu 32 sounds, 16 notes each  %.3f %% of one core\n", 100 * tot / 320);
    }
    // Dexide only: a song runs at 120, the chords play four bars and the arp plays the chords.
    if (!strcmp(mode, "song")) {
        const clap_plugin_params_t *pp = P->get_extension(P, CLAP_EXT_PARAMS);
        for (int g = 0; g < 3; g++) {
            const char *names[] = {"Chords on", "Arp on"};
            for (uint32_t k = 0; k < pp->count(P); k++) {
                clap_param_info_t I;
                pp->get_info(P, k, &I);
                for (int j = 0; j < 2; j++)
                    if (!strcmp(I.name, names[j])) {
                        clap_event_param_value_t m = {{sizeof m, 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, 0},
                                                      I.id, 0, -1, -1, -1, -1, g > j};
                        E_param[np++] = m;
                    }
            }
            double t = 0;
            for (int s = 0; s < 32; s++) {
                ev(0xC0, s, 0);
                for (int k = 0; k < 1500; k++) {
                    song_beat = k * (BL / 48000.) * 2;
                    double u = cpu(CLOCK_THREAD_CPUTIME_ID);
                    run(P);
                    t += cpu(CLOCK_THREAD_CPUTIME_ID) - u;
                }
                song_beat = -1;
                for (int k = 0; k < 1500; k++)
                    run(P);
            }
            const char *what[] = {"both off, silent", "chords", "chords and arp"};
            printf("song, %-18s %.3f %% of one core\n", what[g], 100 * t / (32 * 1500 * BL / 48000.));
        }
    }
    if (!strcmp(mode, "gui")) {
        const clap_plugin_gui_t *g = P->get_extension(P, CLAP_EXT_GUI);
        XInitThreads();
        XSetErrorHandler(xe);
        Display *x = XOpenDisplay(0);
        uint32_t w = 900, h = 600;
        printf("create %d\n", g->create(P, CLAP_WINDOW_API_X11, false));
        g->get_size(P, &w, &h);
        Window n = XCreateSimpleWindow(x, DefaultRootWindow(x), 0, 0, w, h, 0, 0, 0);
        XMapWindow(x, n);
        XSync(x, 0);
        clap_window_t W = {CLAP_WINDOW_API_X11};
        W.x11 = n;
        g->set_parent(P, &W);
        g->show(P);
        pump(6);
        mem("window open");
        double t = cpu(CLOCK_PROCESS_CPUTIME_ID);
        pump(10);
        printf("cpu window idle %.2f %% of one core (%ux%u)\n", (cpu(CLOCK_PROCESS_CPUTIME_ID) - t) * 10, w, h);
        g->destroy(P);
    }
    fflush(stdout);
    _exit(0);
}
