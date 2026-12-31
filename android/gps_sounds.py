"""Regenerate the checked-in offline GPS speech with eSpeak NG and FFmpeg.

Neither program is required for building or running the app. Only the twelve
fixed English phrases in GpsPlan.Cue are synthesized.
"""
import re
import subprocess
from pathlib import Path


def main():
    android = Path(__file__).resolve().parent
    source = (android / "src/com/gta6/ifruit/GpsPlan.java").read_text()
    cues = re.findall(r'^        ([A-Z_]+)\("([^"]+)"\)[,;]$', source, re.MULTILINE)
    if len(cues) != 12:
        raise ValueError("Check GpsPlan.Cue before regenerating speech")
    for name, text in cues:
        path = android / "res/raw" / f"gps_{name.lower()}.ogg"
        wav = subprocess.check_output([
            "espeak-ng", "-D", "-v", "en-us+f3", "-s", "151", "-p", "48", "-z", "--stdout", text,
        ])
        subprocess.run([
            "ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", "pipe:0",
            "-af", "highpass=f=85,loudnorm=I=-16:TP=-1.5:LRA=7",
            "-ar", "24000", "-ac", "1", "-c:a", "libopus", "-b:a", "36k",
            "-application", "voip", "-bitexact", str(path),
        ], input=wav, check=True)


if __name__ == "__main__":
    main()
