"""Sons de Ressac et de son passage : python3 tools/audio/monster.py assets/audio

Synthèse pure, sans échantillon externe. Requiert numpy et ffmpeg. Résultat reproductible (graine fixe).
"""

import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 44_100
TAU = 2 * np.pi


def clock(seconds):
    return np.arange(int(seconds * RATE)) / RATE


def noise(rng, seconds, low, high):
    count = int(seconds * RATE)
    spectrum = np.fft.rfft(rng.standard_normal(count))
    frequency = np.fft.rfftfreq(count, 1 / RATE)
    spectrum *= 1 / (1 + (low / np.maximum(frequency, 1)) ** 4) / (1 + (frequency / high) ** 4)
    wave = np.fft.irfft(spectrum, count)
    return wave / np.abs(wave).max()


def wander(rng, seconds, speed):
    """Courbe lente et irrégulière entre -1 et 1."""
    t = clock(seconds)
    points = max(4, int(seconds * speed) + 3)
    return np.interp(t, np.linspace(0, seconds, points), rng.uniform(-1, 1, points))


def swell(seconds, attack, release):
    t = clock(seconds)
    return np.minimum(1, t / attack) * np.minimum(1, np.maximum(0, seconds - t) / release)


def place(total, *parts):
    wave = np.zeros(int(total * RATE))
    for at, part in parts:
        start = int(at * RATE)
        wave[start:start + len(part)] += part[:len(wave) - start]
    return wave


def boom(rng, seconds, pitch, decay, grit):
    """Choc de masse : une fondamentale qui tombe, une harmonique audible sur de petites enceintes, du gravat."""
    t = clock(seconds)
    phase = TAU * (pitch * t + 2.6 * (1 - np.exp(-t * 26)))
    body = np.sin(phase) + 0.45 * np.sin(2.02 * phase) + 0.2 * np.sin(3.1 * phase)
    return np.tanh(1.6 * body * np.exp(-t * decay)) + grit * noise(rng, seconds, 90, 1500) * np.exp(-t * decay * 1.4)


def rubble(rng, seconds, count, low=180, high=2600):
    """Chute de gravats : chocs de plus en plus rares et sourds."""
    wave = np.zeros(int(seconds * RATE))
    for _ in range(count):
        at = (rng.random() ** 1.8) * (seconds - 0.3)
        length = rng.uniform(0.05, 0.25)
        t = clock(length)
        piece = noise(rng, length, low, rng.uniform(0.4, 1.0) * high) * np.exp(-t * rng.uniform(14, 40))
        start = int(at * RATE)
        wave[start:start + len(piece)] += piece * rng.uniform(0.2, 1.0) * (1 - 0.6 * at / seconds)
    return wave / np.abs(wave).max()


def roar(rng, seconds, start, peak, end, air=0.35):
    """Corne de brume vivante : deux gorges désaccordées, des battements, un souffle d'eau."""
    t = clock(seconds) / seconds
    pitch = np.interp(t, [0, 0.18, 0.55, 1], [start, peak, peak * 0.94, end]) * (1 + 0.02 * wander(rng, seconds, 5))
    wave = np.zeros(len(t))
    for detune, weight in ((1.0, 1.0), (1.013, 0.8), (0.502, 0.9)):
        phase = np.cumsum(pitch * detune * (1 + 0.05 * wander(rng, seconds, 26))) / RATE * TAU
        for harmonic in range(1, 26):
            center = pitch.mean() * detune * harmonic
            formant = np.exp(-((center - 270) / 200) ** 2) + 0.55 * np.exp(-((center - 720) / 260) ** 2) + 0.06
            wave += weight * formant * np.sin(harmonic * phase + rng.uniform(0, TAU)) / harmonic ** 0.35
    wave /= np.abs(wave).max()
    gate = 0.75 + 0.25 * np.sin(TAU * np.cumsum(17 + 6 * wander(rng, seconds, 3)) / RATE)
    wave = np.tanh(2.4 * wave * gate) + air * noise(rng, seconds, 250, 2200) * gate
    return wave * swell(seconds, 0.12 * seconds, 0.4 * seconds)


def inhale(rng):
    seconds = 3.2
    t = clock(seconds) / seconds
    air = noise(rng, seconds, 150, 900) * 0.8 + noise(rng, seconds, 700, 3800) * t ** 2
    whine = np.sin(TAU * np.cumsum(70 * 2 ** (2.2 * t)) / RATE) * 0.35 * t
    return (air + whine) * t ** 1.6 * np.minimum(1, (1 - t) / 0.03)


def blast(rng):
    seconds = 3.2
    t = clock(seconds)
    shape = np.minimum(1, t / 0.05) * np.where(t < 1.6, 1.0, np.exp(-(t - 1.6) * 2.6))
    wind = noise(rng, seconds, 60, 900) + 0.6 * noise(rng, seconds, 900, 5200) * (0.7 + 0.3 * wander(rng, seconds, 14))
    return np.tanh(1.5 * (wind * shape + 0.7 * roar(rng, seconds, 70, 96, 58, 0.2)) + place(seconds, (0.0, boom(rng, 1.2, 38, 4, 0.4))))


def rumble(rng):
    """Secousse de présage, sans impact net : on ne sait pas d'où elle vient."""
    seconds = 4.5
    t = clock(seconds)
    ground = noise(rng, seconds, 26, 85) + 0.5 * noise(rng, seconds, 90, 240) * (0.5 + 0.5 * wander(rng, seconds, 7))
    rattle = rubble(rng, seconds, 34, 900, 4800) * 0.16
    return ground * swell(seconds, 1.4, 2.2) * (0.8 + 0.2 * np.sin(TAU * 6.3 * t)) + rattle


def alarm(rng):
    """Alarme de voiture, boucle de 4 s sans couture."""
    t = clock(4.0)
    high = (t % 1.0) < 0.5
    pitch = np.where(high, 880.0, 660.0)
    wave = np.sign(np.sin(TAU * np.cumsum(pitch) / RATE)) * 0.5 + np.sin(TAU * np.cumsum(pitch * 2) / RATE) * 0.3
    gate = np.minimum(1, np.minimum(t % 0.5, 0.5 - t % 0.5) / 0.012)
    spectrum = np.fft.rfft(wave * gate)
    frequency = np.fft.rfftfreq(len(t), 1 / RATE)
    return np.fft.irfft(spectrum / (1 + (frequency / 2300) ** 4), len(t))


def incoming(rng):
    """Débris qui tombe : sifflement descendant qui enfle jusqu'à l'impact."""
    seconds = 1.6
    t = clock(seconds) / seconds
    air = noise(rng, seconds, 200, 1400) * t ** 2
    whistle = np.sin(TAU * np.cumsum(900 * 2 ** (-1.7 * t)) / RATE) * 0.35 * t ** 1.5
    return (air + whistle) * np.minimum(1, (1 - t) / 0.02)


def collapse(rng):
    seconds = 6.0
    return place(seconds, (0.0, boom(rng, 2.5, 34, 2.2, 0.9) * 1.2), (0.35, boom(rng, 2.0, 44, 3.0, 0.8) * 0.7),
                 (0.1, rubble(rng, 5.6, 230) * 0.9), (0.0, noise(rng, seconds, 60, 500) * swell(seconds, 0.1, 5.0) * 0.7))


def explosion(rng):
    seconds = 4.0
    t = clock(seconds)
    fire = noise(rng, seconds, 70, 1600) * np.exp(-t * 1.5) * (0.8 + 0.2 * wander(rng, seconds, 18))
    crack = place(seconds, (0.0, noise(rng, 0.2, 800, 7000) * np.exp(-clock(0.2) * 30)))
    return np.tanh(1.8 * (place(seconds, (0.0, boom(rng, 2.4, 36, 2.4, 0.9))) + fire + crack)) + 0.3 * rubble(rng, seconds, 60, 700, 5000)


def ricochet(rng):
    """Balle sur la peau de pierre : claquement sec et sifflement qui s'éloigne. Dit « inutile »."""
    t = clock(0.55)
    whine = np.sin(TAU * np.cumsum(2900 * np.exp(-t * 1.9)) / RATE) * np.exp(-t * 7) * 0.5
    return whine + place(0.55, (0.0, noise(rng, 0.06, 1200, 7000) * np.exp(-clock(0.06) * 80)))


def gill_hit(rng):
    """Balle dans la chair : choc mouillé et grave, à l'opposé du ricochet."""
    t = clock(0.6)
    wet = noise(rng, 0.6, 250, 1700) * np.exp(-t * 13) * (0.6 + 0.4 * np.sin(TAU * 31 * t))
    return boom(rng, 0.6, 92, 10, 0.5) + wet


def sounds():
    return {
        "ressac_arrival": (lambda r: roar(r, 5.2, 52, 88, 44, 0.45), 0.95),
        "ressac_roar": (lambda r: roar(r, 2.8, 70, 104, 60), 0.85),
        "ressac_hurt": (lambda r: roar(r, 2.6, 150, 128, 50, 0.6), 0.95),
        "ressac_step": (lambda r: place(2.0, (0.0, boom(r, 1.8, 33, 3.4, 0.35)), (0.15, rubble(r, 1.4, 14) * 0.12)), 0.9),
        "ressac_slam": (lambda r: place(2.6, (0.0, boom(r, 2.2, 36, 2.8, 1.0)), (0.04, rubble(r, 2.3, 70) * 0.6)), 0.95),
        "ressac_inhale": (inhale, 0.7),
        "ressac_blast": (blast, 0.95),
        "omen_rumble": (rumble, 0.8),
        "car_alarm": (alarm, 0.45),
        "debris_incoming": (incoming, 0.6),
        "debris_impact": (lambda r: place(1.6, (0.0, boom(r, 1.2, 52, 5.5, 1.1)), (0.03, rubble(r, 1.4, 40) * 0.7)), 0.9),
        "collapse": (collapse, 0.95),
        "explosion": (explosion, 0.98),
        "ricochet": (ricochet, 0.5),
        "gill_hit": (gill_hit, 0.8),
    }


def main():
    output = Path(sys.argv[1])
    for index, (name, (make, peak)) in enumerate(sounds().items()):
        wave = make(np.random.default_rng(4_200 + index))
        wave = wave / np.abs(wave).max() * peak
        if name != "car_alarm":
            fade = min(len(wave), int(0.02 * RATE))
            wave[-fade:] *= np.linspace(1, 0, fade)
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
             "-c:a", "libvorbis", "-q:a", "4", "-bitexact", str(output / f"{name}.ogg")],
            input=wave.astype("<f4").tobytes(), check=True)


main()
