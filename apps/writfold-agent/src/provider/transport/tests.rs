use super::*;
use crate::provider::tests::{KEY, loopback};

#[test]
fn a_cancelled_sender_never_connects() -> Result<(), Box<dyn std::error::Error>> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let base = format!("http://{}", listener.local_addr()?);
    let mut endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    endpoint.limits.idle = Duration::from_secs(1);
    let (tx, rx) = mpsc::channel();
    // Run the worker synchronously, as if cancelled after spawn but before it ran.
    endpoint.send("{}", &tx, &AtomicBool::new(true));
    assert!(
        listener
            .accept()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
    );
    assert!(
        matches!(rx.try_recv(), Ok(Msg::Failed(Failure::Other, why, ..)) if why == "interrupted")
    );
    Ok(())
}

#[test]
fn cancellation_before_the_first_attempt_starts_no_sender() {
    let mut started = false;
    let result = attempts(&AtomicBool::new(true), || {
        started = true;
        Err("unexpected attempt".into())
    });
    assert!(!started);
    assert!(result.is_err_and(|lost| lost.why == "interrupted"));
}

#[test]
fn cancellation_after_a_busy_reply_starts_no_immediate_retry() -> Result<(), String> {
    let (base, seen) = loopback::serve(vec![loopback::Reply {
        status: 503,
        head: "Retry-After: 0\r\n".into(),
        body: b"{}".to_vec(),
    }]);
    let endpoint = Endpoint::new(base, Secret::new(KEY.into())?);
    let cancel = AtomicBool::new(false);
    let mut started = 0;
    let result = attempts(&cancel, || {
        started += 1;
        let (tx, rx) = mpsc::channel();
        endpoint.send("{}", &tx, &cancel);
        drop(tx);
        let reply = endpoint.collect(&rx, &cancel, &mut |_| {});
        // The failure is in hand and there is no backoff poll before the retry.
        assert!(
            matches!(&reply, Ok(Err((how, _))) if retry::admit(1, *how, false) == Some(Duration::ZERO))
        );
        cancel.store(true, Ordering::Relaxed);
        reply
    });
    assert_eq!(started, 1);
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 1);
    assert!(result.is_err_and(|lost| lost.why == "interrupted"));
    Ok(())
}
