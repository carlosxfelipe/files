use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

static ACTIVE_LOCALE: OnceLock<Option<String>> = OnceLock::new();

pub fn tr(msgid: &'static str) -> &'static str {
    let locale = ACTIVE_LOCALE.get_or_init(resolve_active_locale);
    if let Some(loc) = locale.as_deref()
        && let Some(found) = translate_for_locale(loc, msgid)
    {
        return found;
    }
    strip_mnemonic_static(msgid)
}

fn translate_for_locale(loc: &str, msgid: &str) -> Option<&'static str> {
    if let Some(found) = lookup_po(loc, msgid) {
        return Some(found);
    }
    if let Some((base, _)) = loc.split_once('_')
        && let Some(found) = lookup_po(base, msgid)
    {
        return Some(found);
    }
    None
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

fn strip_mnemonic_static(s: &'static str) -> &'static str {
    if !s.contains('_') {
        return s;
    }
    Box::leak(clean_mnemonic(s).into_boxed_str())
}

fn resolve_active_locale() -> Option<String> {
    let raw = detect_locale();
    let normalized = normalize_locale(&raw);
    if normalized.is_empty()
        || normalized.starts_with("en_US")
        || normalized == "en"
        || normalized == "C"
    {
        return None;
    }
    Some(normalized)
}

fn normalize_locale(raw: &str) -> String {
    let without_encoding = raw.split('.').next().unwrap_or(raw);
    let without_mod = without_encoding
        .split('@')
        .next()
        .unwrap_or(without_encoding);
    without_mod.trim().replace('-', "_")
}

fn detect_locale() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
            && val != "C"
            && val != "POSIX"
        {
            return val;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLocale"])
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
        if let Ok(out) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let cleaned = line
                    .trim()
                    .trim_matches(|c| c == '"' || c == ',' || c == '(' || c == ')');
                if !cleaned.is_empty() {
                    return cleaned.to_string();
                }
            }
        }
    }

    "en_US".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_po_lookup_works_for_pt_br() {
        assert_eq!(
            translate_for_locale("pt_BR", "Preferences"),
            Some("Preferências")
        );
        assert_eq!(translate_for_locale("pt_BR", "Home"), Some("Pasta pessoal"));
        assert_eq!(translate_for_locale("pt_BR", "Copy"), Some("Copiar"));
        assert_eq!(translate_for_locale("pt_BR", "Duplicate"), Some("Duplicar"));
        assert_eq!(translate_for_locale("pt_BR", "Pictures"), Some("Imagens"));
        assert_eq!(translate_for_locale("pt_BR", "Locations"), Some("Locais"));
    }

    #[test]
    fn translations_work_for_es_and_en_fallback() {
        assert_eq!(translate_for_locale("es_ES", "Duplicate"), Some("Duplicar"));
        assert_eq!(translate_for_locale("es_ES", "Pictures"), Some("Imágenes"));
        assert_eq!(
            translate_for_locale("es_ES", "Locations"),
            Some("Ubicaciones")
        );
        assert_eq!(translate_for_locale("es_ES", "Copy"), Some("Copiar"));
        assert_eq!(strip_mnemonic_static("_Duplicate"), "Duplicate");
    }

    #[test]
    fn mnemonic_stripping_preserves_double_underscore() {
        assert_eq!(clean_mnemonic("_New Folder"), "New Folder");
        assert_eq!(clean_mnemonic("Move to _Trash"), "Move to Trash");
        assert_eq!(clean_mnemonic("foo__bar"), "foo_bar");
    }
}
