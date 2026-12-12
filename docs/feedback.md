# Send feedback

**Settings › Bloxkeep › Send feedback** (or `Ctrl+K`, "feedback") sends an idea or a bug report to Bloxkeep's
developer, on Discord.

## What goes

- What it is (a bug or an idea), the message, and a way to reach the sender if they give one.
- Bloxkeep's version, the Windows version and the app's language.
- With the log selected (the default for bugs), the app collects `error.log.2`, `error.log.1` and `error.log` in time order,
  including pending repeat counts. Each file rotates at about 1 MB. Entries include local time, severity, a run identifier,
  the thread and the logging location. The app removes known account names, display names, aliases, user IDs, passwords,
  cookies, Discord webhook URLs, email addresses, long tokens and the Windows user and PC names. This requires an unlocked vault.

**See exactly what will be sent** previews the message and the last 400 lines of the filtered log. For longer logs it also shows the size.
The app sends at most one a minute (`ui-gpui/src/core/app/feedback.rs`).

## The way there

The app posts it as JSON to a Cloudflare Worker (`services/Feedback/worker`), which posts it to a Discord channel through a
webhook it keeps to itself: the app holds no webhook, so nobody can write to the channel directly. The Worker takes one
JSON body of up to 2,000,000 bytes, at most 3 sends a minute from one address and 30 from everyone, and posts with mentions
turned off, so `@everyone` in a message pings nobody. The log arrives as a file, `error-log.txt`, in a message of its own right under the report (in the same message Discord would put the file above it); the report's **Error log** field links to that message.

The app sends the filtered log compressed in `logGz` and the last 200,000 UTF-16 units as plain text in `log` for compatibility.
If the service rejects the report with HTTP 413, the app can retry with just the last 12,000 units on whole lines.

## Setting it up

1. A Discord channel for feedback: Edit Channel › Integrations › Webhooks › New Webhook › Copy Webhook URL. Repository
   secret `FEEDBACK_WEBHOOK` (without it, the Roblox watch's `DISCORD_WEBHOOK` channel gets feedback too).
2. The Cloudflare account and its secrets as in [the Roblox watch's setup](roblox-watch.md#setting-it-up), and the
   account's workers.dev subdomain chosen once: Workers & Pages in the Cloudflare dashboard.
3. Actions › **Cloudflare workers** › Run workflow (or connect the repository in Workers & Pages, root directory `services/Feedback/worker`). The feedback address is
   `https://bloxkeep-feedback.bloxkeep-app.workers.dev/feedback`.
4. That address goes in `FEEDBACK_URL` (`ui-gpui/src/core/app/feedback.rs`). Until then the checks
   (`Tests/Bloxkeep.Tests`, suite `feedback`) fail, so no build goes out with the feature pointing nowhere.

To stop feedback for good or after spam, delete the webhook in Discord (the Worker then answers with an error, which the
app shows), or make a new one and replace `FEEDBACK_WEBHOOK`, then run the workflow again.
