"""Synthétise les effets sonores du projet : python3 tools/audio/sfx.py assets/audio

Aucun échantillon externe. Le pistolet vient de `gunshot.py` et `handling.py`. Requiert numpy et ffmpeg. Résultat reproductible (graine fixe).
"""

import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 44_100


def clock(seconds):
    return np.arange(int(seconds * RATE)) / RATE


def noise(rng, seconds, low, high):
    """Bruit blanc limité à une bande de fréquences."""
    count = int(seconds * RATE)
    spectrum = np.fft.rfft(rng.standard_normal(count))
    frequency = np.fft.rfftfreq(count, 1 / RATE)
    spectrum *= 1 / (1 + (low / np.maximum(frequency, 1)) ** 4) / (1 + (frequency / high) ** 4)
    wave = np.fft.irfft(spectrum, count)
    return wave / np.abs(wave).max()


def step(rng):
    t = clock(0.2)
    heel = noise(rng, 0.2, 60, 420) * np.exp(-t * 42)
    grit = noise(rng, 0.2, 1400, 5200) * np.exp(-((t - 0.035) ** 2) / 0.0005) * 0.22
    return heel + grit


def impact(rng):
    t = clock(0.35)
    return noise(rng, 0.35, 350, 4200) * np.exp(-t * 34) + noise(rng, 0.35, 2200, 8000) * np.exp(-t * 13) * 0.2


def hit(rng):
    t = clock(0.28)
    thud = np.sin(2 * np.pi * (85 * t + 2.2 * (1 - np.exp(-t * 40)))) * np.exp(-t * 22)
    return thud + noise(rng, 0.28, 200, 1500) * np.exp(-t * 38) * 0.9


def dodge(rng):
    t = clock(0.5)
    sweep = np.exp(-((t - 0.16) ** 2) / 0.006)
    return noise(rng, 0.5, 300, 2400) * sweep + noise(rng, 0.5, 60, 300) * np.exp(-((t - 0.33) ** 2) / 0.002) * 0.9


SOUNDS = {
    "step_1": (step, 0.5), "step_2": (step, 0.5), "step_3": (step, 0.5), "step_4": (step, 0.5),
    "impact": (impact, 0.6), "hit": (hit, 0.75), "dodge": (dodge, 0.5),
}


def main():
    output = Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=True)
    for index, (name, (make, peak)) in enumerate(SOUNDS.items(), start=3):
        wave = make(np.random.default_rng(100 + index))
        wave = wave / np.abs(wave).max() * peak
        fade = min(len(wave), int(0.01 * RATE))
        wave[-fade:] *= np.linspace(1, 0, fade)
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
             "-c:a", "libvorbis", "-q:a", "5", "-bitexact", str(output / f"{name}.ogg")],
            input=wave.astype("<f4").tobytes(), check=True)


main()
