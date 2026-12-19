use log::{Level, LevelFilter, Log, Metadata, Record};
use windows::{core::HSTRING, Win32::System::Diagnostics::Debug::OutputDebugStringW};

struct DebugLogger;

impl Log for DebugLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Debug
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let line = format!("[{}] {}\n", record.level(), record.args());
            unsafe { OutputDebugStringW(&HSTRING::from(line)) };
        }
    }

    fn flush(&self) {}
}

static LOGGER: DebugLogger = DebugLogger;

pub fn init_logging() {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(LevelFilter::Debug));
}
