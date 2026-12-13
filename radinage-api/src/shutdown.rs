use std::future::Future;
use tokio::signal::unix::{SignalKind, signal};

/// Completes on the first `SIGINT` or `SIGTERM`.
///
/// The handlers are installed before the future is returned: a signal received during startup is
/// not lost, and a failure to install them stops the startup.
pub fn shutdown_signal() -> std::io::Result<impl Future<Output = ()>> {
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        let name = tokio::select! {
            _ = interrupt.recv() => "SIGINT",
            _ = terminate.recv() => "SIGTERM",
        };
        tracing::info!(signal = name, "shutting down");
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    async fn assert_completes_on(signal_name: &str) {
        let shutdown = shutdown_signal().expect("signal handlers installed");

        let status = std::process::Command::new("kill")
            .args(["-s", signal_name, &std::process::id().to_string()])
            .status()
            .expect("kill runs");

        assert!(status.success());
        tokio::time::timeout(Duration::from_secs(5), shutdown)
            .await
            .expect("shutdown future completes");
    }

    #[tokio::test]
    async fn shutdown_signal_completes_on_sigterm() {
        assert_completes_on("TERM").await;
    }

    #[tokio::test]
    async fn shutdown_signal_completes_on_sigint() {
        assert_completes_on("INT").await;
    }
}
