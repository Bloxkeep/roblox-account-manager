// A call to the bot's object, made once more on a fresh stub when the object was starting over. After a deploy the old
// object runs old code until the cron says a newer version is out, then stops at once (worker.rs ensure: ctx.abort): a
// command in that moment got no answer ("The application did not respond"). Cloudflare marks such an error retryable;
// the second try reaches the new object.
use std::future::Future;

/** An error from a Durable Object call: its message, and whether Cloudflare marked it retryable. */
#[derive(Debug, Clone)]
pub struct CallError {
    pub retryable: bool,
    pub message: String,
}

impl From<worker::Error> for CallError {
    fn from(e: worker::Error) -> Self {
        CallError { retryable: false, message: crate::js::message(&e) }
    }
}

/** call(stub) on a stub from get(); again on a new one if the first failed because the object was starting over. */
pub async fn once_more<S, T, G, C, F>(get: G, call: C) -> Result<T, CallError>
where
    G: Fn() -> S,
    C: Fn(S) -> F,
    F: Future<Output = Result<T, CallError>>,
{
    match call(get()).await {
        Ok(v) => Ok(v),
        Err(e) => {
            if !starting_over(&e) {
                return Err(e);
            }
            call(get()).await
        }
    }
}

/** Whether an error from a Durable Object call means it was reset or aborted (the call may be made again). */
pub fn starting_over(e: &CallError) -> bool {
    if e.retryable {
        return true;
    }
    let m = e.message.to_lowercase();
    m.contains("reset") || m.contains("abort") || m.contains("newer version of the bot")
}
