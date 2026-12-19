"""Sons de survie (ennemis, portes, objets, ambiance) : python3 tools/audio/survival.py assets/audio

Synthèse, sauf le fusil : il part des prises `pistol_indoor_*.ogg` déjà dans le dépôt (CC0), ralenties et épaissies.
Requiert numpy et ffmpeg. Résultat reproductible (graine fixe).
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


def voice(rng, pitch, formants, breath, rough):
    """Gorge : harmoniques de `pitch` (Hz par échantillon) pesées par des formants, plus du souffle."""
    count = len(pitch)
    seconds = count / RATE
    phase = np.cumsum(pitch * (1 + rough * wander(rng, seconds, 34)[:count])) / RATE * TAU
    wave = np.zeros(count)
    for harmonic in range(1, 34):
        frequency = pitch * harmonic
        weight = sum(gain * np.exp(-(((frequency - center) / width) ** 2)) for center, width, gain in formants)
        wave += np.sin(phase * harmonic + rng.uniform(0, TAU)) * weight / harmonic ** 0.4
    wave /= np.abs(wave).max()
    return wave + breath * noise(rng, seconds, 300, 2600)[:count]


def gargle(rng, seconds, depth):
    """Modulation d'eau dans la gorge."""
    return 1 - depth * (0.5 + 0.5 * np.sin(TAU * np.cumsum(14 + 6 * wander(rng, seconds, 5)) / RATE))


def drowned(rng, seconds, high, low, drive, breath=0.25):
    t = clock(seconds) / seconds
    pitch = (high + (low - high) * t) * (1 + 0.06 * wander(rng, seconds, 4))
    wave = voice(rng, pitch, [(330, 170, 1.0), (760, 240, 0.5), (1900, 500, 0.12)], breath, 0.12)
    return np.tanh(wave * gargle(rng, seconds, 0.65) * swell(seconds, seconds * 0.22, seconds * 0.45) * drive)


def clicks(rng, seconds, count, spread=0.0):
    wave = np.zeros(int(seconds * RATE))
    for index in range(count):
        at = int((0.02 + (seconds - 0.12) * (max(0, index + rng.uniform(-0.3, 0.3)) / count) ** (1 + spread)) * RATE)
        at = max(0, at)
        t = clock(0.035)
        ring = np.sin(TAU * rng.uniform(1300, 2500) * t) * np.exp(-t * 190) * rng.uniform(0.5, 1)
        wave[at:at + len(ring)] += ring[:len(wave) - at]
    return wave


def screech(rng, seconds, start, end):
    t = clock(seconds) / seconds
    pitch = start * (end / start) ** t * (1 + 0.04 * wander(rng, seconds, 22))
    wave = voice(rng, pitch, [(1500, 600, 1.0), (3100, 800, 0.6)], 0.7, 0.2)
    return np.tanh(wave * swell(seconds, 0.04, seconds * 0.5) * 1.6)


def thud(rng, seconds, pitch, decay, grit):
    t = clock(seconds)
    body = np.sin(TAU * (pitch * t + 1.6 * (1 - np.exp(-t * 50)))) * np.exp(-t * decay)
    return body + grit * noise(rng, seconds, 200, 2600) * np.exp(-t * decay * 2)


def ring(seconds, partials, decay):
    t = clock(seconds)
    return sum(np.sin(TAU * f * t) * np.exp(-t * decay * (1 + i * 0.4)) / (i + 1) for i, f in enumerate(partials))


def place(total, *parts):
    wave = np.zeros(int(total * RATE))
    for at, part in parts:
        start = int(at * RATE)
        wave[start:start + len(part)] += part[:len(wave) - start]
    return wave


def creak(rng, seconds):
    t = clock(seconds) / seconds
    pitch = 170 + 130 * np.sin(np.pi * t) + 30 * wander(rng, seconds, 12)
    wave = voice(rng, pitch, [(700, 300, 1.0), (1700, 500, 0.5)], 0.1, 0.3)
    return wave * swell(seconds, 0.08, 0.25) * (0.6 + 0.4 * wander(rng, seconds, 9))


def latch(rng):
    return noise(rng, 0.05, 900, 7000) * np.exp(-clock(0.05) * 90) + ring(0.05, [1900, 3300], 90)


def shotgun(source):
    def make(rng):
        raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(source), "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
                             capture_output=True, check=True).stdout
        shot = np.frombuffer(raw, "<f4").astype(float)
        slow = np.interp(np.arange(0, len(shot), 0.68), np.arange(len(shot)), shot)
        seconds = len(slow) / RATE
        low = thud(rng, seconds, 48, 11, 0.5)[:len(slow)]
        return np.tanh((slow / np.abs(slow).max() + 0.7 * low / np.abs(low).max()) * 1.8)
    return make


def ambience(rng):
    """Nappe grave, vent et métal lointain, qui se referme sur elle-même sans couture."""
    seconds, overlap = 34.0, 4.0
    t = clock(seconds)
    drone = sum(np.sin(TAU * f * t + p) * (0.6 + 0.4 * wander(rng, seconds, 0.3))
                for f, p in ((41, 0.0), (41.6, 1.0), (61.5, 2.0), (82.3, 0.5))) / 4
    wind = noise(rng, seconds, 120, 520) * (0.45 + 0.35 * wander(rng, seconds, 0.4)) * 0.5
    sea = noise(rng, seconds, 40, 190) * (0.5 + 0.5 * np.sin(TAU * t / 11.3)) * 0.5
    wave = drone * 0.6 + wind + sea
    for at in (6.4, 17.8, 27.1):
        hull = ring(3.5, [rng.uniform(90, 140), rng.uniform(210, 260), rng.uniform(390, 470)], 1.3)
        wave += place(seconds, (at, hull * swell(3.5, 0.25, 1.5) * 0.09))
    fade = int(overlap * RATE)
    curve = np.sqrt(np.linspace(0, 1, fade))
    wave[:fade] = wave[:fade] * curve + wave[-fade:] * curve[::-1]
    return wave[:-fade]


def recorder(rng):
    hiss = noise(rng, 1.1, 1500, 8000) * 0.12 * swell(1.1, 0.05, 0.2)
    return place(1.3, (0.0, latch(rng)), (0.08, hiss), (0.12, np.sin(TAU * 880 * clock(0.09)) * 0.35), (1.15, latch(rng)))


def ines_hurt(rng):
    t = clock(0.34) / 0.34
    wave = voice(rng, 265 + 70 * np.sin(np.pi * t) - 60 * t, [(800, 260, 1.0), (1400, 320, 0.6), (2900, 500, 0.2)], 0.45, 0.05)
    return place(0.45, (0.0, thud(rng, 0.3, 90, 24, 0.8) * 0.8), (0.03, wave * swell(0.34, 0.02, 0.2) * 0.8))


def sounds(folder):
    return {
        "drowned_idle_1": (lambda r: drowned(r, 2.1, 78, 62, 1.1, 0.45), 0.5),
        "drowned_idle_2": (lambda r: drowned(r, 1.6, 70, 82, 1.0, 0.55), 0.5),
        "drowned_alert": (lambda r: drowned(r, 1.3, 88, 132, 2.2), 0.75),
        "drowned_attack": (lambda r: drowned(r, 0.95, 120, 185, 3.0), 0.85),
        "drowned_hurt": (lambda r: drowned(r, 0.5, 150, 92, 2.4), 0.7),
        "drowned_down": (lambda r: place(1.6, (0.0, drowned(r, 1.1, 120, 52, 1.8)), (0.75, thud(r, 0.5, 60, 13, 0.6))), 0.75),
        "crawler_idle_1": (lambda r: clicks(r, 0.9, 7, 0.3), 0.45),
        "crawler_idle_2": (lambda r: clicks(r, 1.3, 12, -0.3), 0.45),
        "crawler_alert": (lambda r: screech(r, 0.7, 520, 900), 0.6),
        "crawler_attack": (lambda r: place(0.75, (0.0, clicks(r, 0.45, 12, -0.4)), (0.18, screech(r, 0.55, 700, 1150))), 0.7),
        "crawler_hurt": (lambda r: screech(r, 0.5, 980, 340), 0.65),
        "crawler_step": (lambda r: clicks(r, 0.16, 3), 0.35),
        "door_open": (lambda r: place(1.0, (0.0, latch(r)), (0.07, creak(r, 0.8) * 0.5)), 0.5),
        "door_close": (lambda r: place(0.6, (0.0, thud(r, 0.4, 85, 20, 0.5)), (0.05, latch(r))), 0.6),
        "door_locked": (lambda r: place(0.5, (0.0, latch(r)), (0.09, thud(r, 0.2, 130, 40, 0.6) * 0.7), (0.2, latch(r) * 0.7)), 0.55),
        "door_unlock": (lambda r: place(0.6, (0.0, latch(r) * 0.5), (0.14, latch(r) * 0.6), (0.3, thud(r, 0.25, 190, 45, 0.7))), 0.6),
        "door_strike": (lambda r: thud(r, 0.5, 68, 13, 0.7), 0.8),
        "pickup": (lambda r: place(0.28, (0.0, noise(r, 0.16, 700, 3600) * swell(0.16, 0.03, 0.1) * 0.5), (0.1, latch(r) * 0.6)), 0.4),
        # Sons retirés. Leur place reste prise, car le rang fixe la graine des suivants.
        "retired_0": None,
        "heal": (lambda r: place(0.9, (0.0, noise(r, 0.35, 1400, 6500) * swell(0.35, 0.02, 0.1) * 0.7), (0.42, noise(r, 0.4, 500, 2600) * swell(0.4, 0.15, 0.2) * 0.6)), 0.4),
        "retired_1": None,
        "retired_2": None,
        "retired_3": None,
        "ines_hurt": (ines_hurt, 0.7),
        "shotgun_1": (shotgun(folder / "pistol_indoor_1.ogg"), 0.95),
        "shotgun_2": (shotgun(folder / "pistol_indoor_3.ogg"), 0.95),
        "shotgun_reload": (lambda r: place(2.2, *[(0.25 + i * 0.42, place(0.2, (0.0, latch(r) * 0.7), (0.07, thud(r, 0.12, 210, 60, 0.9) * 0.5))) for i in range(3)],
                                           (1.6, thud(r, 0.2, 160, 45, 1.1)), (1.82, thud(r, 0.22, 130, 40, 1.2))), 0.5),
        "lamp": (latch, 0.3),
        "recorder": (recorder, 0.5),
        "ambience": (ambience, 0.35),
        "menu_move": (lambda r: latch(r) * 0.5, 0.15),
        "menu_confirm": (lambda r: thud(r, 0.12, 220, 45, 0.5), 0.25),
        # Os qui craque, puis un choc sourd et mouillé : ne se confond pas avec un coup au corps.
        "headshot": (lambda r: place(0.42, (0.0, noise(r, 0.05, 1800, 7500) * swell(0.05, 0.001, 0.045)),
                                     (0.004, thud(r, 0.3, 120, 26, 0.9) * 0.9),
                                     (0.03, noise(r, 0.2, 350, 1700) * swell(0.2, 0.005, 0.18) * 0.45)), 0.85),
    }


def main():
    output = Path(sys.argv[1])
    for index, (name, recipe) in enumerate(sounds(output).items()):
        if recipe is None:
            continue
        make, peak = recipe
        wave = make(np.random.default_rng(700 + index))
        wave = wave / np.abs(wave).max() * peak
        if name != "ambience":
            fade = min(len(wave), int(0.01 * RATE))
            wave[-fade:] *= np.linspace(1, 0, fade)
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
             "-c:a", "libvorbis", "-q:a", "4", "-bitexact", str(output / f"{name}.ogg")],
            input=wave.astype("<f4").tobytes(), check=True)


main()
