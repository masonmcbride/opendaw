# Wire

Wire is a swappable processor for the Pluck, Lead and Bell areas of the
instrument map. The regular executable keeps its built-in sound.

Run `./build-desktop.sh --engine strings` from the repository root. Choose
**File → Load engine** and select the printed DLL or dylib. Open
[False Harmonics](../examples/false-harmonics.odaw) and press **Space**.
The **External** indicator means a module is active. Loading the module
affects the whole session, including preview and WAV export. The project
stores the notes and coordinates, so keep the module with the project.

## Listen to the three regions

Drag across the bar numbers to loop. **S** on a row solos that instrument.

| Bars | Tracks | What to try |
| --- | --- | --- |
| 1–4 | 7 and 8 | Solo 7 near Pluck. Sweep Tone from 0 to 72. Raise the velocity on a single attack to hear the pick and short pitch lift. |
| 9–12 | 9 and 10 | Solo the left and right parts together. Short notes with low Decay give a muted attack. Lengthen a chord and listen to the strings interact through the amp. |
| 13–16 | 11 and 12 | Solo 11 near X 756, Y 371. Drag toward Pluck and back toward Bell. Listen for an upper voice that grows after the strike. |
| 17–24 | All | Clear solo. The high voice sits over a second heavy section, then shorter answers on the right make room for the last stop. |

**Ctrl+Shift+R** returns to the built-in engine. Use **Command** on macOS.
You can also load a previous local module with **Ctrl+R** while the loop plays.

## Model

The [string model](../src/engine/strings.rs) evaluates up to 32 modes at
absolute note age. Tone sets the pick position to `p = 1/2 − Tone/240`.
The pickup position varies with Y. The initial mode amplitudes include
`sin(nπp) sin(nπr) / (n sin(πp))` for pickup position r. This preserves
the dry pluck zeros at multiples of 2, 3, 4 and 5 for Tone settings 0, 40,
60 and 72. Other components can fill those gaps in the final sound.

The mode frequency ratio is `n √((1 + B n²)/(1 + B))`. It holds the first
mode at the intended pitch while stretching higher modes. See Julius O.
Smith's [stiff string model](https://www.dsprelated.com/freebooks/pasp/Stiff_String.html)
for the physical background. The stiffness range, contact and pickup
responses here are creative choices. Velocity changes contact damping,
pick noise and the pitch deflection at onset. Short gates with a low Decay
setting damp the string more quickly.

The overlap of Pluck and Bell controls stiffness and the delayed upper
course. The Lead weight of the main patch controls the track's shared
drive. Its notes and second layer meet before saturation. A cubic
interpolator supplies intermediate samples at 96 kHz. A 33-tap speaker
filter shapes the result before returning to 48 kHz. For each block the
engine reconstructs 19 input frames of history from the score. Loop tails
and new attacks enter the same stage. No previous callback is required.

## Reproduce the sound

Build an offline renderer and run the extra tests with the same configuration.

```sh
mkdir -p build
rustc +1.90.0 --edition 2024 --cfg strings -Dwarnings --test src/main.rs -o build/test-wire
./build/test-wire
rustc +1.90.0 --edition 2024 --cfg strings -Dwarnings -C opt-level=s -C lto -C panic=abort src/main.rs -o build/wire
./build/wire < examples/false-harmonics.odaw > build/false-harmonics.wav
```
