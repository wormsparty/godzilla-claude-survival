"""Manipulation du pistolet à partir de vrais enregistrements : percuteur à vide et rechargement.

    python3 tools/audio/handling.py <percuteur.mp3> <rechargement.wav> assets/audio

Requiert numpy et ffmpeg. Sources et licences : assets/CREDITS.md.
"""

import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 48_000
# nom : (durée en secondes, gain sous 900 Hz, crête)
SOUNDS = {"pistol_dry": (0.3, 2.5, 0.8), "pistol_reload": (1.5, 1.6, 0.8)}


def read(path):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        capture_output=True, check=True).stdout
    return np.frombuffer(raw, "<f4").astype(float)


def main():
    *sources, output = (Path(a) for a in sys.argv[1:])
    for source, (name, (seconds, body, peak)) in zip(sources, SOUNDS.items(), strict=True):
        wave = read(source)
        spectrum = np.fft.rfft(wave)
        f = np.fft.rfftfreq(len(wave), 1 / RATE)
        # Micro proche et sec : un peu de corps, sinon le métal paraît minuscule après un tir.
        spectrum *= (1 + (body - 1) / (1 + (f / 900) ** 4)) / (1 + (60 / np.maximum(f, 1)) ** 4)
        wave = np.fft.irfft(spectrum, len(wave))
        # Le geste commence avec l'appui sur la touche, sans silence d'enregistrement.
        loud = np.flatnonzero(np.abs(wave) > 0.1 * np.abs(wave).max())[0]
        wave = wave[max(0, loud - int(0.004 * RATE)):][:int(seconds * RATE)]
        wave = np.tanh(wave / np.abs(wave).max() * 1.5)
        fade = int(0.04 * RATE)
        wave[-fade:] *= np.linspace(1, 0, fade)
        wave *= peak / np.abs(wave).max()
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
             "-c:a", "libvorbis", "-q:a", "6", "-bitexact", str(output / f"{name}.ogg")],
            input=wave.astype("<f4").tobytes(), check=True)


main()
