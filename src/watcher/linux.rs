use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::RawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

pub struct DirWatcher {
    stop: Arc<AtomicBool>,
    wake_write_fd: RawFd,
    thread: Option<JoinHandle<()>>,
}

impl DirWatcher {
    pub fn watch(dir: &Path, tx: async_channel::Sender<()>) -> Option<Self> {
        let c_path = CString::new(dir.as_os_str().as_bytes()).ok()?;

        let inotify_fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if inotify_fd < 0 {
            return None;
        }

        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MODIFY
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_ATTRIB
            | libc::IN_DELETE_SELF
            | libc::IN_MOVE_SELF;
        let wd = unsafe { libc::inotify_add_watch(inotify_fd, c_path.as_ptr(), mask) };
        if wd < 0 {
            unsafe { libc::close(inotify_fd) };
            return None;
        }

        let mut pipe_fds = [-1 as RawFd; 2];
        if unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            unsafe { libc::close(inotify_fd) };
            return None;
        }
        let wake_read_fd = pipe_fds[0];
        let wake_write_fd = pipe_fds[1];

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        let thread = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while !stop_bg.load(Ordering::Relaxed) {
                let mut fds = [
                    libc::pollfd {
                        fd: inotify_fd,
                        events: libc::POLLIN,
                        revents: 0,
                    },
                    libc::pollfd {
                        fd: wake_read_fd,
                        events: libc::POLLIN,
                        revents: 0,
                    },
                ];

                let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
                if rc < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() == Some(libc::EINTR) {
                        continue;
                    }
                    break;
                }
                if rc == 0 {
                    continue;
                }

                if fds[1].revents != 0 || stop_bg.load(Ordering::Relaxed) {
                    break;
                }

                if (fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                    break;
                }

                if (fds[0].revents & libc::POLLIN) != 0 {
                    // Drain all queued inotify events.
                    loop {
                        let n = unsafe {
                            libc::read(inotify_fd, buf.as_mut_ptr().cast(), buf.len())
                        };
                        if n <= 0 {
                            break;
                        }
                    }
                    // Coalesce rapid bursts of filesystem changes.
                    thread::sleep(std::time::Duration::from_millis(120));
                    loop {
                        let n = unsafe {
                            libc::read(inotify_fd, buf.as_mut_ptr().cast(), buf.len())
                        };
                        if n <= 0 {
                            break;
                        }
                    }
                    if !stop_bg.load(Ordering::Relaxed) {
                        let _ = tx.try_send(());
                    }
                }
            }

            unsafe {
                libc::close(inotify_fd);
                libc::close(wake_read_fd);
            }
        });

        Some(Self {
            stop,
            wake_write_fd,
            thread: Some(thread),
        })
    }
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let byte: u8 = 1;
        unsafe {
            libc::write(
                self.wake_write_fd,
                (&byte as *const u8).cast::<libc::c_void>(),
                1,
            );
            libc::close(self.wake_write_fd);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    #[test]
    fn inotify_watcher_notifies_on_file_creation_and_stops_cleanly() {
        let dir = std::env::temp_dir().join(format!("files_gpui_watch_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (tx, rx) = async_channel::unbounded();
        let watcher = DirWatcher::watch(&dir, tx).expect("start inotify watcher");

        fs::write(dir.join("hello.txt"), b"hi").unwrap();
        let mut received = false;
        for _ in 0..20 {
            if rx.try_recv().is_ok() {
                received = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(received, "expected inotify notification on file create");

        drop(watcher);
        let _ = fs::remove_dir_all(&dir);
    }
}
