# Project Guidelines (`files-gpui`)

## Golden Rule: Translations (`src/i18n.rs` & `po/`)

**Before adding any translation to `lookup_fallback` in `src/i18n.rs`, ALWAYS search the `po/` directory (especially `po/pt_BR.po`) for an existing or similar `msgid`.**

- `build.rs` extracts translations from `po/*.po` into `lookup_po` at compile time and strips `_` mnemonic markers (which can appear **anywhere** inside a word, e.g. `C_ompress`, `Add to _Bookmarks`, `_Remove from Bookmarks`).
- Because of `_` mnemonics, a literal substring search can miss existing keys — search flexibly (e.g. removing `_` or matching partial words like `grep -in 'o_mpress\|compress' po/pt_BR.po`).
- Only add an entry to `lookup_fallback` in `src/i18n.rs` when you have verified it does not exist in `po/`.

## Code Formatting (`rustfmt`)

- Always run `cargo fmt` after finishing all Rust code changes, and verify with `cargo fmt --check` before concluding.
