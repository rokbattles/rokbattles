//! Optional debug-build diagnostics. Only aggregate decisions cross this boundary.

use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{RateLimitMode, Rejection};

const TARGET: &str = "rokbattles_api::report_limits";

#[derive(Default)]
struct Bucket {
    minute: u64,
    admitted: u64,
    throttled: u64,
}

pub(super) struct MinuteStats {
    group: &'static str,
    bucket: Mutex<Bucket>,
}

impl MinuteStats {
    pub(super) fn enabled(group: &'static str) -> Option<Self> {
        tracing::enabled!(target: TARGET, tracing::Level::DEBUG)
            .then(|| Self { group, bucket: Mutex::default() })
    }

    pub(super) fn observe(&self, mode: RateLimitMode, decision: &Result<(), Rejection>) {
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else { return };
        self.record(mode, now.as_secs() / 60, decision);
    }

    fn record(&self, mode: RateLimitMode, minute: u64, decision: &Result<(), Rejection>) {
        let Ok(mut bucket) = self.bucket.lock() else { return };
        let completed = if minute > bucket.minute {
            Some(std::mem::replace(&mut *bucket, Bucket { minute, ..Bucket::default() }))
        } else {
            None
        };

        // A delayed request must not reopen a previously reported minute.
        match decision {
            Ok(()) => bucket.admitted += 1,
            Err(Rejection::Limited(_)) => bucket.throttled += 1,
            Err(Rejection::InvalidIp | Rejection::Unavailable) => {}
        }
        drop(bucket);

        if let Some(previous) = completed.filter(|b| b.admitted > 0 || b.throttled > 0) {
            let revision = option_env!("ROKBATTLES_REVISION")
                .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .unwrap_or("unknown");
            tracing::debug!(
                target: TARGET, parent: None,
                group = self.group,
                mode = ?mode,
                revision,
                unix_minute = previous.minute,
                admitted = previous.admitted,
                throttled = previous.throttled,
                "Report limiter decisions"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::observability::tests::LogBuffer;

    #[test]
    fn only_nonempty_completed_minutes_are_emitted_once() {
        let logs = LogBuffer::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_env_filter(tracing_subscriber::EnvFilter::new(
                "rokbattles_api::report_limits=debug",
            ))
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let stats = MinuteStats::enabled("list").expect("debug enabled");
        let record = |minute, result| stats.record(RateLimitMode::Cloudflare, minute, &result);
        record(10, Ok(()));
        record(10, Err(Rejection::Limited(Duration::from_secs(1))));
        record(10, Err(Rejection::InvalidIp));
        assert!(logs.text().is_empty());
        record(11, Err(Rejection::Unavailable));
        record(14, Ok(()));
        record(13, Ok(()));
        record(15, Ok(()));
        let logs = logs.text();
        assert_eq!(logs.lines().count(), 2, "{logs}");
        assert!(logs.contains("group=\"list\" mode=Cloudflare revision="), "{logs}");
        assert!(logs.contains("unix_minute=10 admitted=1 throttled=1"), "{logs}");
        assert!(logs.contains("unix_minute=14 admitted=2 throttled=0"), "{logs}");
    }
}
