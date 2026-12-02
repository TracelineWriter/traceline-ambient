# The piano's table

`piano.txt` is the engine's own piano: a grand piano measured note by note
on a recording and written down as a table of its partials, key by key,
200 kB of text. It is embedded in the crate at compile time, and the
`piano` module plays it: a note is its partials as tones that die away,
and the hammer's blow as noise in bands. It holds no recording.

| File | Measured on | Licence of what it is drawn from |
| --- | --- | --- |
| `piano.txt` | Salamander Grand Piano by Alexander Holm, in the SF2 version assembled by roberto@zenvoid.org for the FreePats project: <https://freepats.zenvoid.org/Piano/SalamanderGrandPiano/SalamanderGrandPiano-SF2-V3+20200602.tar.xz> | Creative Commons Attribution 3.0 (CC BY 3.0): <https://creativecommons.org/licenses/by/3.0/> |

**What was changed.** Nothing of the recording is here. Each of its
notes was measured, at nine of the strengths it was recorded at: the
frequency, the level and the fall of each partial on its two sides, and
the hammer's blow between the partials. Laws along the keyboard were
fitted to those measures, and what each string keeps to itself beside
them. The table is what those laws and those strings say for each of the
88 keys. The top of the file says what each line holds.

**How it is made.** By the workbench in `tools/piano-model`, from the
source of the detailed bank, which `crates/ambient/bank/detailed.txt`
names with its size and its checksum. `tools/piano-model/README.md` says
what each script does and what was heard of each sketch of this piano.
The last script, `table.py`, writes the table to
`target/ambient/piano-model/piano.txt`. This file is a copy of that one,
made by hand when a sketch is kept by ear: it is not built with the
crate, since building it needs a source of 1.3 GB.

## Credit required

The licence asks whoever ships something drawn from the recording to say
so: this piano is drawn from the Salamander Grand Piano by Alexander
Holm. The table says so at its top, and `NOTICE` at the root of the
repository says it for the crate.
