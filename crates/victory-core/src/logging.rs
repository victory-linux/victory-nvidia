//! One tracing setup for every binary.
//!
//! Filter with `VICTORY_LOG` (falls back to `RUST_LOG`), e.g.
//! `VICTORY_LOG=victory_loader=trace,info`. Debug and trace output exist
//! only in builds with the `diagnostics` feature; a plain release build
//! logs info and above whatever the filter asks for.
//!
//! `VICTORY_LOG_FILE=<path>`: every line is added to that file too, without
//! colours (`victory play` names one for each start). Lines are written by a
//! thread of their own ([`Background`]); `VICTORY_LOG_SYNC=1` writes them on
//! the thread that logs them, as before.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

pub fn init(default_level: &str) {
    let filter = std::env::var("VICTORY_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(default_level));
    // (Opened again right after it was made: a virus scanner may hold a new
    // file for a moment, so a refusal is tried again a few times.)
    let open = |path: &std::ffi::OsString| {
        let mut tries = 0;
        loop {
            match std::fs::OpenOptions::new().create(true).append(true).open(path) {
                Ok(file) => return Some(file),
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => {
                    eprintln!("VICTORY_LOG_FILE: no log file ({e}); this run logs to this window only");
                    return None;
                }
            }
        }
    };
    let file = std::env::var_os("VICTORY_LOG_FILE").filter(|path| !path.is_empty()).and_then(|path| open(&path));
    // `VICTORY_LOG_SYNC=1`: every line written by the thread that logs it, to the file and to
    // stderr, as before.
    if std::env::var_os("VICTORY_LOG_SYNC").is_some_and(|v| v == "1") {
        let file = file.map(|file| {
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
        });
        let _ = tracing_subscriber::registry()
            .with(CAP)
            .with(filter)
            .with(tracing_subscriber::fmt::layer().with_target(true).with_writer(std::io::stderr))
            .with(file)
            .try_init();
        return;
    }
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_target(true).with_ansi(false).with_writer(Background::start(file)))
        .try_init();
}

/// The log written by a thread of its own: a thread that logs formats its line into memory and
/// goes on; the writer thread writes lines to the file and to stderr in batches and flushes when
/// none is waiting. Written synchronously, each line was a write call (under Wine a system call)
/// made under one lock by whichever thread logged it, the presenting and submitting threads
/// among them: the layer's statistics come in bursts of dozens of lines, and Streamline logged an
/// error every frame under Proton. Measured under Proton, prison cell: frames over 100 ms fell
/// twice as often on the seconds those bursts were written (2026-11-28).
struct Background(std::sync::mpsc::Sender<Vec<u8>>);

impl Background {
    fn start(file: Option<std::fs::File>) -> Self {
        use std::io::Write;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let spawned = std::thread::Builder::new().name("victory-log".into()).spawn(move || {
            let mut file = file.map(|f| std::io::BufWriter::with_capacity(1 << 16, f));
            let mut err = std::io::BufWriter::with_capacity(1 << 16, std::io::stderr());
            while let Ok(line) = rx.recv() {
                let mut write = |line: &[u8]| {
                    if let Some(f) = file.as_mut() {
                        let _ = f.write_all(line);
                    }
                    let _ = err.write_all(line);
                };
                write(&line);
                while let Ok(more) = rx.try_recv() {
                    write(&more);
                }
                if let Some(f) = file.as_mut() {
                    let _ = f.flush();
                }
                let _ = err.flush();
            }
        });
        if spawned.is_err() {
            eprintln!("VIctory: no log thread; this run logs nothing to its file");
        }
        Background(tx)
    }
}

/// One line being formatted; sent to the writer thread when the formatter is done with it.
struct Line {
    bytes: Vec<u8>,
    tx: std::sync::mpsc::Sender<Vec<u8>>,
}

impl std::io::Write for Line {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if !self.bytes.is_empty() {
            let _ = self.tx.send(std::mem::take(&mut self.bytes));
        }
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Background {
    type Writer = Line;
    fn make_writer(&'a self) -> Line {
        Line { bytes: Vec::with_capacity(256), tx: self.0.clone() }
    }
}
