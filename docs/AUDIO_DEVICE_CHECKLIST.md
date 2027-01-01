# Audio preview: checks on a real device

Automated tests check the sound that the app would send to a device: length, pitch, level, channel order, and the Play and Stop controls. They cannot hear a speaker. Do these checks on a computer with sound before relying on a release.

Status: **not yet done on any real device.**

## Before you start

- Turn the volume down. Some test files are plain tones.
- Use files you made yourself. With [FFmpeg](https://ffmpeg.org), these commands create safe ones:

```
ffmpeg -f lavfi -i "sine=440:duration=10" -ar 48000 mono.wav
ffmpeg -f lavfi -i "sine=440:duration=10" -ar 8000 rate-8000.wav
ffmpeg -f lavfi -i "sine=440:duration=10" -ar 192000 rate-192000.wav
ffmpeg -f lavfi -i "sine=300:duration=10" -f lavfi -i "sine=900:duration=10" -filter_complex "[0][1]amerge=inputs=2" -ac 2 stereo.wav
ffmpeg -f lavfi -i "aevalsrc=0.2*sin(300*2*PI*t)|0.2*sin(900*2*PI*t)|0|0|0|0:c=5.1:d=10" surround.wav
```

Record the operating system, output device and app version with your results.

## Checks

| # | Do this | Expect | Windows | macOS | Linux |
|---|---|---|---|---|---|
| 1 | Play `mono.wav` | A steady tone in both speakers, with no click or speed change at the start | | | |
| 2 | Play `rate-8000.wav`, then `rate-192000.wav` | The same pitch as check 1, for 10 seconds each | | | |
| 3 | Play `stereo.wav` | Low tone on the left, high tone on the right | | | |
| 4 | Play `surround.wav` on stereo speakers | Low tone on the left, high tone on the right, for the whole clip | | | |
| 5 | Press **Stop** while a clip plays | Silence at once | | | |
| 6 | Press **A: Original** on a long file, then **Stop** straight away | No sound starts later, and no button stays highlighted | | | |
| 7 | Export a file, then switch quickly between **A** and **B** | Only the last one chosen plays, and the two are about equally loud | | | |
| 8 | Disable or unplug every output, then play | "No audio output device" appears, the app keeps working, and no button stays highlighted | | | |
| 9 | Connect the output again and play | Sound works without restarting the app | | | |
| 10 | Unplug headphones while a clip plays, then play again | The app keeps working and the new clip uses the current output | | | |
| 11 | Change the system's default output, then play again | The new output is used | | | |
| 12 | Play through Bluetooth headphones | The start of the clip is not cut off | | | |
| 13 | Press **Stop**, then play sound in another app | The other app is not blocked | | | |

## Known limits

- The preview plays the first two minutes only.
- On stereo speakers, surround files play only the front left and right channels. Speech in the centre channel is not heard. Exports are not affected.
- When a clip ends by itself, its button stays highlighted until you press **Stop**.
