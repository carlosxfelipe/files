use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use crate::config::home_dir_ref;
use crate::fs_model::{FileEntry, is_entry_hidden};

const SEARCH_RESULT_LIMIT: usize = 200;
#[cfg(target_os = "macos")]
const SHALLOW_BFS_MAX_DEPTH: usize = 3;
#[cfg(not(target_os = "macos"))]
const SHALLOW_BFS_MAX_DEPTH: usize = 4;
#[cfg(target_os = "macos")]
const SHALLOW_BFS_MAX_DIRS: Option<usize> = Some(300);
#[cfg(not(target_os = "macos"))]
const SHALLOW_BFS_MAX_DIRS: Option<usize> = None;
const INITIAL_SEARCH_BATCH_SIZE: usize = 32;
const INITIAL_SEARCH_BATCH_INTERVAL: Duration = Duration::from_millis(30);
const FOLLOWUP_SEARCH_BATCH_SIZE: usize = 128;
const FOLLOWUP_SEARCH_BATCH_INTERVAL: Duration = Duration::from_millis(200);
#[cfg(target_os = "macos")]
const SPOTLIGHT_HIDDEN_FALLBACK_MAX_DIRS: usize = 2_000;
#[cfg(target_os = "macos")]
const SPOTLIGHT_INDEXED_FALLBACK_MAX_DIRS: usize = 1_000;

fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

/// Folds `s` into `out` as lowercase without diacritics, handling both NFC and NFD names.
pub fn fold_for_search_into(s: &str, out: &mut String) {
    out.clear();
    out.reserve(s.len());
    if s.is_ascii() {
        out.push_str(s);
        out.make_ascii_lowercase();
        return;
    }
    for c in s.chars().flat_map(char::to_lowercase) {
        if is_combining_mark(c) {
            continue;
        }
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' | 'ȧ' | 'ạ'
            | 'ả' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => {
                out.push('a')
            }
            'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => out.push('c'),
            'ď' | 'đ' | 'ð' => out.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ẹ' | 'ẻ' | 'ẽ'
            | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'ǧ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' | 'ỉ' | 'ị' => {
                out.push('i')
            }
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ł' | 'ľ' | 'ĺ' | 'ļ' | 'ŀ' => out.push('l'),
            'ñ' | 'ń' | 'ň' | 'ņ' | 'ǹ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ȍ' | 'ȏ' | 'ọ'
            | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => {
                out.push('o')
            }
            'ŕ' | 'ř' | 'ŗ' | 'ȑ' | 'ȓ' => out.push('r'),
            'ś' | 'š' | 'ş' | 'ŝ' | 'ș' => out.push('s'),
            'ť' | 'ţ' | 'ț' | 'ŧ' => out.push('t'),
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ȕ' | 'ȗ'
            | 'ụ' | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => out.push('u'),
            'ŵ' => out.push('w'),
            'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            other => out.push(other),
        }
    }
}

/// Normalizes text for searching: lowercase and without diacritics (NFC and NFD).
pub fn fold_for_search(s: &str) -> String {
    let mut out = String::new();
    fold_for_search_into(s, &mut out);
    out
}

/// A parsed search query: whitespace-separated terms that must all appear in
/// the file name, in any order, ignoring case and accents.
#[derive(Debug, Clone)]
pub struct SearchQuery {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    raw_terms: Vec<String>,
    folded_terms: Vec<String>,
}

impl SearchQuery {
    pub fn parse(query: &str) -> Option<Self> {
        let mut raw_terms = Vec::new();
        let mut folded_terms = Vec::new();
        for token in query.split_whitespace() {
            let folded = fold_for_search(token);
            if !folded.is_empty() {
                raw_terms.push(token.to_string());
                folded_terms.push(folded);
            }
        }
        if folded_terms.is_empty() {
            return None;
        }
        Some(Self {
            raw_terms,
            folded_terms,
        })
    }

    pub fn matches_with_buf(&self, name: &str, buf: &mut String) -> bool {
        fold_for_search_into(name, buf);
        self.folded_terms.iter().all(|t| buf.contains(t.as_str()))
    }

    #[allow(dead_code)]
    pub fn matches(&self, name: &str) -> bool {
        let mut buf = String::new();
        self.matches_with_buf(name, &mut buf)
    }
}

struct SearchBatchEmitter<'a> {
    batch: Vec<FileEntry>,
    last_flush: Instant,
    total_found: usize,
    has_emitted: bool,
    on_batch: &'a mut dyn FnMut(Vec<FileEntry>),
}

impl<'a> SearchBatchEmitter<'a> {
    fn new(on_batch: &'a mut dyn FnMut(Vec<FileEntry>)) -> Self {
        Self {
            batch: Vec::with_capacity(INITIAL_SEARCH_BATCH_SIZE),
            last_flush: Instant::now(),
            total_found: 0,
            has_emitted: false,
            on_batch,
        }
    }

    fn is_full(&self) -> bool {
        self.total_found >= SEARCH_RESULT_LIMIT
    }

    fn push(&mut self, entry: FileEntry) {
        self.batch.push(entry);
        self.total_found += 1;
        let (max_len, max_wait) = if self.has_emitted {
            (FOLLOWUP_SEARCH_BATCH_SIZE, FOLLOWUP_SEARCH_BATCH_INTERVAL)
        } else {
            (INITIAL_SEARCH_BATCH_SIZE, INITIAL_SEARCH_BATCH_INTERVAL)
        };
        if self.batch.len() >= max_len || self.last_flush.elapsed() >= max_wait {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.batch.is_empty() {
            (self.on_batch)(std::mem::take(&mut self.batch));
            self.last_flush = Instant::now();
            self.has_emitted = true;
        }
    }
}

#[cfg(target_os = "macos")]
fn excluded_macos_library_dir(root: &Path, show_hidden: bool) -> Option<PathBuf> {
    if show_hidden {
        return None;
    }
    let lib = home_dir_ref().join("Library");
    (!root.starts_with(&lib)).then_some(lib)
}

#[cfg(not(target_os = "macos"))]
fn excluded_macos_library_dir(_root: &Path, _show_hidden: bool) -> Option<PathBuf> {
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum SeenKey {
    #[cfg(unix)]
    Inode(u64, u64),
    Path(PathBuf),
}

fn seen_key_for_path(path: &Path) -> SeenKey {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(meta) = fs::symlink_metadata(path) {
            return SeenKey::Inode(meta.dev(), meta.ino());
        }
    }
    SeenKey::Path(path.to_path_buf())
}

fn emit_unique_match(
    path: &Path,
    starred: &HashSet<PathBuf>,
    seen: &mut HashSet<SeenKey>,
    emitter: &mut SearchBatchEmitter<'_>,
) {
    if seen.insert(seen_key_for_path(path))
        && let Some(fe) = FileEntry::from_path(path, starred)
    {
        emitter.push(fe);
    }
}

struct BfsWalkOptions {
    max_depth: Option<usize>,
    max_dirs: Option<usize>,
    push_subdirs: bool,
    capture_sample: bool,
}

#[allow(clippy::too_many_arguments)]
fn bfs_walk_search(
    root: &Path,
    queue: &mut VecDeque<(PathBuf, usize)>,
    query: &SearchQuery,
    show_hidden: bool,
    starred: &HashSet<PathBuf>,
    cancel: &Arc<AtomicBool>,
    seen: &mut HashSet<SeenKey>,
    emitter: &mut SearchBatchEmitter<'_>,
    opts: BfsWalkOptions,
) -> Option<(PathBuf, String)> {
    let mut fold_buf = String::new();
    let mut dirs_visited = 0usize;
    let mut sample: Option<(PathBuf, String)> = None;
    let skip_library = excluded_macos_library_dir(root, show_hidden);

    while let Some(&(_, depth)) = queue.front() {
        if cancel.load(AtomicOrdering::Relaxed) || emitter.is_full() {
            break;
        }
        if opts.max_depth.is_some_and(|max| depth >= max) {
            break;
        }
        if opts.max_dirs.is_some_and(|max| dirs_visited >= max) {
            break;
        }
        let Some((dir, depth)) = queue.pop_front() else {
            break;
        };
        dirs_visited += 1;

        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };

        for item in rd.flatten() {
            if cancel.load(AtomicOrdering::Relaxed) || emitter.is_full() {
                break;
            }
            let name_os = item.file_name();
            let name = name_os.to_string_lossy();
            let path = item.path();
            if skip_library.as_ref().is_some_and(|lib| path == *lib) {
                continue;
            }
            let hidden = is_entry_hidden(&path, &name);
            if !show_hidden && hidden {
                continue;
            }

            if sample.is_none()
                && opts.capture_sample
                && !hidden
                && let Some(name_str) = name_os.to_str()
                && !name_str
                    .chars()
                    .any(|c| matches!(c, '\'' | '"' | '\\' | '*' | '?' | '\0' | '\n' | '\r'))
            {
                sample = Some((dir.clone(), name_str.to_string()));
            }

            if query.matches_with_buf(&name, &mut fold_buf) {
                emit_unique_match(&path, starred, seen, emitter);
            }

            if opts.push_subdirs && item.file_type().is_ok_and(|ft| ft.is_dir()) {
                queue.push_back((path, depth + 1));
            }
        }
    }

    emitter.flush();
    sample
}

/// Builds a Spotlight query matching file names that contain every term,
/// case- and diacritic-insensitively (`cd` modifiers).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn spotlight_name_query(terms: &[String]) -> String {
    terms
        .iter()
        .map(|t| {
            let mut escaped = String::with_capacity(t.len());
            for c in t.chars() {
                if matches!(c, '\0' | '\n' | '\r') {
                    continue;
                }
                if matches!(c, '\\' | '\'' | '"' | '*') {
                    escaped.push('\\');
                }
                escaped.push(c);
            }
            format!("kMDItemFSName == '*{escaped}*'cd")
        })
        .collect::<Vec<_>>()
        .join(" && ")
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpotlightOutcome {
    Completed { matched_any: bool },
    FailedOrCancelled,
    Unindexed,
}

#[cfg(target_os = "macos")]
struct ChildGuard(Option<std::process::Child>);

#[cfg(target_os = "macos")]
impl ChildGuard {
    fn take(&mut self) -> Option<std::process::Child> {
        self.0.take()
    }
}

#[cfg(target_os = "macos")]
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(target_os = "macos")]
fn is_unindexed_macos_path(path: &Path) -> bool {
    path == Path::new("/tmp")
        || path.starts_with("/private/tmp")
        || path.starts_with("/private/var/folders")
}

#[cfg(target_os = "macos")]
fn read_pipe_cancellable(
    child: &mut std::process::Child,
    cancel: &Arc<AtomicBool>,
    mut on_chunk: impl FnMut(&[u8]) -> bool,
) -> bool {
    use std::io::Read;
    use std::os::fd::AsRawFd;

    let Some(mut stdout) = child.stdout.take() else {
        return false;
    };
    let fd = stdout.as_raw_fd();
    let mut chunk = [0u8; 8192];

    loop {
        if cancel.load(AtomicOrdering::Relaxed) {
            return false;
        }
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, 30) };
        if rc < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return false;
        }
        if rc == 0 {
            continue;
        }
        match stdout.read(&mut chunk) {
            Ok(0) => return true,
            Ok(n) => {
                if !on_chunk(&chunk[..n]) {
                    return true;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
}

#[cfg(target_os = "macos")]
fn is_spotlight_indexed(sample: Option<&(PathBuf, String)>, cancel: &Arc<AtomicBool>) -> bool {
    use std::process::{Command, Stdio};

    if cancel.load(AtomicOrdering::Relaxed) {
        return false;
    }
    let Some((parent, name)) = sample else {
        return false;
    };
    let canonical_parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    if is_unindexed_macos_path(&canonical_parent) {
        return false;
    }
    let Ok(child) = Command::new("/usr/bin/mdfind")
        .arg("-count")
        .arg("-onlyin")
        .arg(&canonical_parent)
        .arg(format!("kMDItemFSName == '{name}'"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };

    let mut guard = ChildGuard(Some(child));
    let mut out = Vec::new();
    let ok = {
        let Some(child_ref) = guard.0.as_mut() else {
            return false;
        };
        read_pipe_cancellable(child_ref, cancel, |bytes| {
            out.extend_from_slice(bytes);
            out.len() < 128
        })
    };
    if !ok {
        return false;
    }
    let Some(mut child) = guard.take() else {
        return false;
    };
    let Ok(status) = child.wait() else {
        return false;
    };
    if !status.success() {
        return false;
    }
    String::from_utf8_lossy(&out)
        .trim()
        .parse::<u64>()
        .is_ok_and(|n| n > 0)
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
fn process_spotlight_slice(
    slice: &[u8],
    root: &Path,
    canonical_root: &Path,
    same_root: bool,
    skip_library: Option<&Path>,
    query: &SearchQuery,
    show_hidden: bool,
    starred: &HashSet<PathBuf>,
    seen: &mut HashSet<SeenKey>,
    emitter: &mut SearchBatchEmitter<'_>,
    fold_buf: &mut String,
    matched_any: &mut bool,
) {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    if slice.is_empty() {
        return;
    }
    let raw_path = Path::new(OsStr::from_bytes(slice));
    let Ok(rel) = raw_path.strip_prefix(canonical_root) else {
        return;
    };
    if rel.as_os_str().is_empty() {
        return;
    }
    if !show_hidden
        && rel
            .components()
            .any(|c| c.as_os_str().to_str().is_some_and(|s| s.starts_with('.')))
    {
        return;
    }
    let display_path = if same_root {
        raw_path.to_path_buf()
    } else {
        root.join(rel)
    };
    if skip_library.is_some_and(|lib| display_path.starts_with(lib) || raw_path.starts_with(lib)) {
        return;
    }
    let Some(name) = display_path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if !show_hidden && is_entry_hidden(&display_path, name) {
        return;
    }
    if !query.matches_with_buf(name, fold_buf) {
        return;
    }
    *matched_any = true;
    emit_unique_match(&display_path, starred, seen, emitter);
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
fn spotlight_search_streaming(
    root: &Path,
    canonical_root: &Path,
    query: &SearchQuery,
    show_hidden: bool,
    starred: &HashSet<PathBuf>,
    cancel: &Arc<AtomicBool>,
    seen: &mut HashSet<SeenKey>,
    emitter: &mut SearchBatchEmitter<'_>,
) -> SpotlightOutcome {
    use std::process::{Command, Stdio};

    if is_unindexed_macos_path(canonical_root) {
        return SpotlightOutcome::Unindexed;
    }

    let Ok(child) = Command::new("/usr/bin/mdfind")
        .arg("-0")
        .arg("-onlyin")
        .arg(canonical_root)
        .arg(spotlight_name_query(&query.raw_terms))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return SpotlightOutcome::FailedOrCancelled;
    };

    let mut guard = ChildGuard(Some(child));
    let mut buf = Vec::new();
    let mut fold_buf = String::new();
    let mut matched_any = false;
    let same_root = canonical_root == root;
    let skip_library = excluded_macos_library_dir(root, show_hidden);

    let read_ok = {
        let Some(child_ref) = guard.0.as_mut() else {
            return SpotlightOutcome::FailedOrCancelled;
        };
        read_pipe_cancellable(child_ref, cancel, |chunk| {
            buf.extend_from_slice(chunk);
            let mut start = 0usize;
            while let Some(rel_pos) = buf[start..].iter().position(|&b| b == 0) {
                let end = start + rel_pos;
                process_spotlight_slice(
                    &buf[start..end],
                    root,
                    canonical_root,
                    same_root,
                    skip_library.as_deref(),
                    query,
                    show_hidden,
                    starred,
                    seen,
                    emitter,
                    &mut fold_buf,
                    &mut matched_any,
                );
                start = end + 1;
                if cancel.load(AtomicOrdering::Relaxed) || emitter.is_full() {
                    break;
                }
            }
            if start > 0 {
                buf.drain(..start);
            }
            !cancel.load(AtomicOrdering::Relaxed) && !emitter.is_full()
        })
    };

    if !read_ok || cancel.load(AtomicOrdering::Relaxed) {
        emitter.flush();
        return SpotlightOutcome::FailedOrCancelled;
    }

    if emitter.is_full() {
        // Drop `guard` to kill mdfind early instead of draining the remaining index output.
        drop(guard);
        emitter.flush();
        return SpotlightOutcome::Completed { matched_any };
    }

    if !buf.is_empty() {
        process_spotlight_slice(
            &buf,
            root,
            canonical_root,
            same_root,
            skip_library.as_deref(),
            query,
            show_hidden,
            starred,
            seen,
            emitter,
            &mut fold_buf,
            &mut matched_any,
        );
    }

    let Some(mut child) = guard.take() else {
        emitter.flush();
        return SpotlightOutcome::FailedOrCancelled;
    };
    let Ok(status) = child.wait() else {
        emitter.flush();
        return SpotlightOutcome::FailedOrCancelled;
    };
    emitter.flush();

    if status.success() {
        SpotlightOutcome::Completed { matched_any }
    } else {
        SpotlightOutcome::FailedOrCancelled
    }
}

pub fn search_entries_streaming(
    root: &Path,
    query: &str,
    recursive: bool,
    show_hidden: bool,
    starred: &HashSet<PathBuf>,
    cancel: &Arc<AtomicBool>,
    mut on_batch: impl FnMut(Vec<FileEntry>),
) {
    let Some(query) = SearchQuery::parse(query) else {
        return;
    };

    let mut queue = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0usize));
    let mut seen = HashSet::new();
    let mut emitter = SearchBatchEmitter::new(&mut on_batch);

    if !recursive {
        bfs_walk_search(
            root,
            &mut queue,
            &query,
            show_hidden,
            starred,
            cancel,
            &mut seen,
            &mut emitter,
            BfsWalkOptions {
                max_depth: Some(1),
                max_dirs: None,
                push_subdirs: false,
                capture_sample: false,
            },
        );
        return;
    }

    // Phase 1: fast bounded shallow BFS so nearby matches and hidden files
    // appear immediately without crawling ~/Library or build trees before Spotlight.
    let sample = bfs_walk_search(
        root,
        &mut queue,
        &query,
        show_hidden,
        starred,
        cancel,
        &mut seen,
        &mut emitter,
        BfsWalkOptions {
            max_depth: Some(SHALLOW_BFS_MAX_DEPTH),
            max_dirs: SHALLOW_BFS_MAX_DIRS,
            push_subdirs: true,
            capture_sample: cfg!(target_os = "macos"),
        },
    );

    if cancel.load(AtomicOrdering::Relaxed) || emitter.is_full() || queue.is_empty() {
        return;
    }

    // Phase 2 (macOS): stream cancellable Spotlight matches for deep indexed trees.
    #[cfg(target_os = "macos")]
    let deep_max_dirs: Option<Option<usize>> = {
        let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        match spotlight_search_streaming(
            root,
            &canonical_root,
            &query,
            show_hidden,
            starred,
            cancel,
            &mut seen,
            &mut emitter,
        ) {
            SpotlightOutcome::FailedOrCancelled | SpotlightOutcome::Unindexed => Some(None),
            SpotlightOutcome::Completed { matched_any } => {
                if matched_any {
                    if show_hidden {
                        Some(Some(SPOTLIGHT_HIDDEN_FALLBACK_MAX_DIRS))
                    } else {
                        None
                    }
                } else if !is_spotlight_indexed(sample.as_ref(), cancel) {
                    Some(None)
                } else if show_hidden {
                    Some(Some(SPOTLIGHT_HIDDEN_FALLBACK_MAX_DIRS))
                } else {
                    Some(Some(SPOTLIGHT_INDEXED_FALLBACK_MAX_DIRS))
                }
            }
        }
    };

    #[cfg(not(target_os = "macos"))]
    let deep_max_dirs: Option<Option<usize>> = {
        let _ = sample;
        Some(None)
    };

    // Phase 3: resume BFS from the remaining frontier when needed (Linux,
    // unindexed macOS volumes, hidden files, or ligature edge cases).
    if let Some(max_dirs) = deep_max_dirs
        && !cancel.load(AtomicOrdering::Relaxed)
        && !emitter.is_full()
    {
        bfs_walk_search(
            root,
            &mut queue,
            &query,
            show_hidden,
            starred,
            cancel,
            &mut seen,
            &mut emitter,
            BfsWalkOptions {
                max_depth: None,
                max_dirs,
                push_subdirs: true,
                capture_sample: false,
            },
        );
    }
}

#[allow(dead_code)]
pub fn search_entries(
    root: &Path,
    query: &str,
    recursive: bool,
    show_hidden: bool,
    starred: &HashSet<PathBuf>,
    cancel: &Arc<AtomicBool>,
) -> Vec<FileEntry> {
    let mut results = Vec::new();
    search_entries_streaming(
        root,
        query,
        recursive,
        show_hidden,
        starred,
        cancel,
        |batch| {
            results.extend(batch);
        },
    );
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_for_search_ignores_case_and_accents() {
        assert_eq!(fold_for_search("AÇÃO"), "acao");
        assert_eq!(fold_for_search("Relatório Café"), "relatorio cafe");
        assert_eq!(fold_for_search("ASCII_Name-123"), "ascii_name-123");
        // Decomposed (NFD) names, as stored by HFS+ and some tools.
        assert_eq!(fold_for_search("Cafe\u{301}"), "cafe");
        assert_eq!(
            fold_for_search("Straße Œuvre Æther"),
            "strasse oeuvre aether"
        );
        assert_eq!(fold_for_search("ĥĵķŵŷ ơư"), "hjkwy ou");
    }

    #[test]
    fn search_query_matches_all_tokens_in_any_order() {
        let q = SearchQuery::parse("contrato 2024").unwrap();
        assert!(q.matches("2024_Contrato_assinado.pdf"));
        assert!(!q.matches("contrato_2023.pdf"));

        let q = SearchQuery::parse("  ação ").unwrap();
        assert!(q.matches("PLANO DE AÇÃO.docx"));
        assert!(q.matches("plano-de-acao.txt"));

        assert!(SearchQuery::parse("   ").is_none());
        assert!(SearchQuery::parse("\u{0301}").is_none());
    }

    #[test]
    fn search_entries_finds_accented_and_hidden_names_with_plain_query() {
        let root =
            std::env::temp_dir().join(format!("files-search-accents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/Relatório Anual.pdf"), b"x").unwrap();
        fs::write(root.join("a/outro.txt"), b"x").unwrap();
        fs::write(root.join("a/.relatorio-oculto"), b"x").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let starred = HashSet::new();
        let names = |show_hidden| {
            let mut v: Vec<String> =
                search_entries(&root, "relatorio", true, show_hidden, &starred, &cancel)
                    .into_iter()
                    .map(|e| e.name)
                    .collect();
            v.sort();
            v
        };
        assert_eq!(names(false), vec!["Relatório Anual.pdf".to_string()]);
        assert_eq!(
            names(true),
            vec![
                ".relatorio-oculto".to_string(),
                "Relatório Anual.pdf".to_string()
            ]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn search_entries_finds_deep_files_beyond_depth_6() {
        let root = std::env::temp_dir().join(format!("files-search-deep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let deep = root.join("d1/d2/d3/d4/d5/d6/d7/d8");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("2024_Contrato_Profundo.pdf"), b"x").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let starred = HashSet::new();
        let res = search_entries(&root, "contrato 2024", true, false, &starred, &cancel);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].name, "2024_Contrato_Profundo.pdf");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn search_entries_non_recursive_stops_at_depth_1() {
        let root = std::env::temp_dir().join(format!("files-search-nonrec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("top_contrato.pdf"), b"x").unwrap();
        fs::write(root.join("sub/nested_contrato.pdf"), b"x").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let starred = HashSet::new();
        let res = search_entries(&root, "contrato", false, false, &starred, &cancel);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].name, "top_contrato.pdf");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bfs_walk_prefers_shallower_matches_and_streams_batches() {
        let root = std::env::temp_dir().join(format!("files-search-bfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let deep = root.join("a/b/c/d/e/f");
        fs::create_dir_all(&deep).unwrap();
        for i in 0..40 {
            fs::write(deep.join(format!("item_{i:02}.txt")), b"x").unwrap();
        }
        fs::write(root.join("item_shallow.txt"), b"x").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let starred = HashSet::new();
        let mut batches = Vec::new();
        search_entries_streaming(&root, "item", true, false, &starred, &cancel, |b| {
            batches.push(b);
        });
        assert!(!batches.is_empty());
        assert_eq!(batches[0][0].name, "item_shallow.txt");
        let total: usize = batches.iter().map(Vec::len).sum();
        assert_eq!(total, 41);

        cancel.store(true, AtomicOrdering::Relaxed);
        let cancelled = search_entries(&root, "item", true, false, &starred, &cancel);
        assert!(cancelled.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn spotlight_query_escapes_special_characters() {
        assert_eq!(
            spotlight_name_query(&["it's".into(), "a*b".into()]),
            r"kMDItemFSName == '*it\'s*'cd && kMDItemFSName == '*a\*b*'cd"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn seen_key_deduplicates_nfc_and_nfd_paths_on_apfs() {
        let root = std::env::temp_dir().join(format!("files-search-norm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let nfc = root.join("coração.txt");
        let nfd = root.join("corac\u{0327}a\u{0303}o.txt");
        fs::write(&nfc, b"x").unwrap();

        let mut seen = HashSet::new();
        assert!(seen.insert(seen_key_for_path(&nfc)));
        assert!(!seen.insert(seen_key_for_path(&nfd)));

        let _ = fs::remove_dir_all(&root);
    }
}
