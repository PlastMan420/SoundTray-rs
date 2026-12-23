use log::{Level, LevelFilter, Log, Metadata, Record};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling;
use tracing_subscriber::fmt;
use windows::{core::HSTRING, Win32::System::Diagnostics::Debug::OutputDebugStringW};

pub fn initialize_logging() -> Result<WorkerGuard, Box<dyn std::error::Error + Send + Sync>> {
    let appender = rolling::daily("logs", "soundtray.log");

    let (writer, guard) = tracing_appender::non_blocking(appender);

    fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .try_init()?;

    Ok(guard)
}

struct DebugLogger;

#[derive(Debug, thiserror::Error)]
pub enum OperationError {
    #[error("Windows API operation failed")]
    Windows(#[from] windows::core::Error),

    #[error("I/O operation failed")]
    Io(#[from] std::io::Error),

    #[error("Audio device unavailable")]
    DeviceUnavailable,

    #[error("Invalid operation: {0}")]
    InvalidOperation(String),

    #[error("COM initialization failed: {0}")]
    ComInitialization(#[source] windows::core::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum ApplicationError {
    #[error("Initialization failed: {0}")]
    Initialization(String),

    #[error("Configuration error: {0}")]
    Configuration(String),

    #[error("Internal application error: {0}")]
    Internal(String),

    #[error("Fatal operation failure: {0}")]
    Operation(#[from] OperationError),

    #[error("Audio initialization failed: {0}")]
    AudioInitialization(#[source] OperationError),

    #[error("Failed to initialize COM: {0}")]
    ComInitialization(#[source] windows::core::Error),

    #[error("Windows API operation failed: {0}")]
    Windows(#[from] windows::core::Error),
}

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
