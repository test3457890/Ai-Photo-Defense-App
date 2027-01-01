# Audio preview: checks on a real device

Automated tests check the sound that the app would send to a device: length, pitch, level, channel order, surround mixing, and the Play and Stop controls. They cannot hear a speaker. Do these checks on a computer with sound before relying on a release.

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
ffmpeg -f lavfi -i "aevalsrc=0|0|0.4*sin(600*2*PI*t)|0|0|0:c=5.1:d=10" centre.wav
```

Record the operating system, output device and app version with your results.

## Checks

| # | Do this | Expect | Windows | macOS | Linux |
|---|---|---|---|---|---|
| 1 | Play `mono.wav` | A steady tone in both speakers, with no click or speed change at the start | | | |
| 2 | Play `rate-8000.wav`, then `rate-192000.wav` | The same pitch as check 1, for 10 seconds each | | | |
| 3 | Play `stereo.wav` | Low tone on the left, high tone on the right | | | |
| 4 | Play `surround.wav` on stereo speakers | Low tone on the left, high tone on the right, for the whole clip | | | |
| 5 | Play `centre.wav` on stereo speakers, then on a single speaker | The tone is heard in the middle, and on the single speaker | | | |
| 6 | Let `mono.wav` play to the end | The end is not cut off, and the button is no longer highlighted about a second later | | | |
| 7 | Play a long file, then choose another file in the list | The sound stops at once | | | |
| 8 | While **A** plays, press **B** for a long file | **A** stops at once, before **B** starts | | | |
| 9 | Press **Stop** while a clip plays | Silence at once | | | |
| 10 | Press **A: Original** on a long file, then **Stop** straight away | No sound starts later, and no button stays highlighted | | | |
| 11 | Export a file, then switch quickly between **A** and **B** | Only the last one chosen plays, and the two are about equally loud | | | |
| 12 | Disable or unplug every output, then play | "No audio output device" appears, the app keeps working, and no button stays highlighted | | | |
| 13 | Connect the output again and play | Sound works without restarting the app | | | |
| 14 | Unplug headphones while a clip plays, then play again | The app keeps working and the new clip uses the current output. Without playing again, the highlight clears about five seconds after the clip would have ended | | | |
| 15 | Change the system's default output, then play again | The new output is used | | | |
| 16 | Play through Bluetooth headphones | The start and the end of the clip are not cut off | | | |
| 17 | Press **Stop**, then play sound in another app | The other app is not blocked | | | |

## Known limits

- The preview plays the first two minutes only, and keeps at most 256 MB of sound in memory. Files with many channels or a very high sample rate stop earlier, and the app says so.
- On stereo speakers, surround files are mixed: the centre is heard on both sides and the bass effects channel is left out. The mix is quieter than a stereo file, so that it cannot distort. Exports keep every channel.
