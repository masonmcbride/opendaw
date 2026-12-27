# Making music in OpenDAW

Press **Space** to play the built-in *After Hours* loop or **File → New**
to start with five instruments and empty patterns. Use **Command** on Mac
where the shortcuts below use **Ctrl**.

## Set the tempo and choose instruments

Click the BPM number in the top left, type a tempo from 40 to 240 and
press **Enter**. **Esc** cancels. The **−** and **+** buttons adjust
the tempo by one BPM. Hold **Ctrl** to change it by ten.

Each of the 18 rows has its own sound. Click **+** on any empty row and
pick a starting sound. A new pattern appears at the selected bar. Use
the arrow next to an assigned instrument to change its sound and keep
the existing notes. The nine choices are points on the built-in instrument
map. The editor does not load third-party plugins yet.

## Work on a loop

Drag across the bar numbers to hear those bars repeatedly. You can also
click the first bar number, then **Ctrl**-click the last one on another
page. The blue underline shows the active range. Click inside it to seek.
Selecting a clip to edit leaves a multi-bar loop in place.

Press **L** to release a loop. From full-song playback, **L** loops just
the selected bar. Edits, mute, solo, undo and redo work while the loop
plays. Export renders the whole arrangement including its final release.

## Write a pattern

Select a track in the arrangement. The lower grid shows the selected
pattern. Click a pitch to audition it, then draw from left to right to
set the note length. Stack pitches to make a chord. Scroll to reveal
higher or lower notes.

Drag a note's body to move it or its right edge to resize it. Right-click
to erase. The velocity bars below the grid affect every note starting on
that step. **Esc** cancels a gesture. **Ctrl+Z** undoes the whole gesture.

Switch to **Events** for exact start steps, pitches, MIDI numbers, lengths,
velocities, attack counts and slides. Click a row to reveal the pitch in
the piano roll. If playback is stopped you also hear the note.

## Chords, rolls and slides

The **Voicing** strip below the grid remembers separate choices for each
track in the current session. Click a pitch label to hear the settings.

- **Chords** — use the arrows around **Note** for major, minor, seventh,
  suspended, diminished and ninth voicings. Click **Root** to cycle
  inversions. Drag on an empty cell to set the chord's duration. Each
  pitch remains editable. One undo removes the entire chord.
- **Roll** — choose 2× on a single sixteenth for two thirty-second notes.
  Try 3× for a triplet or stretch a 4× roll over several steps. The hits
  grow toward the written velocity. On hats each hit has a distinct
  noise texture and metallic attack.
- **Slide** — choose a destination relative to the note in semitones.
  Hold **Ctrl** on a slide button for octaves. Pitch glides in the second
  half of each attack's gate, then stays at the destination through release.

**Ctrl**-click an existing note to apply the current roll and slide to
it. **Reset** clears the drawing choices for this track. To remove a
note's roll and slide, reset the strip and **Ctrl**-click that note.

## Arrange a variation

- Click an empty cell to place the current pattern. A cell past the last bar
  extends the song. Use **A–H** to choose a slot in the track's pattern bank.
- **Duplicate bar** appends linked copies across all tracks. Editing the
  source changes every linked placement. **Make unique** gives the selected
  placement a free pattern slot with a copy of the notes.
- Drag a clip to move it. **Ctrl**-drag to create a linked copy. Another
  track plays the pattern through its own instrument. Dropping onto an
  occupied cell replaces its placement.
- Right-clicking a clip removes that placement. **Clear** erases a
  pattern's notes everywhere. The minus button removes the last bar.
- **M** and **S** on a row mute or solo the track.

## Build a sound

Drag across the instrument map while a pattern plays. Move from Keys
toward Bell to blend in brighter partials. Adjust tone, decay, pan and
level. **+ Layer** gives the same notes a second voice with its own
position and controls. Tune it in semitones, or hold **Ctrl** for octaves.
Set the second voice's level to zero to turn it off.

## Fit the bass around the kick

Select the bass track and raise **Sub blend**. At 100% the main voice
is centered at the played pitch even with pan turned up. **Tone** brings
out upper harmonics and **Decay** controls the sustain. The second layer
keeps its own pitch and pan, so you can add a brighter octave above it.

Click **Duck from** on the bass to cycle through other tracks. Choose the
kick. Each kick attack briefly lowers the bass, with stronger hits making
a deeper dip. Muting the kick disables its trigger. Cycle back to **Off**
to hear the difference.

## Save and listen

| Action | Shortcut |
| --- | --- |
| Play or pause | Space |
| Stop and return to the start | Home |
| New project or open a file | Ctrl+N or Ctrl+O |
| Save or save a copy | Ctrl+S or Ctrl+Shift+S |
| Undo or redo | Ctrl+Z or Ctrl+Shift+Z |
| Export stereo WAV | Ctrl+E |
| Load a trusted OpenDAW engine | Ctrl+R |
| Switch back to the built-in engine | Ctrl+Shift+R |

An `.odaw` project keeps pattern links, unused slots, instruments, mute and
solo settings. The last 128 undo groups live in the current session.
Live output clamps overloads. Float WAV export preserves peaks above full
scale and includes the final release. Lower voice levels if playback clips.

**File → Load engine** switches the processor for the whole session.
The status bar reads **External** while a replacement is selected.
The choice affects playback, audition and WAV export. It stays active as
you open songs and resets to the built-in processor when you quit.
Keep the module with your project if you need to reproduce its exact sound.
See [building a processor](engine.md#replace-the-processor-during-playback).

## Compare the two Glass Current projects

[Glass Current Live](../examples/glass-current-live.odaw) keeps the same
eight-bar arrangement as [the first native version](../examples/glass-current.odaw).
It adds the original bass slide destinations, a 68% sub blend, kick-triggered
ducking and six hat rolls. Listen at the ends of bars 3 and 4.

The original performance used some simultaneous hats, finer timing and moving
pan. This version uses repeated strokes inside the sixteenth-note grid and
static pan. The two projects let you compare the change with the same synth.
