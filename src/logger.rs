use log::{Level, LevelFilter, Log, Metadata, Record};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling;
use tracing_subscriber::fmt;
use windows::{core::HSTRING, Win32::System::Diagnostics::Debug::OutputDebugStringW};

/// Initializes the logging pipeline.
///
/// All logging and error reporting in the application must go through this
/// module: `log`/`tracing` macros are routed into the rolling file appender
/// and mirrored to the debugger via `OutputDebugStringW`.
pub fn initialize_logging() -> Result<WorkerGuard, Box<dyn std::error::Error + Send + Sync>> {
    let appender = rolling::RollingFileAppender::builder()
        .rotation(rolling::Rotation::DAILY)
        .filename_prefix("soundtray")
        .filename_suffix("log")
        .build("logs")?;

    let (writer, guard) = tracing_appender::non_blocking(appender);

    fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .try_init()
        .map_err(|e| format!("tracing subscriber: {e}"))?;

    // Route `log::*` macros (used across the code base) into the tracing
    // subscriber so they end up in the log file as well.
    log::set_logger(&DEBUG_LOGGER).map_err(|e| format!("set_logger: {e}"))?;
    log::set_max_level(LevelFilter::Debug);

    Ok(guard)
}

/// Installs the panic hook that funnels panics through the logging pipeline.
///
/// Panics are logged at error level (and therefore written to the log file)
/// and written to `panic.log` so they survive even when no debugger is
/// attached.
pub fn initialize_panic_logging() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "<unknown>".to_owned());
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_owned()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "boxed panic payload".to_owned()
        };
        let msg = format!(
            "PANIC at {location}: {message}\n{}\n",
            std::backtrace::Backtrace::force_capture()
        );
        log::error!("{msg}");
        let _ = std::fs::write("panic.log", msg); // handy if you have no debugger/DebugView
    }));
}

struct DebugLogger;

static DEBUG_LOGGER: DebugLogger = DebugLogger;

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

    #[error("Shell file information unavailable")]
    ShellInfo,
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
        if !self.enabled(record.metadata()) {
            return;
        }

        // Forward to the tracing subscriber (rolling file appender).
        match record.level() {
            Level::Error => tracing::error!("{}", record.args()),
            Level::Warn => tracing::warn!("{}", record.args()),
            Level::Info => tracing::info!("{}", record.args()),
            Level::Debug => tracing::debug!("{}", record.args()),
            Level::Trace => tracing::trace!("{}", record.args()),
        }

        // Mirror to the debugger (DebugView / Visual Studio output).
        let line = format!("[{}] {}\n", record.level(), record.args());
        unsafe { OutputDebugStringW(&HSTRING::from(line)) };
    }

    fn flush(&self) {}
}
