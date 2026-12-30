# SPDX-License-Identifier: GPL-3.0-or-later
# Imports Piper (GPL-3.0), so this file carries the same licence; the rest of the project is MIT.
"""Keeps Piper voices loaded. Reads {"voice", "text", "device"} JSON lines, plays each, prints "done"."""
import io, json, subprocess, sys, wave
from piper import PiperVoice, SynthesisConfig

voices = {}
for line in sys.stdin:
    try:
        job = json.loads(line)
        path = job["voice"]
        voice = voices.get(path) or voices.setdefault(path, PiperVoice.load(path))
        audio = io.BytesIO()
        with wave.open(audio, "wb") as out:
            voice.synthesize_wav(job["text"], out, syn_config=SynthesisConfig(speaker_id=job["speaker"], length_scale=0.85))
        device = ["--device=" + job["device"]] if job.get("device") else []
        subprocess.run(["paplay", "--client-name=lingobridge-voice", *device], input=audio.getvalue(), check=True)
        print("done", flush=True)
    except Exception as e:
        print(f"error: {e}".replace("\n", " "), flush=True)
