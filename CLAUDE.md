# Crumpet Games

A games library and store. Rust, Slint interface; written the way Crumpet Market is (see
its CONTRIBUTING.md): comments say why, in plain words, and call whoever uses it "the
person".

## Check before saying something is done

```sh
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
python3 scripts/i18n.py --check
python3 scripts/pins.py   # which Fetch and Kit it is built on; --release before one
```

Then look at it: `cargo run -p crumpet-games -- --demo --page library --size 1280x820
--screenshot out.png` (under `xvfb-run -a`, with `SLINT_BACKEND=winit-software`, where
there is no display).

## How things are done here

- Crumpet Fetch decides, this shows. What Crumpet Market would show the same way goes
  into Crumpet Kit. A change in either reaches this repository through a new tag.
- **No picture is cropped.** Store art is shown whole, in the shape its store gave it;
  only corners are rounded.
- **Every text is in twelve languages**: new text needs `python3 scripts/i18n.py` and a
  translation in each `crates/app/i18n/<lang>.json`. Keep `#[cfg(test)] mod tests;` at the
  bottom of a file: the script stops reading there.
- The settings folder, library, sign-ins and family mode are shared with Crumpet Market,
  which may be open at the same time: write them only through Crumpet Fetch
  (`save_beside`). What the person switched off about GOG in Market stays off here.
- The made-up games in `src/demo.rs` are invented; no real game's name or art goes there.
- **Words are checked for legal trouble.** Nothing presents a source as a way to get paid
  things free or to get round a shop, and no pirated names are used as examples.
- Keep the README's "How ready is it" table honest.

## Review before asking for a merge

- A change to code is read by a Claude that did not write it before the maintainer is asked
  to merge: `/code-review high`, which follows `REVIEW.md` as it is on `main`. Where that file
  asks for two reviewers, start one for security and one for the tests, with the file as
  their list, and then a third that tries to prove their findings wrong. Words, pictures and
  translations alone need none.
- Mend what is Important, and have the mend read again: mends have faults of their own.
- **A new test must be seen to fail.** Run it once with the fault put back, and say so.
- The pull request says what the review found and what was left, except a security problem,
  which goes to the maintainer in private. It also lists what you decided without asking:
  what, why, and how to undo it.
- A fault that got past the review sharpens a line of `REVIEW.md`, or adds one.

## What needs the maintainer's word

Pushing, merging, tagging and releasing.
