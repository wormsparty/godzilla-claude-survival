"""Musique du monstre, en pistes synchronisées : python3 tools/audio/music.py assets/audio [écoute.wav]

Synthèse pure, sans échantillon externe. Requiert numpy et ffmpeg. Résultat reproductible (graine fixe).
Toutes les pistes ont la même longueur, et chaque son qui dépasse la fin revient au début : la boucle n'a
pas de couture. Le second argument écrit un montage d'écoute des phases du monstre.
Tempo et nombre de mesures sont repris dans `assets/data/main.music.ron`.
"""

import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 44_100
TAU = 2 * np.pi
# 117,6 BPM : un temps dure exactement 22 500 échantillons.
BEAT = 22_500
STEP = BEAT // 4
BAR = BEAT * 4
BARS = 16
LENGTH = BAR * BARS

# Fondamentale et accord de chaque mesure, en notes MIDI. Ré mineur, assombri par le mi bémol.
D, Eb, G, A, Bb = 38, 39, 43, 45, 46
CHORDS = [
    (D, (62, 65, 69)), (D, (62, 65, 69)), (Bb - 12, (62, 65, 70)), (Bb - 12, (62, 65, 70)),
    (G - 12, (62, 67, 70)), (G - 12, (62, 67, 70)), (Eb, (63, 67, 70)), (A - 12, (61, 64, 69)),
] * 2

# Mélodie : (pas de double croche depuis le début, durée en pas, note).
LEAD = [
    (0, 12, 69), (12, 4, 65), (16, 14, 64), (30, 2, 65), (32, 12, 70), (44, 4, 69), (48, 14, 65),
    (64, 12, 67), (76, 4, 70), (80, 14, 74), (96, 8, 75), (104, 8, 70), (112, 14, 73),
    (128, 12, 74), (140, 4, 77), (144, 14, 76), (158, 2, 74), (160, 12, 77), (172, 4, 74), (176, 14, 70),
    (192, 12, 79), (204, 4, 77), (208, 14, 74), (224, 8, 75), (232, 8, 79), (240, 14, 76),
]


def hertz(note):
    return 440 * 2 ** ((note - 69) / 12)


def clock(samples):
    return np.arange(samples) / RATE


def add(track, at, wave, gain=1.0, pan=0.0):
    """Pose un son mono dans une piste stéréo, en rebouclant ce qui dépasse."""
    sides = np.array([np.cos((pan + 1) * np.pi / 4), np.sin((pan + 1) * np.pi / 4)]) * np.sqrt(2) * gain
    index = (at + np.arange(len(wave))) % LENGTH
    track[:, index] += sides[:, None] * wave


def band(wave, low, high):
    spectrum = np.fft.rfft(wave)
    frequency = np.fft.rfftfreq(wave.shape[-1], 1 / RATE)
    spectrum *= 1 / (1 + (low / np.maximum(frequency, 1)) ** 4) / (1 + (frequency / high) ** 4)
    return np.fft.irfft(spectrum, wave.shape[-1])


def noise(rng, samples, low, high):
    wave = band(rng.standard_normal(samples), low, high)
    return wave / np.abs(wave).max()


def edges(samples, attack, release):
    t = clock(samples)
    return np.minimum(1, t / attack) * np.minimum(1, (samples / RATE - t) / release)


def saw(pitch, samples, cutoff, phase=0.0):
    """Dent de scie additive. `cutoff` (Hz, constante ou courbe) ferme le filtre au fil de la note."""
    t = clock(samples)
    wave = np.zeros(samples)
    for harmonic in range(1, int(min(60, 12_000 / pitch)) + 1):
        wave += np.sin(TAU * pitch * harmonic * t + phase * harmonic) / harmonic / (1 + (pitch * harmonic / cutoff) ** 4)
    return wave


def echo(track, steps, feedback, wet):
    """Écho croisé gauche-droite, calé sur le tempo et bouclé."""
    out, tap = track.copy(), track
    for turn in range(1, 6):
        tap = np.roll(tap[::-1], steps * STEP, axis=1) * feedback
        out += tap * wet
    return out


def hall(rng, track, seconds, wet, low=250, high=5000):
    samples = int(seconds * RATE)
    tail = np.zeros((2, LENGTH))
    decay = np.exp(-clock(samples) * 5.5 / seconds) * np.minimum(1, clock(samples) / 0.012)
    for side in range(2):
        tail[side, :samples] = noise(rng, samples, low, high) * decay
    tail /= np.sqrt((tail ** 2).sum(axis=1, keepdims=True))
    return track + wet * np.fft.irfft(np.fft.rfft(track) * np.fft.rfft(tail), LENGTH)


def pump(track, depth):
    """Creux à chaque grosse caisse, la respiration typique du genre."""
    t = np.arange(LENGTH) % BEAT / RATE
    return track * (1 - depth * np.exp(-t * 9) * np.minimum(1, t / 0.004 + 0.3))


def kick():
    t = clock(int(0.34 * RATE))
    return np.sin(TAU * (47 * t + 3.4 * (1 - np.exp(-t * 34)))) * np.exp(-t * 9) * edges(len(t), 0.001, 0.03)


def snare(rng):
    """Réverbération coupée net : elle reste forte, puis s'arrête."""
    t = clock(int(0.3 * RATE))
    body = np.sin(TAU * (182 * t + 0.9 * (1 - np.exp(-t * 50)))) * np.exp(-t * 20)
    crack = noise(rng, len(t), 900, 9000) * np.exp(-t * 28)
    room = noise(rng, len(t), 350, 5500) * (0.42 * np.exp(-t * 2.2)) * np.clip((0.25 - t) / 0.02, 0, 1)
    return body * 0.8 + crack * 0.7 + room


def drums(rng):
    track, low = np.zeros((2, LENGTH)), kick()
    snares = [snare(rng) for _ in range(4)]
    hats = [noise(rng, int(0.09 * RATE), 6500, 15_000) for _ in range(4)]
    for beat in range(BARS * 4):
        add(track, beat * BEAT, low, 0.85)
        if beat % 2:
            add(track, beat * BEAT, snares[beat % 4], 1.15)
    for step in range(BARS * 16):
        bar, place = divmod(step, 16)
        hat = hats[step % 4]
        speed = 18 if place % 4 == 2 else 55
        gain = (0.28, 0.18, 0.5, 0.22)[place % 4]
        add(track, step * STEP, hat * np.exp(-clock(len(hat)) * speed) * edges(len(hat), 0.0005, 0.01), gain, 0.25)
        # Roulement de toms à la fin de chaque moitié.
        if bar % 8 == 7 and place >= 10:
            t = clock(int(0.28 * RATE))
            pitch = 170 - 15 * (place - 10)
            tom = np.sin(TAU * (pitch * t + 1.6 * (1 - np.exp(-t * 26)))) * np.exp(-t * 12) * edges(len(t), 0.001, 0.02)
            add(track, step * STEP, tom, 0.6, (place - 12.5) / 5)
    for bar in (0, 8):
        t = clock(int(1.9 * RATE))
        add(track, bar * BAR, noise(rng, len(t), 3000, 13_000) * np.exp(-t * 2.6) * edges(len(t), 0.001, 0.1), 0.6, -0.2)
    return track


def bass(_):
    track = np.zeros((2, LENGTH))
    octaves = (0, 0, 12, 0, 0, 12, 0, 0, 12, 0, 0, 12, 0, 12, 7, 12)
    for step in range(BARS * 16):
        bar, place = divmod(step, 16)
        samples = int(STEP * 0.92)
        pitch = hertz(CHORDS[bar][0] + octaves[place])
        t = clock(samples)
        # Le filtre s'ouvre lentement sur huit mesures.
        opening = 1300 + 2200 * (bar % 8) / 7
        tone = saw(pitch, samples, 240 + opening * np.exp(-t * 14)) + 0.45 * np.sin(TAU * pitch * t)
        accent = 1.0 if place % 4 == 0 else 0.8
        add(track, step * STEP, np.tanh(1.5 * tone) * edges(samples, 0.003, 0.015), accent)
    return pump(track, 0.5)


def arp(rng):
    track = np.zeros((2, LENGTH))
    order = (0, 2, 1, 3, 2, 4, 3, 5)
    for step in range(BARS * 16):
        bar, place = divmod(step, 16)
        chord = CHORDS[bar][1]
        notes = chord + tuple(note + 12 for note in chord)
        samples = int(0.26 * RATE)
        t = clock(samples)
        pitch = hertz(notes[order[step % 8]])
        sweep = 3200 + 3000 * np.sin(np.pi * step / (BARS * 16)) ** 2
        tone = saw(pitch, samples, 500 + sweep * np.exp(-t * 12)) + 0.6 * saw(pitch * 1.006, samples, 500 + sweep * np.exp(-t * 12), 1.0)
        add(track, step * STEP, tone * np.exp(-t * 9) * edges(samples, 0.002, 0.03), 1.0 if place % 4 else 1.25, 0.45 if step % 2 else -0.45)
    return pump(hall(rng, echo(track, 3, 0.5, 0.55), 1.6, 0.18), 0.35)


def lead(rng):
    track = np.zeros((2, LENGTH))
    for start, length, note in LEAD:
        samples = length * STEP + int(0.18 * RATE)
        t = clock(samples)
        vibrato = 0.0045 * np.sin(TAU * 5.3 * t) * np.clip((t - 0.25) / 0.4, 0, 1)
        shape = edges(samples, 0.03, 0.2)
        for detune, pan in ((-0.005, -0.5), (0.0, 0.0), (0.005, 0.5)):
            pitch = hertz(note) * (1 + detune + vibrato - 0.03 * np.exp(-t * 40))
            phase = TAU * np.cumsum(pitch) / RATE
            tone = sum(np.sin(phase * h) / h / (1 + (hertz(note) * h / 4200) ** 4) for h in range(1, 20))
            add(track, start * STEP, tone * shape, 0.5, pan)
        add(track, start * STEP, sum(np.sin(TAU * hertz(note - 12) * h * t) / h ** 2 for h in (1, 3, 5)) * shape, 0.4)
    return pump(hall(rng, echo(track, 6, 0.42, 0.5), 2.6, 0.3), 0.2)


def tension(rng):
    """Seule au présage : pédale de ré, battement sourd et frottement de demi-ton."""
    t = clock(LENGTH)
    turn = LENGTH / RATE
    cycle = lambda frequency: round(frequency * turn) / turn  # un nombre entier de tours, pour boucler
    track = np.zeros((2, LENGTH))
    for side in range(2):
        for note, gain in ((26, 1.0), (33, 0.5), (38, 0.5)):
            for detune in (-0.11, 0.07 + 0.05 * side):
                pitch = cycle(hertz(note) + detune)
                for h in range(1, 9):
                    track[side] += gain * np.sin(TAU * pitch * h * t + h * side) / h / (1 + (pitch * h / 260) ** 4)
        slow = 0.5 - 0.5 * np.cos(TAU * t * 2 / turn + side * 0.6)
        for note in (62, 63):
            track[side] += 0.16 * slow * np.sin(TAU * cycle(hertz(note) + 0.2 * side) * t)
        air = band(rng.standard_normal(LENGTH), 300, 1400)
        track[side] += 0.35 * air / np.abs(air).max() * slow
    for beat in range(0, BARS * 4, 2):
        for offset, gain in ((0, 1.0), (STEP * 3 // 2, 0.6)):
            b = clock(int(0.4 * RATE))
            pulse = np.sin(TAU * (38 * b + 0.8 * (1 - np.exp(-b * 30)))) * np.exp(-b * 11) * edges(len(b), 0.004, 0.05)
            add(track, beat * BEAT + offset, pulse, 2.2 * gain)
    return track


def impact(rng):
    """Arrivée : chute grave et souffle coupé, par-dessus le premier temps."""
    t = clock(int(3.2 * RATE))
    drop = np.sin(TAU * (30 * t + 9 * (1 - np.exp(-t * 7)))) * np.exp(-t * 1.5)
    brass = sum(saw(hertz(note), len(t), 200 + 2200 * np.exp(-t * 2.4), i) for i, note in enumerate((26, 38, 45, 51)))
    blast = noise(rng, len(t), 80, 4500) * np.exp(-t * 5)
    wave = np.tanh(1.6 * (drop + 0.28 * brass * np.exp(-t * 1.6) + 0.8 * blast)) * edges(len(t), 0.002, 0.6)
    return np.stack([wave, wave])


STEMS = {"drums": (drums, 0.30), "bass": (bass, 0.21), "arp": (arp, 0.14), "lead": (lead, 0.16), "tension": (tension, 0.17)}


def encode(path, wave, codec):
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "2", "-i", "-", *codec, "-bitexact", str(path)],
        input=wave.T.astype("<f4").tobytes(), check=True)


def montage(stems, hit):
    """Les phases à la suite, avec les niveaux approximatifs du jeu."""
    parts = [("tension",), ("drums", "bass", "tension"), tuple(stems), tuple(stems), ("bass", "tension")]
    bars = [4, 2, 8, 8, 4]
    out = np.zeros((2, sum(bars) * BAR))
    at = 0
    for number, (names, count) in enumerate(zip(parts, bars)):
        # Le thème repart du début à l'arrivée.
        source = np.arange(count * BAR) + (0 if number == 0 else at - bars[0] * BAR)
        for name in names:
            out[:, at:at + count * BAR] += stems[name][:, source % LENGTH]
        at += count * BAR
    out[:, bars[0] * BAR:bars[0] * BAR + hit.shape[1]] += hit
    out[:, -BAR:] *= np.linspace(1, 0, BAR)
    return out


def main():
    output = Path(sys.argv[1])
    stems = {}
    for index, (name, (make, loudness)) in enumerate(STEMS.items()):
        wave = make(np.random.default_rng(1100 + index))
        wave -= wave.mean(axis=1, keepdims=True)
        # Niveau réglé sur la puissance moyenne, crêtes arrondies.
        wave *= loudness / np.sqrt((wave ** 2).mean()) * 0.6
        stems[name] = 0.6 * np.tanh(wave / 0.6)
    hit = impact(np.random.default_rng(1200))
    hit *= 0.6 / np.abs(hit).max()
    # Marge commune : toutes les pistes ensemble laissent de la place aux effets.
    scale = 0.7 / np.abs(sum(stems.values())).max()
    stems = {name: wave * scale for name, wave in stems.items()}
    for name, wave in stems.items():
        # La nappe s'entend seule : un encodage plus fin cache mieux le raccord de sa boucle.
        encode(output / f"music_{name}.ogg", wave, ["-c:a", "libvorbis", "-q:a", "7" if name == "tension" else "4"])
        print(f"{name:8} crête {np.abs(wave).max():.2f}  moyenne {20 * np.log10(np.sqrt((wave ** 2).mean())):.1f} dB")
    encode(output / "music_impact.ogg", hit, ["-c:a", "libvorbis", "-q:a", "4"])
    if len(sys.argv) > 2:
        encode(sys.argv[2], np.clip(montage(stems, hit), -1, 1), ["-c:a", "pcm_s16le"])


main()
