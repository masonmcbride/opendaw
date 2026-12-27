# Room recordings

This bank contains 184 isolated notes and drum strikes from public-domain
[CC0](CC0.txt) collections. [sources.tsv](sources.tsv) lists the original
filename and trim, sample rate, channels, gain and mapping for each take.
The first column follows the bank's group order. The second column is
the sounding MIDI key for pitched instruments or the velocity layer
(0 soft, 1 medium, 2 hard) for percussion.

| Takes | Collection | Material |
| --- | --- | --- |
| 69 | [Meta Steel Guitar v1.0.1](https://github.com/facebookincubator/Meta-open-sound/releases/tag/meta-steel-guitar-v1.0.1) | Soft, medium, hard |
| 15 | [Meta Nylon Guitar v1.0.1](https://github.com/facebookincubator/Meta-open-sound/releases/tag/meta-nylon-guitar-v1.0.1) | Finger and upper-register picked notes |
| 28 | [Meta Electric Bass v1.0.0](https://github.com/facebookincubator/Meta-open-sound/releases/tag/meta-electric-bass-v1.0.0) | Finger and pick |
| 21 | [Meta Piano v1.0.1](https://github.com/facebookincubator/Meta-open-sound/releases/tag/meta-piano-v1.0.1) | Upright piano |
| 15 | [Versilian Community Sample Library](https://github.com/sgossner/VCSL/tree/7f9e4b50cf48d03092cbcb8091c77bc67cd81409) | 11 concert harp notes and 4 glockenspiel strikes |
| 33 | [Big Rusty](https://audizer.com/free-drum-kits/big-rusty/) | Karoryfer Samples, close and overhead mix by Audizer |
| 3 | [Virtuosity Percussion](https://audizer.com/free-drum-kits/virtuosity-percussion/) | Versilian Studios cowbell, Audizer mix |

The Meta inputs were the OGG distributions. The other inputs were WAV.
Pitched recordings were decoded to 32 kHz mono. The drum and percussion
recordings retain 48 kHz stereo. The glockenspiel roots follow the sounding
octave, twelve semitones above the note labels. The table records the start
frame after rate conversion. Excerpts keep the attack and up to 2.5 seconds
of decay. A short raised-cosine fade ends each take. Gain staging uses peak
normalization for storage and a separate scale based on the first 100 ms
for playback.

## Layout

All fields are little-endian. The first two u16 values count groups and
takes. The group directory contains a first index and count, both u16.
Each take occupies 16 bytes of metadata in increasing key order per group.

| Offset | Type | Meaning |
| --- | --- | --- |
| 0 | u8 | MIDI root or percussion layer |
| 1 | u8 | Channels |
| 2 | u16 | Source rate in Hz |
| 4 | u32 | Byte offset from the beginning of the PCM area |
| 8 | u32 | Frame count |
| 12 | f32 | Playback scale before voice and track gain |

Interleaved signed 16-bit PCM immediately follows the last entry.
The engine embeds this file. No decoder, library installation or download
is needed to build or play it.
