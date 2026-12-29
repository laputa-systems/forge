use std::backtrace::{Backtrace, BacktraceStatus};
use std::sync::atomic::{AtomicUsize, Ordering};

static HOOKS: AtomicUsize = AtomicUsize::new(0);
static DROPS: AtomicUsize = AtomicUsize::new(0);

struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

fn recover() {
    let payload = std::panic::catch_unwind(|| {
        let _guard = Guard;
        panic!("diagnostic probe");
    })
    .unwrap_err();
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"diagnostic probe"));
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        if info.location().is_some() && Backtrace::force_capture().status() == BacktraceStatus::Captured {
            HOOKS.fetch_add(1, Ordering::SeqCst);
        }
    }));
    recover();
    std::thread::spawn(recover).join().unwrap();
    assert_eq!(HOOKS.load(Ordering::SeqCst), 2);
    assert_eq!(DROPS.load(Ordering::SeqCst), 2);
    println!("forge diagnostics: hooks, backtraces, cleanup and recovery");
}
