# Instructions for agents

photogen plans multi-filament photo prints for toolchanger printers from a
physical model of layered filament. Read [docs/overview.md](docs/overview.md)
first, then [TODO.md](TODO.md) for the current state.

## Where things are

| Need | Read |
|---|---|
| What exists and how it fits together | [docs/overview.md](docs/overview.md) |
| What to work on, and why in that order | [docs/roadmap.md](docs/roadmap.md) |
| State of each area in one line | [TODO.md](TODO.md) |
| Plan, tasks and limits of one area | `docs/features/<area>.md` |
| What was measured, and when | [docs/findings.md](docs/findings.md) |

## Commands

Run all of these before calling work finished; `just check` runs them all
(the `justfile` at the root holds one command for each build and check):

```sh
cargo test --release
cargo clippy --all-targets -- -D warnings
cargo check -p photogen-core --target wasm32-unknown-unknown --no-default-features
cargo check -p photogen-models --target wasm32-unknown-unknown --no-default-features
cargo check -p photogen-td1s --target wasm32-unknown-unknown --no-default-features
cargo check -p photogen-app --target wasm32-unknown-unknown
```

Clippy must be clean, not just free of errors. The usual experiment:

```sh
cargo run --release -p photogen-cli -- simulate test-images/White-lipped_tree_frog_*.jpg \
  --filaments "charcoal black,cotton white,translucent yellow,translucent cyan" \
  --calibration calibration.json --out out/<name>
```

Python is run only through `uv` (`uv run tools/develop_raw.py ...`).

## Rules for code

- **The core does no I/O** and must keep building for the browser target.
  Reading and writing files belongs in `photogen-io`, which the front ends
  share, running image models and fetching their files in
  `photogen-models`, reading the TD1S filament meter in `photogen-td1s`
  (what it sends is parsed with no I/O and builds for the browser; its
  serial port is the default `serial` feature), and the command line in
  `photogen-cli`.
- **License boundary.** The project is MIT OR Apache-2.0. Do not copy code,
  tables or text from OrcaSlicer or its FullSpectrum fork (AGPL), Lumina
  Layers (GPL), AutoForge (non-commercial) or HueForge. Reading them for
  facts about a file format or an idea is fine; write the implementation
  fresh. Dependencies under MIT, Apache-2.0 or similar, MPL-2.0 and the LGPL
  are accepted. An LGPL one goes behind an optional feature of a front end,
  never in the core, so the core stays reusable under its own license; a
  build that includes MPL or LGPL code names it in its notices. Adding a
  dependency under any other license is the user's decision.
- **HueForge's files are read-only.** Measurements go in `calibration.json`.
- **New behavior comes with a test**, and a claim in a doc or a message
  comes with the run that showed it.
- **Generated files go in `out/`**, which git ignores. Scratch scripts do
  not go in the repository.
- **Commit finished work**, once the checks pass and the docs agree with
  it. Do not push unless the user asks.
- Comments say what the code is for, in terms of the print or the image, not
  how the change was made.

## Rules for documentation

The docs are the project's memory between sessions. A change is not finished
until they agree with it.

1. **Same change, same doc.** When you add, finish, change or drop something
   in an area, update `docs/features/<area>.md` in the same piece of work:
   its status line, "How it works", "Known limits" and task list.
2. **Tasks are checkboxes.** Each task in a feature doc is one line starting
   `- [ ]` or `- [x]`, written as an outcome. Tick it only when it is done
   and checked. Split a task rather than half-ticking it. Add tasks as they
   are discovered; delete one only with a note in "Known limits" or the
   roadmap saying why it was dropped.
3. **Keep `TODO.md` in step.** After any change to a task list, update that
   area's count, the overall count and the date. Recount rather than adjust
   by hand:

   ```sh
   for f in docs/features/*.md; do
     echo "$(basename $f .md) $(grep -c '^- \[x\]' $f)/$(grep -c '^- \[[ x]\]' $f)"
   done
   ```

   Update an area's headline measure when the number it quotes changes.
   Keep each row to one sentence; detail belongs in the plan it links to.
   Keep "Now", "Next" and "Waiting on the user" current.
4. **Numbers come from `docs/findings.md`.** Record every measured result
   there, dated, with the image, filaments and settings that produced it.
   Feature docs quote findings; they do not hold numbers found nowhere else.
   When a result is superseded, add a new entry and update the quotes. Never
   leave two documents disagreeing.
5. **Say what kind of number it is.** A prediction from the model, a
   measurement from a photo and a guess are different things, and so are
   library values and measured optics. Label them.
6. **Record decisions.** A choice the user makes goes in the "Decisions"
   table of `docs/roadmap.md` with its date. A choice that is theirs and
   still open goes under "Open" there and under "Waiting on the user" in
   `TODO.md`. Record the user's judgments of output (what looks right or
   wrong) in findings: they are data.
7. **A new area gets a plan.** Copy the shape below into
   `docs/features/<area>.md` and add a row to `TODO.md`.
8. **Describe the present.** Docs say what the code does now. History and
   abandoned approaches go in findings, in a sentence.

### Shape of a feature doc

```markdown
# <Area>

<One or two sentences: what this is for.>

**Status:** <one line>
**Code:** <modules and commands>

## How it works
## Results            (quoting docs/findings.md)
## Known limits
## Tasks              (- [x] / - [ ] lines, outcomes)
## Open questions
```

Planned areas with no code may replace "How it works" and "Results" with
"Idea" and "Dependencies".

### Before you finish

- Tests, clippy and the browser-target check pass.
- The feature doc matches the code.
- `TODO.md` counts, measures and date are current.
- New results are in findings.
- Anything the user must decide is listed where they will see it.
