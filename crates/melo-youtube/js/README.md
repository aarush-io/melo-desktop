# The stream-address solver

`solver.core.min.js` and `solver.lib.min.js` are the JavaScript solver from
[yt-dlp's ejs](https://github.com/yt-dlp/ejs), version 0.9.0, copied unchanged from the
`yt-dlp-ejs` 0.9.0 package on PyPI (wheel SHA-256
`26645e3c6ef8cf9fe1ecd99fbbc56c4e2571ee00d0e405bf042b8ceeed55659b`).

Given YouTube's player script, the solver finds the two functions the player uses to undo a
stream address's scrambled signature and its `n` number, and runs them. Melo runs it in an
embedded QuickJS engine (see `src/cipher.rs`); nothing is fetched from anywhere but YouTube.

Licences: the solver is released into the public domain (Unlicense, `LICENSE-yt-dlp-ejs`).
`solver.lib.min.js` bundles meriyah (ISC) and astring (MIT), whose licence texts are at the
top of that file.

## Updating

When YouTube changes its player so the solver can no longer find the functions, the live
check fails at its "locked songs" step. Take the two files from the newest `yt-dlp-ejs`
wheel on PyPI (`yt_dlp_ejs/yt/solver/core.min.js` and `lib.min.js`), check the wheel's hash
against PyPI, replace these files, and update the version and hash above.
