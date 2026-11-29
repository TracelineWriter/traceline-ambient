# Lofi samples

Recorded sounds the `lofi` style plays. They are embedded in the crate at
compile time; every file is mono and 16-bit, cut short, faded out, with the
silence before the sound removed and its peak brought to a common level.

| Files | Source | Licence |
| --- | --- | --- |
| `rhodes_*.wav` (32 kHz) | jRhodes3d by Jeffrey Learman, a 1977 Rhodes Mark I Stage 73: <https://github.com/sfzinstruments/jlearman.jRhodes3d> | CC BY 4.0 for distributing the samples; see `LICENSE-jRhodes.txt` |
| `kick_*.wav`, `snare_*.wav`, `hat_*.wav`, `pedal_*.wav` (48 kHz) | Virtuosity Drums by Versilian Studios, the vintage-microphone set (`Samples/lofi`): <https://versilian-studios.com/virtuosity-drums/> | CC0 |

**Rhodes.** The number in a file name is the MIDI note it was recorded at.
`soft` and `medium` are two of the strengths the note was recorded at, the
second softest and the next one up, ordered by measured loudness; each is
the first four seconds of the note.

**Drums.** The digit is the strength of the hit, 1 the softest, and the
letter is the take: `kick_2a` and `kick_2b` are two hits of the same
strength. The kick is the one recorded with the snare wires on, the snare
is struck in its centre, the hat is closed.

## Credit required

The Rhodes licence asks any application that ships these samples to say so
wherever it shows credits: the samples are based on jRhodes3d,
<https://github.com/sfzinstruments/jlearman.jRhodes3d>.
