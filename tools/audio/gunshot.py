"""Tirs de pistolet à partir de vrais enregistrements (The Free Firearm Sound Library, CC0).

    python3 tools/audio/gunshot.py "<Prepared SFX Library>" <tir en intérieur> assets/audio

Trois variantes par lieu. En plein air : prise rapprochée d'un Walther PPQ, corps d'un 1911 de près, puis à mi-distance
pour la traîne naturelle. En intérieur : les mêmes prises rapprochées sur un tir dans une petite pièce.
Requiert numpy et ffmpeg. Sources et licence : assets/CREDITS.md.
"""

import subprocess
import sys
from pathlib import Path

import numpy as np

RATE = 48_000
NEAR = "Walther PPQ/X_39P.wav"
BODY = "1911/A_42P.wav"
FAR = "1911/A_34P.wav"


def read(path):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        capture_output=True, check=True).stdout
    return np.frombuffer(raw, "<f4").astype(float)


def shots(wave, seconds):
    """Découpe chaque détonation, calée sur son attaque."""
    peak = np.abs(wave).max()
    found, cursor = [], 0
    while True:
        loud = np.flatnonzero(np.abs(wave[cursor:]) > 0.4 * peak)
        if not len(loud):
            return found
        # Remonter au début du front : un départ tronqué s'entend comme un clic.
        start = max(0, cursor + loud[0] - int(0.002 * RATE))
        cut = wave[start:start + int(seconds * RATE)]
        cut = np.pad(cut, (0, int(seconds * RATE) - len(cut)))
        found.append(cut / np.abs(cut).max())
        cursor = start + RATE


def warm(wave, gain):
    """Relève le grave sous 200 Hz, que les micros de terrain captent peu."""
    spectrum = np.fft.rfft(wave)
    f = np.fft.rfftfreq(len(wave), 1 / RATE)
    shelf = 1 + (gain - 1) / (1 + (f / 200) ** 4)
    return np.fft.irfft(spectrum * shelf / (1 + (35 / np.maximum(f, 1)) ** 4), len(wave))


def save(mix, drive, path):
    # Saturation légère : la crête ne dure que quelques millisecondes.
    mix = np.tanh(mix / np.abs(mix).max() * drive)
    left = np.arange(len(mix), 0, -1) / RATE
    mix *= np.minimum(1, left / 0.4)
    mix *= 0.97 / np.abs(mix).max()
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
         "-c:a", "libvorbis", "-q:a", "7", "-bitexact", str(path)],
        input=mix.astype("<f4").tobytes(), check=True)


def main():
    library, indoor, output = (Path(a) for a in sys.argv[1:])
    seconds = 1.2
    near, body, far = (shots(read(library / name), seconds) for name in (NEAR, BODY, FAR))
    room = shots(read(indoor), seconds)[0]
    t = np.arange(len(room)) / RATE
    for index, close in enumerate(near[:3]):
        # Aucun écho artificiel : des réflexions ajoutées sonnent comme un tir dans un tuyau.
        # La traîne est toujours celle d'un vrai lieu : plein air, ou petite pièce.
        punch = warm(body[index % len(body)], 2.0)
        outdoor = close + 0.6 * punch + 0.45 * warm(far[index % len(far)], 2.0)
        save(outdoor, 2.2, output / f"pistol_outdoor_{index + 1}.ogg")
        # Une seule prise en intérieur : on la relit un peu plus vite ou plus lentement.
        varied = np.interp(t * (1 + 0.03 * (index - 1)), t, room, right=0.0)
        save(varied + 0.6 * close + 0.35 * punch, 2.2, output / f"pistol_indoor_{index + 1}.ogg")


main()
