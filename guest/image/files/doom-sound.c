// Sound effects and music for doomgeneric, through /dev/dsp.
//
// Effects are mixed from the game's 8-bit samples. Music is played by a small
// two-operator FM synthesiser, which takes either MIDI or Doom's MUS format.
#include <fcntl.h>
#include <math.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/soundcard.h>
#include <unistd.h>

#include "doomtype.h"
#include "i_sound.h"
#include "m_misc.h"
#include "w_wad.h"
#include "z_zone.h"

#define RATE 22050
#define FRAMES 256
#define EFFECTS 16
#define VOICES 24

int use_libsamplerate = 0;
float libsamplerate_scale = 1;

static int dsp = -1;
static pthread_t thread;
static volatile int running;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

// Effects

static struct effect {
    const uint8_t *at, *end;
    uint32_t step, position; // 16.16 fixed point
    int left, right;
} effects[EFFECTS];

static void set_volume(struct effect *e, int volume, int sep)
{
    e->left = volume * (254 - sep) / 127;
    e->right = volume * sep / 127;
}

static int lump_for(sfxinfo_t *s)
{
    char name[9];
    if (s->link)
        s = s->link;
    M_snprintf(name, sizeof name, "ds%s", s->name);
    return W_CheckNumForName(name);
}

static int start_effect(sfxinfo_t *s, int channel, int volume, int sep)
{
    if (dsp < 0 || channel < 0 || channel >= EFFECTS || s->lumpnum < 0)
        return -1;
    int size = W_LumpLength(s->lumpnum);
    const uint8_t *d = W_CacheLumpNum(s->lumpnum, PU_STATIC);
    if (size < 8 + 32 || d[0] != 3 || d[1] != 0)
        return -1;
    uint32_t rate = d[2] | d[3] << 8;
    uint32_t length = d[4] | d[5] << 8 | d[6] << 16 | (uint32_t)d[7] << 24;
    if (length > (uint32_t)size - 8 || length <= 32)
        return -1;
    pthread_mutex_lock(&lock);
    struct effect *e = &effects[channel];
    // The first and last 16 samples are padding.
    e->at = d + 8 + 16;
    e->end = d + 8 + length - 16;
    e->step = (rate << 16) / RATE;
    e->position = 0;
    set_volume(e, volume, sep);
    pthread_mutex_unlock(&lock);
    return channel;
}

static void stop_effect(int channel)
{
    if (channel >= 0 && channel < EFFECTS) {
        pthread_mutex_lock(&lock);
        effects[channel].at = NULL;
        pthread_mutex_unlock(&lock);
    }
}

static void update_effect(int channel, int volume, int sep)
{
    if (channel >= 0 && channel < EFFECTS) {
        pthread_mutex_lock(&lock);
        set_volume(&effects[channel], volume, sep);
        pthread_mutex_unlock(&lock);
    }
}

static boolean effect_playing(int channel)
{
    return channel >= 0 && channel < EFFECTS && effects[channel].at != NULL;
}

// The synthesiser

static int16_t sine[1024];

struct sound {
    float ratio, depth;           // the modulator, relative to the carrier
    float attack, decay, sustain, release; // seconds, except sustain
};

// One sound for each of the 16 General MIDI families.
static const struct sound FAMILIES[16] = {
    { 1, 1.6f, .002f, 1.2f, .10f, .15f },  // piano
    { 3.5f, 1.2f, .001f, .9f, .0f, .3f },  // bells
    { 1, .9f, .01f, .1f, .9f, .05f },      // organ
    { 1, 2.2f, .002f, 1.0f, .25f, .08f },  // guitar
    { 1, 1.8f, .002f, .6f, .35f, .05f },   // bass
    { 1, 1.1f, .06f, .3f, .8f, .15f },     // strings
    { 1, 1.0f, .08f, .3f, .85f, .25f },    // ensemble
    { 1, 2.0f, .03f, .2f, .75f, .08f },    // brass
    { 2, 1.3f, .02f, .2f, .8f, .06f },     // reed
    { 1, .4f, .03f, .2f, .85f, .08f },     // pipe
    { 1, 2.4f, .004f, .3f, .7f, .06f },    // lead
    { 1, 1.0f, .15f, .5f, .8f, .4f },      // pad
    { 2.5f, 1.5f, .05f, .8f, .5f, .4f },   // effects
    { 2, 1.8f, .002f, .7f, .1f, .1f },     // folk
    { 1.4f, 2.0f, .001f, .35f, .0f, .1f }, // percussive
    { 7.1f, 3.0f, .02f, .6f, .3f, .2f },   // noises
};

static struct channel {
    int program, volume, expression, pan, bend, pedal;
} channels[16];

static struct voice {
    int active, channel, note, held, noise;
    float level, target, rate; // the envelope and where it is heading
    int stage;
    const struct sound *sound;
    float velocity, depth;
    uint32_t carrier, modulator, base, step, modstep;
    float sweep;
    uint32_t age;
} voices[VOICES];

static uint32_t clock_age, noise_seed = 1;
static int music_volume = 100;
static const struct sound drum_sound = { 1, 0, .001f, .1f, 0, .1f };

static void tune(struct voice *v)
{
    float semitones = v->note - 69 + (channels[v->channel].bend - 8192) / 4096.0f;
    v->step = (uint32_t)(440.0f * powf(2, semitones / 12) / RATE * 4294967296.0f);
    v->modstep = (uint32_t)(v->step * (double)v->sound->ratio);
}

static void set_stage(struct voice *v, int stage)
{
    float time = stage == 0 ? v->sound->attack : stage == 1 ? v->sound->decay : v->sound->release;
    v->stage = stage;
    v->target = stage == 0 ? 1 : stage == 1 ? v->sound->sustain : 0;
    // Attack is a straight line; the others fall away exponentially.
    v->rate = stage == 0 ? 32 / (time * RATE) : 1 - expf(-32 * 3 / (time * RATE));
}

static void drum(struct voice *v, int note)
{
    static struct sound kinds[VOICES];
    struct sound *s = &kinds[v - voices];
    *s = drum_sound;
    float pitch = 0;
    v->noise = 0;
    v->sweep = 1;
    switch (note) {
    case 35: case 36: pitch = 110; s->decay = .22f; v->sweep = .972f; break;
    case 37: case 39: v->noise = 1; s->decay = .10f; break;
    case 38: case 40: pitch = 190; v->noise = 2; s->decay = .22f; v->sweep = .993f; break;
    case 42: case 44: case 54: case 69: case 70: v->noise = 3; s->decay = .07f; break;
    case 46: case 51: case 53: case 59: v->noise = 3; s->decay = .40f; break;
    case 49: case 52: case 55: case 57: v->noise = 3; s->decay = 1.3f; break;
    case 41: case 43: case 45: case 47: case 48: case 50:
        pitch = 70 + (note - 41) * 14; s->decay = .35f; v->sweep = .985f; break;
    default: pitch = 300 + note * 6; s->decay = .10f; s->ratio = 1.5f; s->depth = 1; break;
    }
    v->sound = s;
    v->step = (uint32_t)(pitch / RATE * 4294967296.0f);
    v->modstep = (uint32_t)(v->step * (double)s->ratio);
}

static void note_off(int channel, int note)
{
    for (struct voice *v = voices; v < voices + VOICES; v++)
        if (v->active && v->channel == channel && v->note == note && v->stage < 2) {
            if (channels[channel].pedal)
                v->held = 1;
            else if (channel != 9)
                set_stage(v, 2);
        }
}

static void note_on(int channel, int note, int velocity)
{
    struct voice *v = voices;
    for (struct voice *w = voices; w < voices + VOICES; w++) {
        if (!w->active) {
            v = w;
            break;
        }
        // Otherwise take over a fading voice, or failing that the oldest.
        if ((w->stage == 2) > (v->stage == 2) || ((w->stage == 2) == (v->stage == 2) && w->age < v->age))
            v = w;
    }
    memset(v, 0, sizeof *v);
    v->channel = channel;
    v->note = note;
    v->velocity = velocity / 127.0f;
    v->age = ++clock_age;
    v->sweep = 1;
    if (channel == 9) {
        drum(v, note);
    } else {
        v->sound = &FAMILIES[channels[channel].program >> 3 & 15];
        tune(v);
    }
    v->depth = v->sound->depth * (.5f + .5f * v->velocity);
    set_stage(v, 0);
    v->active = 1;
}

static void control(int channel, int number, int value)
{
    struct channel *c = &channels[channel];
    switch (number) {
    case 7: c->volume = value; break;
    case 10: c->pan = value; break;
    case 11: c->expression = value; break;
    case 64:
        c->pedal = value >= 64;
        if (!c->pedal)
            for (struct voice *v = voices; v < voices + VOICES; v++)
                if (v->active && v->held && v->channel == channel) {
                    v->held = 0;
                    set_stage(v, 2);
                }
        break;
    case 120: case 123:
        for (struct voice *v = voices; v < voices + VOICES; v++)
            if (v->active && v->channel == channel)
                set_stage(v, 2);
        break;
    case 121: c->expression = 127; c->pedal = 0; c->bend = 8192; break;
    }
}

static void bend(int channel, int value)
{
    channels[channel].bend = value;
    for (struct voice *v = voices; v < voices + VOICES; v++)
        if (v->active && v->channel == channel && channel != 9)
            tune(v);
}

static void silence(void)
{
    memset(voices, 0, sizeof voices);
    for (int i = 0; i < 16; i++)
        channels[i] = (struct channel){ 0, 100, 127, 64, 8192, 0 };
}

// Mixes 32 frames, between which the envelopes stay the same.
static void synthesise(int32_t *out)
{
    for (struct voice *v = voices; v < voices + VOICES; v++) {
        if (!v->active)
            continue;
        if (v->stage == 0) {
            v->level += v->rate;
            if (v->level >= 1) {
                v->level = 1;
                set_stage(v, 1);
            }
        } else {
            v->level += (v->target - v->level) * v->rate;
            if (v->target == 0 && v->level < .002f) {
                v->active = 0;
                continue;
            }
        }
        struct channel *c = &channels[v->channel];
        float volume = v->level * v->velocity * v->velocity * c->volume * c->expression
            * music_volume * (4200.0f / (127 * 127 * 127)) * (v->channel == 9 ? 1.5f : 1);
        int left = volume * (127 - c->pan) / 64, right = volume * c->pan / 64;
        int depth = v->depth * (.4f + .6f * v->level) * 163;
        v->step *= v->sweep;
        for (int i = 0; i < 32; i++) {
            int s;
            v->modulator += v->modstep;
            v->carrier += v->step;
            if (v->noise) {
                noise_seed ^= noise_seed << 13;
                noise_seed ^= noise_seed >> 17;
                noise_seed ^= noise_seed << 5;
                int n = (int16_t)noise_seed;
                // Keeping only the changes makes hiss out of plain noise.
                s = v->noise == 3 ? (n - (int)v->base) / 2 : n * 3 / 4;
                v->base = n;
                if (v->noise == 2)
                    s = s / 2 + sine[v->carrier >> 22] / 2;
            } else {
                int shift = sine[v->modulator >> 22] * depth >> 15;
                s = sine[((v->carrier >> 22) + shift) & 1023];
            }
            out[i * 2] += s * left >> 15;
            out[i * 2 + 1] += s * right >> 15;
        }
    }
}

// Songs

struct track {
    const uint8_t *at, *end;
    int status;
    double due; // in ticks
};

static struct song {
    const uint8_t *data;
    int length, is_mus, tracks, division;
    struct track track[64];
    int volume[16]; // MUS remembers the last volume of each channel
    double ticks_per_frame, now;
    int playing, paused, looping;
} song;

static uint32_t big(const uint8_t *p, int n)
{
    uint32_t v = 0;
    while (n--)
        v = v << 8 | *p++;
    return v;
}

static uint32_t variable(struct track *t)
{
    uint32_t v = 0;
    while (t->at < t->end) {
        v = v << 7 | (*t->at & 127);
        if (!(*t->at++ & 128))
            break;
    }
    return v;
}

static int rewind_song(void)
{
    const uint8_t *d = song.data, *end = d + song.length;
    song.tracks = 0;
    song.now = 0;
    if (song.length > 16 && !memcmp(d, "MUS\x1a", 4)) {
        int start = d[6] | d[7] << 8, length = d[4] | d[5] << 8;
        if (start + length > song.length)
            return 0;
        song.is_mus = 1;
        song.ticks_per_frame = 140.0 / RATE;
        song.track[0] = (struct track){ d + start, d + start + length, 0, 0 };
        song.tracks = 1;
        for (int i = 0; i < 16; i++)
            song.volume[i] = 100;
        return 1;
    }
    if (song.length < 14 || memcmp(d, "MThd", 4))
        return 0;
    song.is_mus = 0;
    song.division = big(d + 12, 2);
    if (song.division == 0 || song.division & 0x8000)
        return 0;
    song.ticks_per_frame = song.division * 2.0 / RATE;
    for (d += 8 + big(d + 4, 4); d + 8 <= end && song.tracks < 64;) {
        uint32_t length = big(d + 4, 4);
        if (length > (uint32_t)(end - d - 8))
            length = end - d - 8;
        if (!memcmp(d, "MTrk", 4)) {
            struct track *t = &song.track[song.tracks++];
            *t = (struct track){ d + 8, d + 8 + length, 0, 0 };
            t->due = variable(t);
        }
        d += 8 + length;
    }
    return song.tracks > 0;
}

static void midi_event(struct track *t)
{
    int status = *t->at;
    if (status & 128)
        t->at++;
    else
        status = t->status;
    if (status == 0xff) {
        int kind = t->at < t->end ? *t->at++ : 0x2f;
        uint32_t n = variable(t);
        if (kind == 0x51 && n == 3 && t->end - t->at >= 3)
            song.ticks_per_frame = song.division * 1e6 / (big(t->at, 3) + 1e-9) / RATE;
        t->at = kind == 0x2f || n > (uint32_t)(t->end - t->at) ? t->end : t->at + n;
        return;
    }
    if (status == 0xf0 || status == 0xf7) {
        uint32_t n = variable(t);
        t->at = n > (uint32_t)(t->end - t->at) ? t->end : t->at + n;
        return;
    }
    t->status = status;
    int kind = status >> 4, channel = status & 15;
    int needed = kind == 12 || kind == 13 ? 1 : 2;
    if (kind < 8 || t->end - t->at < needed) {
        t->at = t->end;
        return;
    }
    int a = t->at[0] & 127, b = needed == 2 ? t->at[1] & 127 : 0;
    t->at += needed;
    if (kind == 9 && b)
        note_on(channel, a, b);
    else if (kind == 8 || kind == 9)
        note_off(channel, a);
    else if (kind == 11)
        control(channel, a, b);
    else if (kind == 12)
        channels[channel].program = a;
    else if (kind == 14)
        bend(channel, a | b << 7);
}

static void mus_event(struct track *t)
{
    static const uint8_t CONTROLS[] = { 0, 0, 1, 7, 10, 11, 91, 93, 64, 67, 120, 123, 126, 127, 121 };
    int last;
    do {
        int event = *t->at++, kind = event >> 4 & 7, channel = event & 15;
        last = event & 128;
        // MUS keeps drums on channel 15 and MIDI keeps them on channel 9.
        channel = channel == 15 ? 9 : channel == 9 ? 15 : channel;
        if (kind == 6 || t->at >= t->end) {
            t->at = t->end;
            return;
        }
        int a = kind == 5 ? 0 : *t->at++;
        if (kind == 0) {
            note_off(channel, a & 127);
        } else if (kind == 1) {
            if (a & 128 && t->at < t->end)
                song.volume[channel] = *t->at++ & 127;
            note_on(channel, a & 127, song.volume[channel]);
        } else if (kind == 2) {
            bend(channel, a * 64);
        } else if (kind == 3 && a >= 10 && a <= 14) {
            control(channel, CONTROLS[a], 0);
        } else if (kind == 4 && t->at < t->end) {
            int value = *t->at++ & 127;
            if (a == 0)
                channels[channel].program = value;
            else if (a < 10)
                control(channel, CONTROLS[a], value);
        }
    } while (!last && t->at < t->end);
    t->due += variable(t);
}

static void advance_song(void)
{
    if (!song.playing || song.paused)
        return;
    song.now += 32 * song.ticks_per_frame;
    int live = 0;
    for (struct track *t = song.track; t < song.track + song.tracks; t++) {
        while (t->at < t->end && t->due <= song.now) {
            if (song.is_mus) {
                mus_event(t);
            } else {
                midi_event(t);
                if (t->at < t->end)
                    t->due += variable(t);
            }
        }
        live |= t->at < t->end;
    }
    if (!live) {
        if (song.looping && song.now > 1)
            rewind_song();
        else
            song.playing = 0;
    }
}

// Output

static void *mix(void *unused)
{
    int32_t sum[FRAMES * 2];
    int16_t out[FRAMES * 2];
    while (running) {
        memset(sum, 0, sizeof sum);
        pthread_mutex_lock(&lock);
        for (int i = 0; i < FRAMES; i += 32) {
            advance_song();
            if (!song.paused)
                synthesise(sum + i * 2);
        }
        for (struct effect *e = effects; e < effects + EFFECTS; e++)
            for (int i = 0; i < FRAMES && e->at; i++) {
                int s = *e->at - 128;
                sum[i * 2] += s * e->left * 3 / 4;
                sum[i * 2 + 1] += s * e->right * 3 / 4;
                e->position += e->step;
                e->at += e->position >> 16;
                e->position &= 0xffff;
                if (e->at >= e->end)
                    e->at = NULL;
            }
        pthread_mutex_unlock(&lock);
        for (int i = 0; i < FRAMES * 2; i++)
            out[i] = sum[i] > 32767 ? 32767 : sum[i] < -32768 ? -32768 : sum[i];
        if (write(dsp, out, sizeof out) < 0)
            usleep(20000);
    }
    return NULL;
}

static boolean start_output(void)
{
    if (dsp >= 0)
        return true;
    dsp = open("/dev/dsp", O_WRONLY | O_CLOEXEC);
    if (dsp < 0)
        return false;
    // Six pieces of 1 KB: about 70 ms, so effects follow the action closely.
    int pieces = 6 << 16 | 10, format = AFMT_S16_LE, stereo = 2, rate = RATE;
    ioctl(dsp, SNDCTL_DSP_SETFRAGMENT, &pieces);
    ioctl(dsp, SNDCTL_DSP_SETFMT, &format);
    ioctl(dsp, SNDCTL_DSP_CHANNELS, &stereo);
    ioctl(dsp, SNDCTL_DSP_SPEED, &rate);
    for (int i = 0; i < 1024; i++)
        sine[i] = 32767 * sinf(i * 6.2831853f / 1024);
    silence();
    running = 1;
    if (pthread_create(&thread, NULL, mix, NULL)) {
        close(dsp);
        dsp = -1;
        running = 0;
        return false;
    }
    return true;
}

static void stop_output(void)
{
    if (dsp < 0)
        return;
    running = 0;
    pthread_join(thread, NULL);
    close(dsp);
    dsp = -1;
}

static boolean init_effects(boolean prefix) { return start_output(); }
static void nothing(void) {}
static void cache(sfxinfo_t *sounds, int count) {}

static void set_music_volume(int volume) { music_volume = volume; }
static void pause_music(void) { song.paused = 1; }
static void resume_music(void) { song.paused = 0; }

static void *register_song(void *data, int length)
{
    struct song *s = calloc(1, sizeof *s);
    s->data = data;
    s->length = length;
    return s;
}

static void stop_song(void)
{
    pthread_mutex_lock(&lock);
    song.playing = 0;
    silence();
    pthread_mutex_unlock(&lock);
}

static void unregister_song(void *handle)
{
    stop_song();
    free(handle);
}

static void play_song(void *handle, boolean looping)
{
    if (!handle || dsp < 0)
        return;
    pthread_mutex_lock(&lock);
    silence();
    song = *(struct song *)handle;
    song.looping = looping;
    song.playing = rewind_song();
    pthread_mutex_unlock(&lock);
}

static boolean music_playing(void) { return song.playing; }

static snddevice_t devices[] = {
    SNDDEVICE_ADLIB, SNDDEVICE_SB, SNDDEVICE_PAS, SNDDEVICE_GUS, SNDDEVICE_WAVEBLASTER,
    SNDDEVICE_SOUNDCANVAS, SNDDEVICE_GENMIDI, SNDDEVICE_AWE32,
};

sound_module_t DG_sound_module = {
    devices, sizeof devices / sizeof *devices, init_effects, stop_output, lump_for, nothing,
    update_effect, start_effect, stop_effect, effect_playing, cache,
};
music_module_t DG_music_module = {
    devices, sizeof devices / sizeof *devices, start_output, nothing, set_music_volume,
    pause_music, resume_music, register_song, unregister_song, play_song, stop_song,
    music_playing, nothing,
};
