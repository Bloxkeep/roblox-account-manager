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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn thrown(retryable: bool, message: &str) -> CallError {
        CallError { retryable, message: message.into() }
    }

    /// once_more on numbered stubs, the first `failures` calls failing with `error`: what came of it, and the stubs made.
    fn run(error: CallError, failures: u32) -> (Result<String, CallError>, u32) {
        let made = Cell::new(0);
        let got = futures::executor::block_on(once_more(
            || {
                made.set(made.get() + 1);
                made.get()
            },
            |stub| {
                let answer = if stub <= failures { Err(error.clone()) } else { Ok(format!("answered by stub {stub}")) };
                async move { answer }
            },
        ));
        (got, made.get())
    }

    #[test]
    fn a_command_while_the_bot_starts_over_is_answered_by_the_new_object() {
        assert_eq!(run(thrown(true, "Durable Object reset because its code was updated."), 1).0.unwrap(), "answered by stub 2");
        // Cloudflare's mark alone, or its words alone, are enough.
        assert_eq!(run(thrown(true, ""), 1).0.unwrap(), "answered by stub 2");
        assert_eq!(run(thrown(false, "a newer version of the bot"), 1).0.unwrap(), "answered by stub 2");
    }

    #[test]
    fn another_error_is_not_made_again() {
        let (got, made) = run(thrown(false, "Discord said no"), 1);
        assert_eq!((got.unwrap_err().message.as_str(), made), ("Discord said no", 1));
    }

    #[test]
    fn it_is_made_again_only_once() {
        let (got, made) = run(thrown(true, "reset"), 9);
        assert!(got.is_err() && made == 2, "{made}");
    }
}
