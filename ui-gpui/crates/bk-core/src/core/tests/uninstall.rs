// Bloxkeep's uninstaller in Bloxkeep.exe (uninstall.rs): the error log it sends keeps no account name (known only by
// the marks beside the vault), cookie, Discord link, e-mail or Windows user; without the marks nothing is sent; what
// goes to the bug reports and to the online count is what the old .NET uninstaller sent; the switches are read as it
// read them. Sent to a little server of the test's own on 127.0.0.1, never the real services.
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Checks, feedback::StandInServer};
use crate::core::{uninstall as un, vault};

pub async fn run(c: &mut Checks, _dir: &str) {
    let dir = vault::data_dir().to_path_buf();
    let name = "ZebraTester42";
    let user = std::env::var("USERNAME").unwrap_or_default();
    let log = format!(
        "12:00 Launch for {name} done\n12:01 cookie _|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you|_ABC123 sent\n12:02 hook https://discord.com/api/webhooks/123/abcdef mail someone@example.com user {user}\n"
    );
    std::fs::write(dir.join("error.log"), &log).expect("error.log");

    c.check("no marks beside the vault: nothing to send", un::read_log().is_none(), ());

    let mark = format!("{:x}", Sha256::digest(format!("bloxkeep-name:{}", name.to_lowercase()).as_bytes()));
    std::fs::write(dir.join(vault::NAME_MARKS_FILE), format!("{mark}\n")).expect("name marks");
    let read = un::read_log().unwrap_or_default();
    c.check("the account's name is taken out", !read.contains(name) && read.contains("[account]"), &read);
    c.check("the cookie is taken out", !read.contains("DO-NOT-SHARE") && read.contains("[cookie]"), &read);
    c.check("the Discord link and the e-mail are taken out", !read.contains("discord.com/api/webhooks") && !read.contains("someone@example.com"), &read);
    c.check("the Windows user is taken out", user.chars().count() < 3 || !read.contains(&user), &read);
    c.check("the rest of the log stays", read.contains("Launch for") && read.contains("12:02"), &read);

    let mut server = StandInServer::start(Box::new(|_| (200, "{}".to_string())));
    // SAFETY: this suite's own process.
    unsafe {
        std::env::set_var("BLOXKEEP_FEEDBACK_URL", format!("{}/feedback", server.base));
        std::env::set_var("BLOXKEEP_ONLINE_URL", format!("{}/online/ping", server.base));
    }
    un::send_log(Some("antivirus"), Some("1.1.11"), &read);
    let got: Vec<Value> = server.all().iter().map(|g| serde_json::from_slice(&g.body).unwrap_or(Value::Null)).collect();
    let sent = got.first().cloned().unwrap_or(Value::Null);
    c.check(
        "the log goes to the bug reports, saying it came from an uninstall and why",
        got.len() == 1
            && sent["kind"] == "bug"
            && sent["app"] == "1.1.11"
            && sent["log"].as_str() == Some(read.as_str())
            && sent["text"].as_str().is_some_and(|t| t.contains("uninstalled") && t.contains("antivirus")),
        &sent,
    );

    un::say_removed(Some("hard"), Some("week"), Some("1.1.11"));
    let got: Vec<Value> = server.all().iter().map(|g| serde_json::from_slice(&g.body).unwrap_or(Value::Null)).collect();
    let told = got.get(1).cloned().unwrap_or(Value::Null);
    c.check(
        "the online count hears the removal with the reason, age and version, and nothing else",
        told["removed"] == true && told["gone"] == true && told["why"] == "hard" && told["age"] == "week" && told["app"] == "1.1.11" && told.as_object().is_some_and(|o| o.len() == 6),
        &told,
    );
    server.stop();

    std::fs::write(dir.join("prefs.json"), r#"{"countOnline": false}"#).expect("prefs");
    c.check("turned off in Settings: not counted", !un::counts_online(), ());
    std::fs::write(dir.join("prefs.json"), r#"{"countOnline": true}"#).expect("prefs");
    c.check("on: counted", un::counts_online(), ());

    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    c.check("--uninstall is the uninstaller's run", un::is_setup_run(&args(&["Bloxkeep.exe", "--uninstall", "--silent"])), ());
    c.check("--updating is the watch's run", un::is_setup_run(&args(&["Bloxkeep.exe", "--updating", "1.2.0"])), ());
    c.check("the app's own start is neither", !un::is_setup_run(&args(&["Bloxkeep.exe"])) && !un::is_setup_run(&args(&["Bloxkeep.exe", "--startup"])), ());
    let watch = un::UpdateWatch::from_args(&args(&["Bloxkeep.exe", "--updating", "1.2.0", "--lang", "vi", "--wait-pid", "4", "--quiet"]));
    c.check("the watch reads its version and --quiet", watch.version() == "1.2.0" && watch.quiet, ());

    // An install folder is its current\ folder's parent, with Velopack's Update.exe.
    let root = dir.join("install");
    let _ = std::fs::create_dir_all(root.join("current"));
    c.check("no Update.exe: not an install", un::root_of(&root.join("current")).is_none(), ());
    std::fs::write(root.join("Update.exe"), b"").expect("Update.exe");
    c.check("its current folder leads to it", un::root_of(&root.join("current")).as_deref() == Some(root.as_path()), ());
    // Only staged bytes count. A running copy with the previous version is not success.
    let packages = root.join("packages");
    let scratch = packages.join("VelopackTemp");
    let old = scratch.join("tmp_old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("Bloxkeep.exe"), [1u8;100]).unwrap();
    let file = std::fs::File::create(packages.join("BloxkeepApp-1.2.0-full.nupkg")).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    archive.start_file("lib/app/Bloxkeep.exe", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut archive, &[1u8;100]).unwrap();
    drop(archive.finish().unwrap());
    let app = root.join("Bloxkeep.exe");
    let watch = un::UpdateWatch::from_args(&args(&["Bloxkeep.exe","--updating","1.2.0","--app",app.to_str().unwrap()]));
    let progress = un::ApplyProgress::new(&watch).unwrap();
    c.check("stale staging folder ignored", progress.sample(false) == 10, ());
    let stage = scratch.join("tmp_new");
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(stage.join("Bloxkeep.exe"), [1u8;50]).unwrap();
    c.check("half of staged file", progress.sample(false) == 49, ());
    std::fs::write(stage.join("Bloxkeep.exe"), [1u8;100]).unwrap();
    c.check("old app running does not complete update", progress.sample(true) == 89, ());
    std::fs::write(root.join("current/sq.version"), "<version>1.2.0</version>").unwrap();
    c.check("new version installed, waiting for restart", progress.sample(false) == 94, ());
    c.check("new version running completes update", progress.sample(true) == 100, ());
    let mut shown = 0.;
    let mut smooth = true;
    for _ in 0..120 {
        let next = un::display_progress(shown, 94, 1. / 60.);
        smooth &= next > shown && next - shown < 0.61 && next <= 94.;
        shown = next;
    }
    c.check("even a single large sample fills over many frames", smooth, ());
    for _ in 0..360 { shown = un::display_progress(shown, 94, 1. / 60.); }
    c.check("stalled install never drifts ahead or goes backwards", shown == 94. && un::display_progress(shown, 10, 2.) == shown, ());
    shown = 0.;
    for _ in 0..36 { shown = un::display_progress(shown, 100, 1. / 60.); }
    c.check("confirmed completion settles before the window closes", shown == 100., ());
    c.check("a late frame does not jump the full width", un::display_progress(0., 94, 5.) < 2., ());
    c.check("another folder doesn't", un::root_of(&root).is_none(), ());
}
