use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn collect_tr_keys(src_dir: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut files = Vec::new();
    collect_rs_files(src_dir, &mut files);

    for path in files {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let bytes = content.as_bytes();
        let mut i = 0;
        while i + 3 < bytes.len() {
            if &bytes[i..i + 3] == b"tr("
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
            {
                let mut j = i + 3;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= bytes.len() || bytes[j] != b'"' {
                    i += 3;
                    continue;
                }
                j += 1;
                let mut raw = String::new();
                while j < bytes.len() {
                    let b = bytes[j];
                    if b == b'\\' && j + 1 < bytes.len() {
                        match bytes[j + 1] {
                            b'n' => raw.push('\n'),
                            b'r' => raw.push('\r'),
                            b't' => raw.push('\t'),
                            b'\\' => raw.push('\\'),
                            b'"' => raw.push('"'),
                            other => {
                                raw.push('\\');
                                raw.push(other as char);
                            }
                        }
                        j += 2;
                    } else if b == b'"' {
                        break;
                    } else {
                        let ch = content[j..].chars().next().unwrap_or('\0');
                        raw.push(ch);
                        j += ch.len_utf8();
                    }
                }
                if !raw.is_empty() {
                    keys.insert(raw);
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }

    keys
}

fn unescape_po_quoted(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('"') || !trimmed.ends_with('"') || trimmed.len() < 2 {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn clean_mnemonic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_po_for_keys(path: &Path, keys: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut has_plain: BTreeSet<String> = BTreeSet::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Field {
        None,
        Ctx,
        Id,
        Str,
    }

    let mut field = Field::None;
    let mut cur_ctx = String::new();
    let mut cur_id = String::new();
    let mut cur_str = String::new();
    let mut is_fuzzy = false;

    let insert_pref = |key: String,
                       val: String,
                       is_plain: bool,
                       map: &mut BTreeMap<String, String>,
                       has_plain: &mut BTreeSet<String>| {
        if is_plain {
            has_plain.insert(key.clone());
            map.insert(key, val);
        } else if !has_plain.contains(&key) {
            map.entry(key).or_insert(val);
        }
    };

    let flush = |ctx: &mut String,
                 id: &mut String,
                 val: &mut String,
                 fuzzy: &mut bool,
                 map: &mut BTreeMap<String, String>,
                 has_plain: &mut BTreeSet<String>| {
        if !*fuzzy && !id.is_empty() && !val.is_empty() {
            let is_plain = ctx.is_empty();
            let cleaned_val = clean_mnemonic(val);
            if keys.contains(id.as_str()) {
                insert_pref(id.clone(), cleaned_val.clone(), is_plain, map, has_plain);
            }
            let cleaned_id = clean_mnemonic(id);
            if keys.contains(cleaned_id.as_str()) {
                insert_pref(cleaned_id, cleaned_val, is_plain, map, has_plain);
            }
        }
        ctx.clear();
        id.clear();
        val.clear();
        *fuzzy = false;
    };

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(
                &mut cur_ctx,
                &mut cur_id,
                &mut cur_str,
                &mut is_fuzzy,
                &mut map,
                &mut has_plain,
            );
            field = Field::None;
            continue;
        }
        if trimmed.starts_with('#') {
            if trimmed.contains("fuzzy") {
                is_fuzzy = true;
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("msgctxt ") {
            flush(
                &mut cur_ctx,
                &mut cur_id,
                &mut cur_str,
                &mut is_fuzzy,
                &mut map,
                &mut has_plain,
            );
            field = Field::Ctx;
            if let Some(s) = unescape_po_quoted(rest) {
                cur_ctx.push_str(&s);
            }
        } else if let Some(rest) = trimmed.strip_prefix("msgid ") {
            if field != Field::Ctx {
                flush(
                    &mut cur_ctx,
                    &mut cur_id,
                    &mut cur_str,
                    &mut is_fuzzy,
                    &mut map,
                    &mut has_plain,
                );
            }
            field = Field::Id;
            if let Some(s) = unescape_po_quoted(rest) {
                cur_id.push_str(&s);
            }
        } else if let Some(rest) = trimmed.strip_prefix("msgstr ") {
            field = Field::Str;
            if let Some(s) = unescape_po_quoted(rest) {
                cur_str.push_str(&s);
            }
        } else if trimmed.starts_with("msgstr[") {
            field = Field::None;
        } else if trimmed.starts_with('"') {
            if let Some(s) = unescape_po_quoted(trimmed) {
                match field {
                    Field::Ctx => cur_ctx.push_str(&s),
                    Field::Id => cur_id.push_str(&s),
                    Field::Str => cur_str.push_str(&s),
                    Field::None => {}
                }
            }
        }
    }
    flush(
        &mut cur_ctx,
        &mut cur_id,
        &mut cur_str,
        &mut is_fuzzy,
        &mut map,
        &mut has_plain,
    );
    map
}

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=po");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src_dir = manifest_dir.join("src");
    let po_dir = manifest_dir.join("po");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    let keys = collect_tr_keys(&src_dir);
    let mut locales: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();

    if let Ok(entries) = fs::read_dir(&po_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "po") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let parsed = parse_po_for_keys(&path, &keys);
                    if !parsed.is_empty() {
                        locales.insert(stem.to_string(), parsed);
                    }
                }
            }
        }
    }

    let mut out = String::from(
        "pub fn lookup_po(locale: &str, msgid: &str) -> Option<&'static str> {\n    match locale {\n",
    );
    for (lang, map) in &locales {
        out.push_str(&format!("        {:?} => match msgid {{\n", lang));
        for (k, v) in map {
            out.push_str(&format!("            {:?} => Some({:?}),\n", k, v));
        }
        out.push_str("            _ => None,\n        },\n");
    }
    out.push_str("        _ => None,\n    }\n}\n");

    fs::write(out_dir.join("i18n_generated.rs"), out).unwrap();
}
