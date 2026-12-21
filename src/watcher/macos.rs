use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::RawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

const O_EVTONLY: libc::c_int = 0x8000;

pub struct DirWatcher {
    stop: Arc<AtomicBool>,
    wake_write_fd: RawFd,
    thread: Option<JoinHandle<()>>,
}

impl DirWatcher {
    pub fn watch(dir: &Path, tx: async_channel::Sender<()>) -> Option<Self> {
        let c_path = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let dir_fd = unsafe { libc::open(c_path.as_ptr(), O_EVTONLY) };
        if dir_fd < 0 {
            return None;
        }

        let mut pipe_fds = [-1 as RawFd; 2];
        if unsafe { libc::pipe(pipe_fds.as_mut_ptr()) } != 0 {
            unsafe { libc::close(dir_fd) };
            return None;
        }
        let wake_read_fd = pipe_fds[0];
        let wake_write_fd = pipe_fds[1];

        let kq_fd = unsafe { libc::kqueue() };
        if kq_fd < 0 {
            unsafe {
                libc::close(dir_fd);
                libc::close(wake_read_fd);
                libc::close(wake_write_fd);
            }
            return None;
        }

        let changelist = [
            libc::kevent {
                ident: dir_fd as usize,
                filter: libc::EVFILT_VNODE,
                flags: libc::EV_ADD | libc::EV_CLEAR,
                fflags: libc::NOTE_WRITE
                    | libc::NOTE_DELETE
                    | libc::NOTE_RENAME
                    | libc::NOTE_ATTRIB,
                data: 0,
                udata: std::ptr::null_mut(),
            },
            libc::kevent {
                ident: wake_read_fd as usize,
                filter: libc::EVFILT_READ,
                flags: libc::EV_ADD,
                fflags: 0,
                data: 0,
                udata: std::ptr::null_mut(),
            },
        ];

        let rc = unsafe {
            libc::kevent(
                kq_fd,
                changelist.as_ptr(),
                changelist.len() as libc::c_int,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            unsafe {
                libc::close(kq_fd);
                libc::close(dir_fd);
                libc::close(wake_read_fd);
                libc::close(wake_write_fd);
            }
            return None;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        let thread = thread::spawn(move || {
            let mut events = [libc::kevent {
                ident: 0,
                filter: 0,
                flags: 0,
                fflags: 0,
                data: 0,
                udata: std::ptr::null_mut(),
            }; 4];

            while !stop_bg.load(Ordering::Relaxed) {
                let n = unsafe {
                    libc::kevent(
                        kq_fd,
                        std::ptr::null(),
                        0,
                        events.as_mut_ptr(),
                        events.len() as libc::c_int,
                        std::ptr::null(),
                    )
                };
                if n <= 0 {
                    break;
                }
                let mut should_stop = false;
                let mut dir_changed = false;
                for ev in &events[..n as usize] {
                    if ev.ident == wake_read_fd as usize {
                        should_stop = true;
                    } else if ev.ident == dir_fd as usize {
                        dir_changed = true;
                    }
                }
                if should_stop || stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                if dir_changed {
                    // Coalesce rapid bursts of filesystem changes (e.g. Finder multi-file delete/copy).
                    thread::sleep(std::time::Duration::from_millis(120));
                    if !stop_bg.load(Ordering::Relaxed) {
                        let _ = tx.try_send(());
                    }
                }
            }

            unsafe {
                libc::close(kq_fd);
                libc::close(dir_fd);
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
