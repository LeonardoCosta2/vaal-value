# Release speed

Pipeline (`.github/workflows/release.yml`):

- Push to `main` runs test + Windows build in parallel and saves the cargo
  cache on the default branch. Tag runs restore that cache, because GitHub
  caches created on a tag are not visible to the next tag.
- Tests run on Linux (`vaal-core` holds every unit test) in parallel with the
  Windows build. The release job publishes only if both pass.
- Inno Setup is preinstalled on `windows-latest`; the workflow locates ISCC
  and only falls back to Chocolatey if it is missing.
- Release profile trades a little binary size for link speed: opt-level 2,
  no LTO, 16 codegen units, stripped. Panic stays unwind because search
  threads recover with `catch_unwind`.

Expected time: first run after this change warms the cache (full compile,
similar to before). Later tags with a warm cache and only app code changed
should land in roughly 3 to 6 minutes, mostly checkout, cache restore,
recompiling the changed crates, installer and upload. A Cargo.lock change
invalidates dependency artifacts and costs one slower run.

Optional later: a self-hosted runner on Leonardo's PC would keep `target/`
warm permanently and cut this to about 1 to 2 minutes, at the cost of the PC
needing to be on and running the runner service. Not required.
