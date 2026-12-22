// Bloxkeep's installer and uninstaller windows. Velopack still does the work underneath (copying the files, the
// shortcuts, the Installed apps entry, updates, removing it all), run silently by these windows:
//   Bloxkeep-Setup-Offline.exe   has Velopack's installer embedded: choose a folder (any drive) › progress › done.
//   Bloxkeep-Setup.exe           the same window built with Installer\Web\Web.cs (/define:WEB): downloads the newest
//                                Bloxkeep-Setup-Offline.exe while installing, so it never changes (see Web.cs).
//   BloxkeepUninstall.exe        the same program without either: shipped inside the app until 1.1.11 as the Installed
//                                apps uninstall command. Antivirus programs flagged it, so Bloxkeep.exe has that window
//                                itself now (--uninstall, ui-gpui/src/setup_window.rs) and this build of it is unused.
// Accounts and settings live apart from the program, in %LOCALAPPDATA%\Bloxkeep. build.bat compiles this with the
// csc.exe that ships with Windows (.NET Framework 4.x, so C# 5): it runs on every Windows 10/11 as it is.
//
// Command line: --installto <folder> [--silent] installs without the window; the uninstaller takes --silent and
// --delete-data. --shot <png> --page <name> [--lang en|vi] saves a page as a picture (for the README).
// --updating <version> --wait-pid <pid> --app <Bloxkeep.exe> --data <folder> [--quiet]: the watch over an update's
// restart, started by the app as it quits (the "Updating Bloxkeep" window; none with --quiet).
// --extract-payload <file>: writes the embedded Velopack installer there and quits (how the web installer gets it).
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Net;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace BloxkeepSetup
{
    static class Program
    {
        [STAThread]
        static int Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            // Asked by the web installer, which downloaded this file: hand over Velopack's installer, nothing else.
            string payloadTo = Arg(args, "--extract-payload");
            if (payloadTo != null)
            {
                try { return Ops.ExtractPayload(payloadTo) ? 0 : 4; }
                catch (IOException) { return 6; }
                catch (UnauthorizedAccessException) { return 6; }
            }
            T.Vi = PickVietnamese(Arg(args, "--lang"));
            bool silent = Has(args, "--silent");
            string shot = Arg(args, "--shot");
            // The uninstaller is Bloxkeep.exe's own since 1.1.11 (--uninstall: its window, ui-gpui/src/setup_window.rs);
            // asked to uninstall, this hands over to it (or, for an older install, to the BloxkeepUninstall.exe it has).
            if (Has(args, "--uninstall") || !Ops.HasPayload)
                return Ops.HandOverUninstall(args, silent);

            bool first;
            using (var only = new Mutex(true, @"Local\Bloxkeep.Setup", out first))
            using (var activate = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\Bloxkeep.Setup.Activate"))
            {
                // Started twice (Edge's download panel can, so can a double double-click): two installs at once would
                // trip over each other's files, so the second one just brings the first window to the front.
                if (!first)
                {
                    AllowSetForegroundWindow(-1);
                    activate.Set();
                    return 1;
                }
                Activate = activate;

                string target = Arg(args, "--installto");
                if (target != null)
                {
                    string error = Ops.Check(target, Ops.ExistingInstall());
                    if (error != null)
                    {
                        if (!silent)
                            Message(error);
                        return 2;
                    }
                    try
                    {
                        return Ops.Install(Ops.Full(target), null, null);
                    }
                    catch (IOException ex)
                    {
                        // The web installer's download failed.
                        if (!silent)
                            Message(ex.Message);
                        return 5;
                    }
                }
                Theme.Day = Has(args, "--light");
                var form = new SetupWindow(shot != null, Arg(args, "--page"));
                if (shot != null)
                    return form.SaveShot(shot, Arg(args, "--page"));
                Application.Run(form);
                return form.Result;
            }
        }

        /// <summary>Set by a second copy of the program, to have this one's window come to the front.</summary>
        public static EventWaitHandle Activate;

        [DllImport("user32.dll")]
        static extern bool AllowSetForegroundWindow(int processId);

        internal static void Message(string text)
        {
            Prompt.Ask(null, text, "OK", null);
        }

        /// <summary>The language Bloxkeep already uses on this PC, else Windows' display language.</summary>
        static bool PickVietnamese(string forced)
        {
            if (forced != null)
                return forced == "vi";
            try
            {
                string prefs = Path.Combine(Ops.DataDir, "prefs.json");
                if (File.Exists(prefs))
                {
                    var m = Regex.Match(File.ReadAllText(prefs), "\"language\"\\s*:\\s*\"(\\w+)\"");
                    if (m.Success)
                        return m.Groups[1].Value == "vi";
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "vi";
        }

        public static string Arg(string[] args, string name)
        {
            for (int i = 0; i < args.Length - 1; i++)
                if (string.Equals(args[i], name, StringComparison.OrdinalIgnoreCase))
                    return args[i + 1];
            return null;
        }

        public static bool Has(string[] args, string name)
        {
            foreach (string a in args)
                if (string.Equals(a, name, StringComparison.OrdinalIgnoreCase))
                    return true;
            return false;
        }
    }

    /// <summary>English and Vietnamese, like the app.</summary>
    static class T
    {
        public static bool Vi;
        public static string S(string en, string vi) { return Vi ? vi : en; }
    }

    /// <summary>What the windows do: checks, running Velopack, the Installed apps entry.</summary>
    static class Ops
    {
        const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\BloxkeepApp";
        const string UninstallerName = "BloxkeepUninstall.exe";
        public static readonly string LocalAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        public static readonly string DefaultDir = Path.Combine(LocalAppData, "BloxkeepApp");
        public static readonly string VelopackLog = Path.Combine(LocalAppData, "velopack", "velopack.log");

        /// <summary>Accounts and settings, as the app finds them: never inside the program folder, which uninstalling
        /// deletes whole.</summary>
        public static string DataDir
        {
            get
            {
                string custom = Environment.GetEnvironmentVariable("BLOXKEEP_DATA");
                if (!string.IsNullOrEmpty(custom))
                {
                    // One that isn't a path at all (a typo in the variable) must not stop Setup.
                    try
                    {
                        Path.GetFullPath(custom);
                        return custom;
                    }
                    catch (Exception ex)
                    {
                        if (!(ex is ArgumentException || ex is NotSupportedException || ex is PathTooLongException))
                            throw;
                    }
                }
                return Path.Combine(LocalAppData, "Bloxkeep");
            }
        }

#if WEB
        /// <summary>Downloaded while installing (Web.cs).</summary>
        public static bool HasPayload { get { return true; } }

        /// <summary>The newest release's, once GitHub has said which it is; "" before.</summary>
        public static string Version { get { return Web.Version ?? ""; } }
#else
        public static bool HasPayload { get { return Assembly.GetExecutingAssembly().GetManifestResourceInfo("VelopackSetup.exe") != null; } }

        public static string Version
        {
            get
            {
                var v = (AssemblyInformationalVersionAttribute)Attribute.GetCustomAttribute(Assembly.GetExecutingAssembly(), typeof(AssemblyInformationalVersionAttribute));
                return v != null ? v.InformationalVersion : "";
            }
        }
#endif

        /// <summary>Writes the embedded Velopack installer to <paramref name="path"/>; false when this program has none.</summary>
        public static bool ExtractPayload(string path)
        {
            using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream("VelopackSetup.exe"))
            {
                if (s == null)
                    return false;
                using (FileStream f = File.Create(path))
                    s.CopyTo(f);
            }
            return true;
        }

        /// <summary>Program files, the package Velopack keeps for updates and room to unpack (build.bat measures them).</summary>
        public static long NeededBytes
        {
            get
            {
#if WEB
                if (Web.NeededBytes > 0)
                    return Web.NeededBytes;
#endif
                foreach (AssemblyMetadataAttribute a in Attribute.GetCustomAttributes(Assembly.GetExecutingAssembly(), typeof(AssemblyMetadataAttribute)))
                {
                    long n;
                    if (a.Key == "InstallBytes" && long.TryParse(a.Value, out n))
                        return n;
                }
                return 240L * 1024 * 1024;
            }
        }

        /// <summary>
        /// Where Bloxkeep is installed now, if it is. A folder Installed apps points at with Velopack's Update.exe counts
        /// without current\Bloxkeep.exe too: an update cut off while it swapped the program leaves it so, and installing
        /// again is how it is repaired (refused until 2026-10-30: "That folder already has other files in it").
        /// </summary>
        public static string ExistingInstall()
        {
            using (var k = Registry.CurrentUser.OpenSubKey(UninstallKey))
            {
                string at = k == null ? null : k.GetValue("InstallLocation") as string;
                if (string.IsNullOrEmpty(at) || !(IsBloxkeepFolder(at) || (File.Exists(Path.Combine(at, "Update.exe")) && !IsPortable(at))))
                    return null;
                return Full(at);
            }
        }

        /// <summary>
        /// An installed Bloxkeep: Velopack's Update.exe with current\Bloxkeep.exe (another Velopack app's folder has its
        /// own exe), and not the portable one, whose accounts live inside its folder (data\): installing over it
        /// (Velopack replaces the whole folder) would delete them.
        /// </summary>
        public static bool IsBloxkeepFolder(string dir)
        {
            return File.Exists(Path.Combine(dir, "Update.exe")) && File.Exists(Path.Combine(dir, "current", "Bloxkeep.exe")) && !IsPortable(dir);
        }

        static bool IsPortable(string dir)
        {
            return File.Exists(Path.Combine(dir, ".portable")) || Directory.Exists(Path.Combine(dir, "data"));
        }

        /// <summary>The install folder when <paramref name="dir"/> is its "current" folder (where the app runs from).</summary>
        public static string RootOf(string dir)
        {
            string parent = Path.GetDirectoryName(dir);
            return parent != null && string.Equals(Path.GetFileName(dir), "current", StringComparison.OrdinalIgnoreCase) && File.Exists(Path.Combine(parent, "Update.exe"))
                ? parent : null;
        }

        public static string Full(string path)
        {
            string full = Path.GetFullPath(path.Trim().Trim('"'));
            return full.Length > 3 ? full.TrimEnd('\\') : full;
        }

        static bool Same(string a, string b) { return string.Equals(Full(a), Full(b), StringComparison.OrdinalIgnoreCase); }

        static bool Inside(string path, string folder) { return Full(path).StartsWith(Full(folder) + "\\", StringComparison.OrdinalIgnoreCase); }

        /// <summary>
        /// The program's own folder inside the one the person picked: picking D:\ or D:\Games gives D:\Bloxkeep or
        /// D:\Games\Bloxkeep, so uninstalling (which deletes the program folder) never touches anything else.
        /// </summary>
        public static string ProgramFolderIn(string picked)
        {
            string full = Full(picked);
            string name = Path.GetFileName(full);
            if (IsBloxkeepFolder(full) || ((name.Equals("Bloxkeep", StringComparison.OrdinalIgnoreCase) || name.Equals("BloxkeepApp", StringComparison.OrdinalIgnoreCase)) && !Same(full, DataDir)))
                return full;
            string inside = Path.Combine(full, "Bloxkeep");
            return Same(inside, DataDir) ? Path.Combine(full, "BloxkeepApp") : inside;
        }

        /// <summary>Why Bloxkeep can't be installed in this folder, or null when it can.</summary>
        public static string Check(string target, string existing)
        {
            string anyDrive = T.S("Choose a folder on one of this PC's own drives.", "Hãy chọn thư mục trên ổ đĩa của máy này.");
            string full;
            try
            {
                if (string.IsNullOrWhiteSpace(target) || !Path.IsPathRooted(target.Trim().Trim('"')))
                    return T.S("Choose a folder.", "Hãy chọn một thư mục.");
                full = Full(target);
            }
            catch (Exception ex)
            {
                if (ex is ArgumentException || ex is NotSupportedException || ex is PathTooLongException)
                    return T.S("That isn't a valid folder path.", "Đường dẫn thư mục không hợp lệ.");
                throw;
            }
            if (existing != null && !Same(full, existing))
                return string.Format(T.S("Bloxkeep is already installed in {0}. To move it, uninstall it first (your accounts can stay).",
                    "Bloxkeep đã được cài ở {0}. Muốn chuyển chỗ thì gỡ cài đặt trước (tài khoản có thể giữ lại)."), existing);
            if (full.StartsWith(@"\\", StringComparison.Ordinal))
                return anyDrive;
            if (Path.GetPathRoot(full).Length >= full.Length)
                return T.S("Choose a folder, not a whole drive.", "Hãy chọn một thư mục, không chọn cả ổ đĩa.");
            if (Same(full, DataDir) || Inside(full, DataDir) || Inside(DataDir, full))
                return T.S("That folder holds Bloxkeep's accounts and settings. Choose another one.", "Thư mục đó chứa tài khoản và cài đặt của Bloxkeep. Hãy chọn thư mục khác.");
            string windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
            if (Same(full, windows) || Inside(full, windows))
                return T.S("Choose a folder outside Windows' own folder.", "Hãy chọn thư mục nằm ngoài thư mục Windows.");

            DriveInfo drive;
            try { drive = new DriveInfo(Path.GetPathRoot(full)); }
            catch (ArgumentException) { return anyDrive; }
            if (!drive.IsReady || (drive.DriveType != DriveType.Fixed && drive.DriveType != DriveType.Removable))
                return anyDrive;
            bool reinstall = Directory.Exists(full) && (IsBloxkeepFolder(full) || (existing != null && Same(full, existing)));
            if (Directory.Exists(full) && IsPortable(full))
                return T.S("That's the portable Bloxkeep's folder, with its accounts inside. Choose another one.",
                    "Đó là thư mục của Bloxkeep bản portable, có tài khoản bên trong. Hãy chọn thư mục khác.");
            if (drive.AvailableFreeSpace < (reinstall ? NeededBytes / 4 : NeededBytes))
                return string.Format(T.S("Not enough free space on {0} (needs about {1}).", "Ổ {0} không đủ chỗ trống (cần khoảng {1})."), drive.Name.TrimEnd('\\'), Size(NeededBytes));
            bool hasFiles;
            try { hasFiles = Directory.Exists(full) && Directory.GetFileSystemEntries(full).Length > 0; }
            catch (UnauthorizedAccessException) { return NoAccess; }
            catch (IOException) { return NoAccess; }
            if (!reinstall && hasFiles)
                return T.S("That folder already has other files in it. Choose an empty or new folder: uninstalling deletes the program folder.",
                    "Thư mục đó đã có file khác. Hãy chọn thư mục trống hoặc thư mục mới, vì gỡ cài đặt sẽ xóa cả thư mục chương trình.");
            if (!CanWrite(full))
                return NoAccess;
            return null;
        }

        static string NoAccess
        {
            get
            {
                return T.S("Bloxkeep installs without admin rights, so it can't use this folder. Choose another one, for example D:\\Bloxkeep.",
                    "Bloxkeep cài không cần quyền admin nên không dùng được thư mục này. Hãy chọn thư mục khác, ví dụ D:\\Bloxkeep.");
            }
        }

        /// <summary>Tries a file in the folder (made for the test and removed again when it didn't exist).</summary>
        static bool CanWrite(string dir)
        {
            bool made = !Directory.Exists(dir);
            try
            {
                Directory.CreateDirectory(dir);
                string probe = Path.Combine(dir, ".bloxkeep-write-test");
                File.WriteAllText(probe, "");
                File.Delete(probe);
                return true;
            }
            catch (UnauthorizedAccessException) { return false; }
            catch (IOException) { return false; }
            finally
            {
                // Velopack must find no folder, else it treats it as an earlier install.
                if (made)
                    try { Directory.Delete(dir); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            }
        }

        public static string Size(long bytes)
        {
            if (bytes >= 1024L * 1024 * 1024)
                return (bytes / (1024.0 * 1024 * 1024)).ToString("0.#", CultureInfo.CurrentCulture) + " GB";
            return (Math.Ceiling(bytes / (1024.0 * 1024 * 10)) * 10).ToString("0", CultureInfo.CurrentCulture) + " MB";
        }

        public static string FreeOn(string path)
        {
            try
            {
                string root = Path.GetPathRoot(Full(path));
                var d = new DriveInfo(root);
                if (d.IsReady)
                    return string.Format(T.S("{0} has {1} free.", "Ổ {0} còn trống {1}."), root.TrimEnd('\\'), Size(d.AvailableFreeSpace));
            }
            catch (Exception ex)
            {
                if (!(ex is ArgumentException || ex is NotSupportedException || ex is IOException || ex is UnauthorizedAccessException))
                    throw;
            }
            return "";
        }

        public static bool AppRunning()
        {
            Mutex single;
            try
            {
                if (!Mutex.TryOpenExisting(@"Local\Bloxkeep.SingleInstance", out single))
                    return false;
            }
            catch (UnauthorizedAccessException)
            {
                return true; // there, run as administrator
            }
            single.Dispose();
            return true;
        }

        /// <summary>Asks a running Bloxkeep to quit (the signal its own uninstall step uses) and waits until it has.</summary>
        public static void CloseRunningApp()
        {
            try
            {
                CloseApp();
            }
            // Run as administrator: out of reach (Velopack then says its files are in use).
            catch (UnauthorizedAccessException) { }
        }

        static void CloseApp()
        {
            EventWaitHandle quit;
            if (!EventWaitHandle.TryOpenExisting(@"Local\Bloxkeep.Quit", out quit))
                return;
            using (quit)
                quit.Set();
            Mutex single;
            if (!Mutex.TryOpenExisting(@"Local\Bloxkeep.SingleInstance", out single))
                return;
            using (single)
            {
                try
                {
                    if (single.WaitOne(TimeSpan.FromSeconds(15)))
                        single.ReleaseMutex();
                }
                catch (AbandonedMutexException)
                {
                    single.ReleaseMutex();
                }
            }
            // Its browser processes end right after it.
            Thread.Sleep(1500);
        }

        /// <summary>
        /// Closes a running Bloxkeep and runs the embedded Velopack installer silently into the folder; returns its exit
        /// code. <paramref name="progress"/> gets 0–99 from how much has been written so far, or -1 while nothing has
        /// been yet. The web installer downloads that installer first (<paramref name="downloaded"/>: bytes so far, total).
        /// </summary>
        public static int Install(string target, Action<int> progress, Action<long, long> downloaded)
        {
            string dir = Path.Combine(Path.GetTempPath(), "Bloxkeep-Setup-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            Directory.CreateDirectory(dir);
            try
            {
                string exe = Path.Combine(dir, "Bloxkeep-Install.exe");
#if WEB
                string offline = Path.Combine(dir, Web.OfflineName);
                Web.DownloadOffline(offline, downloaded);
                if (progress != null)
                    progress(-1);
                Web.Unpack(offline, exe);
#else
                ExtractPayload(exe);
#endif
                // Only now: Bloxkeep stays usable while the download runs.
                CloseRunningApp();
                var info = new ProcessStartInfo(exe, "--silent --installto \"" + target + "\"");
                info.UseShellExecute = false;
                info.WorkingDirectory = dir;
                int code;
                using (Process p = Process.Start(info))
                {
                    long expected = Math.Max(1, NeededBytes - 58L * 1024 * 1024);
                    while (!p.WaitForExit(200))
                        if (progress != null)
                        {
                            long have = SizeOf(target);
                            progress(have <= 0 ? -1 : (int)Math.Min(99, have * 100 / expected));
                        }
                    code = p.ExitCode;
                }
                if (code == 0)
                    UseOurUninstaller(target);
                return code;
            }
            finally
            {
                try { Directory.Delete(dir, true); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            }
        }

        static long SizeOf(string dir)
        {
            long total = 0;
            try
            {
                if (Directory.Exists(dir))
                    foreach (string f in Directory.EnumerateFiles(dir, "*", SearchOption.AllDirectories))
                        try { total += new FileInfo(f).Length; } catch (IOException) { }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return total;
        }

        /// <summary>Installed apps › Uninstall opens Bloxkeep's uninstaller window (Bloxkeep.exe --uninstall, since
        /// 1.1.11) instead of Velopack's bare one; the app sets this again at every start, in case an update rewrote it.
        /// An older version has no such switch: it keeps the entry it sets itself.</summary>
        static void UseOurUninstaller(string root)
        {
            string app = Path.Combine(root, "current", "Bloxkeep.exe");
            if (!File.Exists(app) || File.Exists(Path.Combine(root, "current", UninstallerName)))
                return;
            using (var k = Registry.CurrentUser.OpenSubKey(UninstallKey, true))
            {
                if (k == null)
                    return;
                k.SetValue("UninstallString", "\"" + app + "\" --uninstall");
                k.SetValue("QuietUninstallString", "\"" + app + "\" --uninstall --silent");
            }
        }

        /// <summary>
        /// Installed apps › Uninstall, or this program asked to uninstall: Bloxkeep.exe's own uninstaller (--uninstall)
        /// does it, or the BloxkeepUninstall.exe an install from before 1.1.11 has (its Bloxkeep.exe doesn't know it).
        /// </summary>
        public static int HandOverUninstall(string[] args, bool silent)
        {
            string root = Program.Arg(args, "--root") ?? RootOf(Path.GetDirectoryName(Application.ExecutablePath)) ?? ExistingInstall();
            string current = root == null ? null : Path.Combine(root, "current");
            string old = current == null ? null : Path.Combine(current, UninstallerName);
            string app = current == null ? null : Path.Combine(current, "Bloxkeep.exe");
            string line = (T.Vi ? "--lang vi" : "--lang en") + (silent ? " --silent" : "") + (Program.Has(args, "--delete-data") ? " --delete-data" : "");
            string run = old != null && File.Exists(old) ? old : app != null && File.Exists(app) ? app : null;
            if (run == null)
            {
                if (!silent)
                    Program.Message(T.S("Bloxkeep isn't installed on this PC.", "Máy này chưa cài Bloxkeep."));
                return 3;
            }
            if (run == app)
                line = "--uninstall " + line;
            try
            {
                Process.Start(new ProcessStartInfo(run, line) { UseShellExecute = false, WorkingDirectory = Path.GetTempPath() }).Dispose();
                return 0;
            }
            catch (System.ComponentModel.Win32Exception)
            {
                return 5;
            }
        }
    }

    /// <summary>The installer's colours: those of the splash screen and the app's dark theme.</summary>
    static class Theme
    {
        public static bool Day;
        public static bool Motion { get { return SystemInformation.IsMenuAnimationEnabled && !SystemInformation.HighContrast; } }
        static Color Tone(int day, int night) { return Color.FromArgb(255, Color.FromArgb(Day ? day : night)); }
        public static Color Bg { get { return Tone(0xe3edff, 0x0b1840); } }
        public static Color Footer { get { return Bg; } }
        public static Color Field { get { return Tone(0xd4e3fa, 0x233855); } }
        public static Color FieldHover { get { return Tone(0xc0d6fa, 0x36517a); } }
        public static Color Line { get { return Tone(0xadbed7, 0x3d567a); } }
        public static Color Text { get { return Tone(0x0e203b, 0xf4f8ff); } }
        public static Color Muted { get { return Tone(0x304768, 0xc2d5ee); } }
        public static Color Accent { get { return Tone(0x2757c6, 0xaac8ff); } }
        public static Color AccentHover { get { return Tone(0x1d439e, 0xd1e4ff); } }
        public static Color Ink { get { return Tone(0xffffff, 0x0d224a); } }
        public static Color Danger { get { return Tone(0xc83445, 0xe5484d); } }
        public static Color DangerHover { get { return Tone(0xac2138, 0xf25c61); } }
        public static Color DangerText { get { return Tone(0x991838, 0xffb4b6); } }
        public static Color Ok { get { return Tone(0x00865d, 0x34d399); } }

        public static GraphicsPath Round(RectangleF r, float radius)
        {
            var p = new GraphicsPath();
            float d = radius * 2;
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        public static Color Mix(Color a, Color b, float t)
        {
            return Color.FromArgb((int)(a.R + (b.R - a.R) * t), (int)(a.G + (b.G - a.G) * t), (int)(a.B + (b.B - a.B) * t));
        }
    }

    /// <summary>A rounded, flat button drawn in the theme's colours.</summary>
    sealed class ScenicPanel : Panel
    {
        public ScenicPanel() { DoubleBuffered = true; BackgroundImageLayout = ImageLayout.None; }
    }

    sealed class Btn : Control, IButtonControl
    {
        Color _fill, _hoverFill, _ink;
        bool _hover, _down;
        float _mix;
        readonly System.Windows.Forms.Timer _ease = new System.Windows.Forms.Timer { Interval = 15 };
        void Animate()
        {
            float goal = _hover || _down ? 1f : 0f;
            _mix += (goal - _mix) * .34f;
            if (!Theme.Motion || Math.Abs(_mix - goal) < .015f) { _mix = goal; _ease.Stop(); }
            else _ease.Start();
            Invalidate();
        }
        protected override void Dispose(bool disposing) { if (disposing) _ease.Dispose(); base.Dispose(disposing); }
        public DialogResult DialogResult { get; set; }

        public Btn(Color fill, Color hoverFill, Color ink)
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.ResizeRedraw | ControlStyles.Selectable | ControlStyles.StandardClick, true);
            BackColor = Color.Transparent;
            _ease.Tick += delegate { Animate(); };
            Colors(fill, hoverFill, ink);
            Cursor = Cursors.Hand;
            TabStop = true;
        }

        public void Colors(Color fill, Color hoverFill, Color ink)
        {
            _fill = fill;
            _hoverFill = hoverFill;
            _ink = ink;
            Invalidate();
        }

        public void NotifyDefault(bool value) { }

        public void PerformClick()
        {
            if (Enabled && Visible)
                OnClick(EventArgs.Empty);
        }

        protected override bool IsInputKey(Keys key) { return key == Keys.Enter || key == Keys.Space || base.IsInputKey(key); }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            if (e.KeyCode == Keys.Enter || e.KeyCode == Keys.Space)
            {
                e.Handled = true;
                PerformClick();
            }
            base.OnKeyDown(e);
        }

        protected override void OnMouseEnter(EventArgs e) { _hover = true; Animate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { _hover = _down = false; Animate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { _down = true; Invalidate(); base.OnMouseDown(e); }
        protected override void OnMouseUp(MouseEventArgs e) { _down = false; Invalidate(); base.OnMouseUp(e); }
        protected override void OnGotFocus(EventArgs e) { Invalidate(); base.OnGotFocus(e); }
        protected override void OnLostFocus(EventArgs e) { Invalidate(); base.OnLostFocus(e); }
        protected override void OnEnabledChanged(EventArgs e) { Invalidate(); base.OnEnabledChanged(e); }
        protected override void OnTextChanged(EventArgs e) { Invalidate(); base.OnTextChanged(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;

            g.SmoothingMode = SmoothingMode.AntiAlias;
            Color fill = !Enabled ? Theme.Mix(_fill, Parent != null ? Parent.BackColor : Theme.Bg, .45f) : _down ? Theme.Mix(_hoverFill, _ink, .12f) : Theme.Mix(_fill, _hoverFill, _mix);
            float radius = Height * .27f;
            using (GraphicsPath path = Theme.Round(new RectangleF(.5f, .5f, Width - 1.5f, Height - 1.5f), radius))
            using (var brush = new SolidBrush(fill))
                g.FillPath(brush, path);
            if (Focused && ShowFocusCues)
                using (GraphicsPath ring = Theme.Round(new RectangleF(1.5f, 1.5f, Width - 3.5f, Height - 3.5f), radius - 1))
                using (var pen = new Pen(Theme.Mix(_ink, fill, .35f), 1.5f))
                    g.DrawPath(pen, ring);
            TextRenderer.DrawText(g, Text, Font, ClientRectangle, Enabled ? _ink : Theme.Mix(_ink, fill, .5f), fill,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        }
    }

    /// <summary>A checkbox drawn in the theme's colours, the whole line clickable.</summary>
    sealed class Check : Control
    {
        bool _checked, _hover;
        float _amount;
        readonly System.Windows.Forms.Timer _slide = new System.Windows.Forms.Timer { Interval = 15 };
        protected override void Dispose(bool disposing) { if (disposing) _slide.Dispose(); base.Dispose(disposing); }
        public event EventHandler Changed;
        public Color Box = Theme.Accent;

        public Check()
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.ResizeRedraw | ControlStyles.Selectable | ControlStyles.StandardClick, true);
            BackColor = Color.Transparent;
            _slide.Tick += delegate {
                float to = _checked ? 1f : 0f;
                _amount += (to - _amount) * .31f;
                if (Math.Abs(to - _amount) < .01f) { _amount = to; _slide.Stop(); }
                Invalidate();
            };
            Cursor = Cursors.Hand;
            TabStop = true;
        }

        public bool Checked
        {
            get { return _checked; }
            set
            {
                if (_checked == value)
                    return;
                _checked = value;
                if (IsHandleCreated && Theme.Motion) _slide.Start(); else _amount = value ? 1 : 0;
                Invalidate();
                if (Changed != null)
                    Changed(this, EventArgs.Empty);
            }
        }

        protected override void OnClick(EventArgs e) { Focus(); Checked = !Checked; base.OnClick(e); }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            if (e.KeyCode == Keys.Space)
                Checked = !Checked;
            base.OnKeyDown(e);
        }

        protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnGotFocus(EventArgs e) { Invalidate(); base.OnGotFocus(e); }
        protected override void OnLostFocus(EventArgs e) { Invalidate(); base.OnLostFocus(e); }
        protected override void OnTextChanged(EventArgs e) { Invalidate(); base.OnTextChanged(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;

            g.SmoothingMode = SmoothingMode.AntiAlias;
            float h = Height * .72f, w = h * 1.8f, x = Width - w - 4, y = (Height - h) / 2;
            using (var path = Theme.Round(new RectangleF(x,y,w,h), h/2))
            using (var brush = new SolidBrush(Theme.Mix(Color.FromArgb(111,132,166), _hover ? Theme.AccentHover : Box, _amount)))
                g.FillPath(brush, path);
            g.FillEllipse(Brushes.White, x + h*.115f + _amount*(w-h), y+h*.115f, h*.77f,h*.77f);
            TextRenderer.DrawText(g, Text, Font, new Rectangle(0,0,(int)x - 8,Height), ForeColor,
                TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis);
            if (Focused && ShowFocusCues) ControlPaint.DrawFocusRectangle(g, ClientRectangle, ForeColor, Theme.Bg);
        }
    }

    /// <summary>The progress bar: a share filled, or a moving stripe while the length is unknown.</summary>
    sealed class Bar : Control
    {
        int _value = -1;
        float _phase, _display;
        readonly System.Windows.Forms.Timer _tick = new System.Windows.Forms.Timer();

        public Bar()
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
            BackColor = Color.Transparent;
            _tick.Interval = 20;
            _tick.Tick += delegate {
                if (_value < 0) _phase = (_phase + .014f) % 1.35f;
                else {
                    _display += (_value - _display) * .31f;
                    if (Math.Abs(_value - _display) < .1f) { _display = _value; _tick.Stop(); }
                }
                Invalidate();
            };
            if (Theme.Motion) _tick.Start(); else _phase = .5f;
        }

        /// <summary>0–100, or -1 for "working, length unknown".</summary>
        public int Value
        {
            get { return _value; }
            set
            {
                _value = value;
                if (value < 0) _display = 0;
                if (!Theme.Motion) _display = Math.Max(0, value);
                _tick.Enabled = Theme.Motion && (value < 0 || _display != value);
                Invalidate();
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
                _tick.Dispose();
            base.Dispose(disposing);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;

            g.SmoothingMode = SmoothingMode.AntiAlias;
            float r = Height / 2f;
            using (GraphicsPath track = Theme.Round(new RectangleF(0, 0, Width - 1, Height - 1), r))
            using (var b = new SolidBrush(Theme.Field))
                g.FillPath(b, track);
            RectangleF fill;
            if (_value >= 0)
                fill = new RectangleF(0, 0, (Width - 1) * _display / 100f, Height - 1);
            else
            {
                float w = Width * .3f, x = (Width + w) * _phase - w;
                fill = RectangleF.Intersect(new RectangleF(x, 0, w, Height - 1), new RectangleF(0, 0, Width - 1, Height - 1));
            }
            if (fill.Width >= 1)
                using (GraphicsPath path = Theme.Round(fill, Math.Min(r, fill.Width / 2)))
                using (var b = new SolidBrush(Theme.Accent))
                    g.FillPath(b, path);
        }
    }

    /// <summary>The installer and uninstaller window: one page at a time.</summary>
    sealed class SetupWindow : Form
    {
        public int Result = 1;
        readonly string _existing;
        readonly float _k;
        readonly Panel _body = new ScenicPanel();
        readonly Panel _footer = new ScenicPanel();
        string _page, _target, _error;
        bool _openApp = true;
        Bar _bar;
        Label _status, _sub;
        /// <summary>The web installer's Cancel, while it downloads.</summary>
        Btn _stop;
        TextBox _path;
        Label _space, _problem;
        /// <summary>Whether the failed page's setup log can say why (not when the step before Velopack failed).</summary>
        bool _logHelps = true;

        /// <summary>Drawn to a picture (--shot): nothing is watched or run.</summary>
        bool _shooting;

        void PaintLandscape()
        {
            var background = new Bitmap(ClientSize.Width, ClientSize.Height);
            string asset = Theme.Day ? "dawn.jpg" : "night.jpg";
            using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(asset))
            using (Graphics g = Graphics.FromImage(background))
            {
                g.Clear(Theme.Bg);
                if (stream != null)
                    using (var scene = Image.FromStream(stream)) g.DrawImage(scene, ClientRectangle);
                g.SmoothingMode = SmoothingMode.AntiAlias;
                var box = new Rectangle(S(36), S(126), ClientSize.Width-S(72), S(239));
                using (var path = Theme.Round(box,S(22)))
                using (var panel = new SolidBrush(Theme.Day ? Color.FromArgb(206,243,249,255) : Color.FromArgb(204,14,31,61)))
                using (var edge = new Pen(Color.FromArgb(Theme.Day ? 165 : 55,Color.White), Math.Max(1,S(1))))
                {
                    g.FillPath(panel,path);
                    g.DrawPath(edge,path);
                }
            }
            var last = _body.BackgroundImage;
            _body.BackgroundImage = background;
            if (last != null) last.Dispose();
            last = _footer.BackgroundImage;
            _footer.BackgroundImage = background.Clone(new Rectangle(0,ClientSize.Height-_footer.Height,ClientSize.Width,_footer.Height),background.PixelFormat);
            if (last != null) last.Dispose();
        }

        public SetupWindow(bool shooting, string shotPage)
        {
            // The screen's scale, read without creating the window: a window made this early ignores StartPosition
            // and opens in Windows' default corner.
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero))
                _k = g.DpiX / 96f;
            _shooting = shooting;
            Font = new Font("Segoe UI", 10.5f);
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.FixedSingle;
            // Only the close button: these windows don't maximise, and a greyed-out maximise button is just noise.
            MaximizeBox = false;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Theme.Bg;
            ForeColor = Theme.Text;
            Icon = AppIcon(S(32));
            ClientSize = new Size(S(700), S(450));
            _footer.Dock = DockStyle.Bottom;
            _footer.Height = S(79);
            _footer.BackColor = Theme.Footer;
            PaintLandscape();
            _body.Dock = DockStyle.Fill;
            _body.BackColor = Theme.Bg;
            Controls.Add(_body);
            Controls.Add(_footer);
            _existing = shooting ? (shotPage == "reinstall" ? @"D:\Bloxkeep" : null) : Ops.ExistingInstall();
            _target = _existing ?? Ops.DefaultDir;
            ShowPage("choose");
        }

        int S(float px) { return (int)Math.Round(px * _k); }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            // A dark title bar to go with the window (Windows 10 2004+ and 11; ignored elsewhere).
            ApplyCaption();
        }
        void ApplyCaption()
        {
            int caption = Theme.Day ? 0xf1bc9a : 0x40180b;
            DwmSetWindowAttribute(Handle, 35, ref caption, 4);
            int on = Theme.Day ? 0 : 1;
            if (DwmSetWindowAttribute(Handle, 20, ref on, 4) != 0)
                DwmSetWindowAttribute(Handle, 19, ref on, 4);
        }

        protected override void OnLoad(EventArgs e)
        {
            base.OnLoad(e);
            // In the middle of the screen the mouse is on (with several screens, the one the person is looking at).
            if (StartPosition == FormStartPosition.CenterScreen)
            {
                Rectangle area = Screen.FromPoint(Cursor.Position).WorkingArea;
                Location = new Point(area.Left + (area.Width - Width) / 2, area.Top + (area.Height - Height) / 2);
            }
            // Fades in once shown (OnShown); invisible until then, so no white first frame either.
            if (!_shooting && Theme.Motion)
                Opacity = 0;
        }

        /// <summary>
        /// The window coming (fading in while rising the last few pixels, slowing at the end) or going (fading out while
        /// sinking, speeding up), like Bloxkeep's own window: Windows' animation effects may be off. Going is done right
        /// there, before the window closes.
        /// </summary>
        void Fade(bool coming)
        {
            if (!Theme.Motion || !IsHandleCreated || WindowState != FormWindowState.Normal)
            {
                Opacity = coming ? 1 : Opacity;
                return;
            }
            Point home = Location;
            int drop = S(coming ? 14 : 12);
            Stopwatch clock = Stopwatch.StartNew();
            double ms = coming ? 260 : 200;
            if (!coming)
            {
                while (true)
                {
                    double t = Math.Min(1, clock.Elapsed.TotalMilliseconds / ms), k = t * t;
                    Location = new Point(home.X, home.Y + (int)Math.Round(drop * k));
                    Opacity = 1 - k;
                    if (t >= 1)
                        break;
                    Thread.Sleep(8);
                }
                Location = home;
                return;
            }
            var timer = new System.Windows.Forms.Timer();
            timer.Interval = 1;
            EventHandler step = null;
            step = delegate
            {
                double t = Math.Min(1, clock.Elapsed.TotalMilliseconds / ms), k = 1 - Math.Pow(1 - t, 3);
                if (IsDisposed)
                {
                    timer.Dispose();
                    return;
                }
                Location = new Point(home.X, home.Y + (int)Math.Round(drop * (1 - k)));
                Opacity = t >= 1 ? 1 : k;
                if (t >= 1)
                    timer.Dispose();
            };
            timer.Tick += step;
            step(null, EventArgs.Empty);
            timer.Start();
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            if (!_shooting)
            {
                Update();
                Fade(true);
            }
            if (Program.Activate != null)
                _activateWait = ThreadPool.RegisterWaitForSingleObject(Program.Activate, delegate
                {
                    try { BeginInvoke((MethodInvoker)BringUp); }
                    catch (InvalidOperationException) { } // Closing.
                }, null, Timeout.Infinite, false);
        }

        RegisteredWaitHandle _activateWait;

        void BringUp()
        {
            if (WindowState == FormWindowState.Minimized)
                WindowState = FormWindowState.Normal;
            Activate();
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            // Not while Velopack is busy: closing then would leave a half-done install.
            if (_page == "installing")
            {
                e.Cancel = true;
#if WEB
                // While downloading it can stop: the window closes once the download has (Work).
                if (_page == "installing" && Web.Cancel() && _status != null)
                {
                    _status.Text = T.S("Stopping…", "Đang dừng…");
                    if (_stop != null)
                        _stop.Enabled = false;
                }
#endif
            }
            else if (_activateWait != null)
                _activateWait.Unregister(null);
            base.OnFormClosing(e);
            if (!e.Cancel && Visible && !_shooting && e.CloseReason != CloseReason.WindowsShutDown && e.CloseReason != CloseReason.TaskManagerClosing)
                Fade(false);
        }

        [DllImport("dwmapi.dll")]
        static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

        [DllImport("dwmapi.dll")]
        static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out RECT value, int size);

        [DllImport("user32.dll")]
        static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

        [DllImport("user32.dll")]
        static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

        [StructLayout(LayoutKind.Sequential)]
        struct RECT { public int Left, Top, Right, Bottom; }

        [DllImport("user32.dll")]
        static extern bool DrawIconEx(IntPtr hdc, int x, int y, IntPtr icon, int width, int height, int step, IntPtr brush, int flags);

        /// <summary>Bloxkeep's icon at this size, from the .ico embedded by build.bat (it has every size).</summary>
        static Icon AppIcon(int size)
        {
            using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream("app.ico"))
                return s != null ? new Icon(s, size, size) : new Icon(SystemIcons.Application, size, size);
        }

        // ---- building blocks -------------------------------------------------------------------------------------

        void ShowPage(string page)
        {
            if (_page == "choose" && _problem != null && _problem.Text.Length != 0 && page == "choose") _error = _problem.Text;
            _page = page;
            Text = T.S("Bloxkeep Setup", "Cài đặt Bloxkeep");
            SuspendLayout();
            foreach (Control c in new List<Control>(Ctrls(_body)))
                c.Dispose();
            foreach (Control c in new List<Control>(Ctrls(_footer)))
                c.Dispose();
            _path = null;
            _bar = null;
            _status = _sub = _space = _problem = null;
            _stop = null;
            AcceptButton = CancelButton = null;
            switch (page)
            {
                case "reinstall": case "choose": Choose(); break;
                case "installing": Installing(); break;
                case "installed": Installed(); break;
                case "failed": Failed(); break;
            }
            ResumeLayout();
        }

        static IEnumerable<Control> Ctrls(Control parent)
        {
            foreach (Control c in parent.Controls)
                yield return c;
        }

        /// <summary>The top of every page: an icon, the title and a line under it, and the language switch.</summary>
        void Header(string icon, string title, string sub, bool language)
        {
            var pic = new PictureBox();
            pic.SetBounds(S(38), S(42), S(44), S(44));
            pic.Image = icon == "logo" ? Logo(S(44)) : Mark(S(44), icon);
            pic.Disposed += delegate { if (pic.Image != null) pic.Image.Dispose(); };
            Add(pic);
            Add(new Label { Text = title, Font = new Font("Segoe UI", 21.75f, FontStyle.Bold), ForeColor = Theme.Text, AutoSize = true, Location = new Point(S(93), S(37)) });
            _sub = new Label { Text = sub, ForeColor = Theme.Text, AutoEllipsis = true, Bounds = new Rectangle(S(97), S(81), S(532), S(24)) };
            Add(_sub);
            if (!language) return;
            var theme = new Btn(Theme.Field, Theme.FieldHover, Theme.Text) { Text = Theme.Day ? "☀" : "☾", AccessibleName = T.S("Light or dark theme","Giao diện sáng hoặc tối"),
                Font = new Font("Segoe UI Symbol", 15f), Bounds = new Rectangle(S(629),S(18),S(35),S(35)) };
            theme.Click += delegate {
                Theme.Day = !Theme.Day;
                BackColor = Theme.Bg;
                ApplyCaption();
                PaintLandscape();
                ShowPage(_page);
            };
            Add(theme);
            var lang = new LinkLabel { Text = T.Vi ? "English" : "Tiếng Việt", AutoSize = true, LinkBehavior = LinkBehavior.HoverUnderline };
            lang.LinkColor = lang.VisitedLinkColor = Theme.Text;
            lang.ActiveLinkColor = Theme.Accent;
            lang.LinkClicked += delegate { T.Vi = !T.Vi; ShowPage(_page); };
            Add(lang);
            lang.Location = new Point(ClientSize.Width - S(85) - lang.PreferredWidth, S(25));
        }

        Label Para(string text, int y, Color color)
        {
            var l = new Label { Text = text, ForeColor = color, AutoSize = true, MaximumSize = new Size(ClientSize.Width - S(116), 0), Location = new Point(S(58), y) };
            Add(l);
            return l;
        }

        void Add(Control c)
        {
            if (c is Label || c is PictureBox) c.BackColor = Color.Transparent;
            _body.Controls.Add(c);
        }

        Btn Button(string text, bool primary, EventHandler click)
        {
            var b = primary ? new Btn(Theme.Accent, Theme.AccentHover, Theme.Ink) : new Btn(Theme.Field, Theme.FieldHover, Theme.Text);
            b.Text = text;
            b.Font = new Font("Segoe UI Semibold", 10.5f);
            b.Size = new Size(Math.Max(S(120), TextRenderer.MeasureText(text, b.Font).Width + S(36)), S(43));
            b.Click += click;
            int right = ClientSize.Width - S(36);
            if (primary)
                foreach (Control c in _footer.Controls) c.Left -= b.Width + S(12);
            else
                foreach (Control c in _footer.Controls) right = Math.Min(right,c.Left - S(12));
            b.Location = new Point(right - b.Width, (_footer.Height - b.Height) / 2);
            _footer.Controls.Add(b);
            if (primary)
                AcceptButton = b;
            return b;
        }

        Bitmap Logo(int size)
        {
            // Drawn by Windows itself: .NET Framework's own icon drawing fails on the .ico's PNG-compressed sizes.
            var bmp = new Bitmap(size, size);
            using (Icon icon = AppIcon(size))
            using (Graphics g = Graphics.FromImage(bmp))
            {
                g.Clear(Color.Transparent);
                IntPtr hdc = g.GetHdc();
                try { DrawIconEx(hdc, 0, 0, icon.Handle, size, size, 0, IntPtr.Zero, 3); }
                finally { g.ReleaseHdc(hdc); }
            }
            return bmp;
        }

        /// <summary>A round "done" tick or "problem" mark.</summary>
        static Bitmap Mark(int size, string kind)
        {
            var bmp = new Bitmap(size, size);
            using (Graphics g = Graphics.FromImage(bmp))
            {
                g.Clear(Color.Transparent);
                g.SmoothingMode = SmoothingMode.AntiAlias;
                Color c = kind == "ok" ? Theme.Ok : Theme.Danger;
                using (var b = new SolidBrush(Color.FromArgb(40, c)))
                    g.FillEllipse(b, 1, 1, size - 3, size - 3);
                using (var pen = new Pen(c, size * .07f))
                {
                    pen.StartCap = pen.EndCap = LineCap.Round;
                    pen.LineJoin = LineJoin.Round;
                    g.DrawEllipse(pen, size * .06f, size * .06f, size * .86f, size * .86f);
                    if (kind == "ok")
                        g.DrawLines(pen, new[] { new PointF(size * .3f, size * .52f), new PointF(size * .44f, size * .65f), new PointF(size * .7f, size * .37f) });
                    else
                    {
                        g.DrawLine(pen, size * .49f, size * .3f, size * .49f, size * .55f);
                        g.DrawLine(pen, size * .49f, size * .69f, size * .49f, size * .7f);
                    }
                }
            }
            return bmp;
        }

        static string VersionLine
        {
            get
            {
                // The web installer's before GitHub has said which version is the newest.
                return Ops.Version.Length == 0 ? T.S("Newest version", "Phiên bản mới nhất") : T.S("Version ", "Phiên bản ") + Ops.Version;
            }
        }

        // ---- installer pages -------------------------------------------------------------------------------------

        void Choose()
        {
            bool again = _existing != null;
            Header("logo", again ? T.S("Reinstall Bloxkeep", "Cài lại Bloxkeep") : T.S("Install Bloxkeep", "Cài đặt Bloxkeep"),
                T.S("Roblox account manager", "Quản lý tài khoản Roblox") + " · " + VersionLine, true);
            Add(new Label { Text = T.S("Install location", "Thư mục cài đặt"), Font = new Font("Segoe UI Semibold", 11f), ForeColor = Theme.Text, AutoSize = true, Location = new Point(S(57), S(146)) });
            var field = new Panel { BackColor = Theme.Field, Bounds = new Rectangle(S(58), S(177), S(again ? 584 : 462), S(42)), Padding = new Padding(S(12), S(10), S(10), 0) };
            using (var outline = Theme.Round(field.ClientRectangle,S(10))) field.Region = new Region(outline);
            _path = new TextBox { BorderStyle = BorderStyle.None, BackColor = Theme.Field, ForeColor = Theme.Text, Dock = DockStyle.Fill, Text = _target, ReadOnly = again, AccessibleName = T.S("Install location", "Thư mục cài đặt") };
            field.Controls.Add(_path);
            Add(field);
            if (!again)
            {
                var browse = new Btn(Theme.Field, Theme.FieldHover, Theme.Text) { Text = T.S("Change…", "Thay đổi…"), Bounds = new Rectangle(S(532), S(177), S(110), S(42)) };
                browse.Font = new Font("Segoe UI Semibold", 10.5f);
                browse.Click += delegate { Browse(); };
                Add(browse);
            }
            _space = Para("", S(228), Theme.Muted);
            Para(again ? T.S("Reinstalling repairs the app and keeps your accounts and settings.",
                "Cài lại để sửa ứng dụng. Tài khoản và cài đặt vẫn được giữ lại.") :
                T.S("Choose any drive. Accounts and settings are stored separately in AppData.",
                "Bạn có thể chọn ổ đĩa khác. Tài khoản và cài đặt được lưu riêng trong AppData."), S(261), Theme.Text);
            var launch = new Check { Text = T.S("Open Bloxkeep after setup", "Mở Bloxkeep sau khi cài"), Checked = _openApp,
                Font = new Font("Segoe UI Semibold", 11f), ForeColor = Theme.Text, Bounds = new Rectangle(S(58),S(307),S(584),S(36)) };
            launch.Changed += delegate { _openApp = launch.Checked; };
            Add(launch);
            _problem = Para(_error ?? "", S(303), Theme.DangerText);
            launch.Visible = _problem.Text.Length == 0;
            _problem.TextChanged += delegate { if (!launch.IsDisposed) launch.Visible = _problem.Text.Length == 0; };
            _error = null;
            _path.TextChanged += delegate { _target = _path.Text; ShowSpace(); _problem.Text = ""; };
            ShowSpace();

            CancelButton = Button(T.S("Cancel", "Hủy"), false, delegate { Close(); });
            Button(again ? T.S("Reinstall", "Cài lại") : T.S("Install", "Cài đặt"), true, delegate { Install(); });
#if WEB
            if (Ops.Version.Length == 0 && !_shooting)
                FindNewest();
#endif
        }

#if WEB
        /// <summary>Asks GitHub for the newest version meanwhile, for the line under the title and the space needed.</summary>
        void FindNewest()
        {
            var worker = new Thread(delegate ()
            {
                try { Web.Latest(); }
                catch (IOException) { return; } // installing says why
                OnWindow(delegate
                {
                    if (_page == "choose" && _sub != null)
                    {
                        _sub.Text = T.S("Roblox account manager", "Quản lý tài khoản Roblox") + " · " + VersionLine;
                        ShowSpace();
                    }
                });
            });
            worker.IsBackground = true;
            worker.Start();
        }
#endif

        void ShowSpace()
        {
            if (_space != null && _path != null)
                _space.Text = string.Format(T.S("Needs about {0}.", "Cần khoảng {0}."), Ops.Size(Ops.NeededBytes)) + " " + Ops.FreeOn(_path.Text);
        }

        void Browse()
        {
            // The nearest folder that exists, from whatever is typed (quotes from "Copy as path", a broken path).
            string start = _path.Text.Trim().Trim('"');
            try
            {
                while (!string.IsNullOrEmpty(start) && !Directory.Exists(start))
                    start = Path.GetDirectoryName(start);
            }
            catch (Exception ex)
            {
                if (!(ex is ArgumentException || ex is PathTooLongException))
                    throw;
                start = null;
            }
            string picked = FolderPicker.Pick(this, T.S("Choose where to install Bloxkeep", "Chọn nơi cài Bloxkeep"), start);
            if (picked != null)
                _path.Text = Ops.ProgramFolderIn(picked);
        }

        void Install()
        {
            string chosen = _path.Text;
            // Typed or pasted, like picked with Browse: the program gets a folder of its own in there (see ProgramFolderIn).
            if (_existing == null && !string.IsNullOrWhiteSpace(chosen))
            {
                try
                {
                    if (Path.IsPathRooted(chosen.Trim().Trim('"')))
                        chosen = Ops.ProgramFolderIn(chosen);
                }
                catch (Exception ex)
                {
                    if (!(ex is ArgumentException || ex is NotSupportedException || ex is IOException || ex is UnauthorizedAccessException))
                        throw;
                }
            }
            string error = Ops.Check(chosen, _existing);
            if (error != null)
            {
                _problem.Text = error;
                return;
            }
            if (chosen != _path.Text)
                _path.Text = chosen;
            if (Ops.AppRunning() && !Prompt.Ask(this,
                    T.S("Bloxkeep is running. Setup will close it first.", "Bloxkeep đang chạy. Bộ cài sẽ đóng nó trước."),
                    T.S("Close and install", "Đóng và cài đặt"), T.S("Cancel", "Hủy")))
                return;
            string target = Ops.Full(_path.Text);
            _target = target;
            ShowPage("installing");
            Work(delegate
            {
                return Ops.Install(target, delegate (int percent) { OnWindow(delegate { Progress(percent); }); },
                    delegate (long have, long total) { OnWindow(delegate { Downloaded(have, total); }); });
            }, delegate (int code)
            {
                if (code == 0)
                    ShowPage("installed");
                else
                {
                    _error = string.Format(T.S("The installer stopped with code {0}. The setup log below says why. If Bloxkeep was open, close it and try again.",
                        "Trình cài dừng lại với mã {0}. Nhật ký cài đặt bên dưới ghi lý do. Nếu Bloxkeep đang mở, hãy đóng nó rồi thử lại."), code);
                    ShowPage("failed");
                }
            });
        }

        void Installing()
        {
            Header("logo", T.S("Installing Bloxkeep", "Đang cài Bloxkeep"), _target, false);
#if WEB
            _status = Para(T.S("Connecting to GitHub…", "Đang kết nối GitHub…"), S(165), Theme.Text);
#else
            _status = Para(T.S("Getting ready…", "Đang chuẩn bị…"), S(165), Theme.Text);
#endif
            _bar = new Bar { Bounds = new Rectangle(S(58), S(205), ClientSize.Width - S(116), S(9)), Value = -1 };
            Add(_bar);
#if WEB
            Para(T.S("Setup downloads Bloxkeep from GitHub and installs WebView2 if needed.",
                "Trình cài tải Bloxkeep từ GitHub và cài thêm WebView2 nếu máy chưa có."), S(239), Theme.Muted);
            // Only while downloading (Progress hides it): the install itself can't be stopped halfway.
            _stop = Button(T.S("Cancel", "Hủy"), false, delegate { Close(); });
            CancelButton = _stop;
#else
            Para(T.S("This takes a few seconds. Microsoft Edge WebView2 is installed first if this PC lacks it, which takes longer.",
                "Việc này mất vài giây. Nếu máy chưa có Microsoft Edge WebView2 thì nó được cài trước, sẽ lâu hơn một chút."), S(239), Theme.Muted);
#endif
        }

        void Downloaded(long have, long total)
        {
            if (_bar == null || _status == null || _status.Text == T.S("Stopping…", "Đang dừng…"))
                return;
            _bar.Value = total > 0 ? (int)Math.Min(100, have * 100 / total) : -1;
            string name = Ops.Version.Length > 0 ? "Bloxkeep " + Ops.Version : "Bloxkeep";
            string mb = (have / 1048576.0).ToString("0.0", CultureInfo.CurrentCulture);
            _status.Text = total > 0
                ? string.Format(T.S("Downloading {0}… {1} of {2} MB", "Đang tải {0}… {1} / {2} MB"), name, mb, (total / 1048576.0).ToString("0.0", CultureInfo.CurrentCulture))
                : string.Format(T.S("Downloading {0}… {1} MB", "Đang tải {0}… {1} MB"), name, mb);
        }

        void Progress(int percent)
        {
            if (_bar == null || _status == null)
                return;
            if (_stop != null)
            {
                _stop.Visible = false;
                CancelButton = null;
            }
            _bar.Value = percent;
            _status.Text = percent < 0 ? T.S("Getting ready…", "Đang chuẩn bị…") : string.Format(T.S("Copying files… {0}%", "Đang chép file… {0}%"), percent);
        }

        void Installed()
        {
            Header("ok", T.S("Bloxkeep is installed", "Đã cài xong Bloxkeep"), _target, true);
            Para(T.S("Open it from the shortcut on your Desktop or in the Start menu. It keeps itself up to date.",
                "Mở bằng shortcut trên Desktop hoặc trong Start menu. App tự cập nhật."), S(163), Theme.Text);
            var open = new Check { Text = T.S("Open Bloxkeep now", "Mở Bloxkeep ngay"), ForeColor = Theme.Text, Bounds = new Rectangle(S(58), S(245), S(584), S(36)) };
            open.Checked = _openApp;
            open.Changed += delegate { _openApp = open.Checked; };
            Add(open);
            Button(T.S("Finish", "Xong"), true, delegate
            {
                Result = 0;
                if (_openApp)
                    try { Process.Start(new ProcessStartInfo(Path.Combine(_target, "Bloxkeep.exe")) { WorkingDirectory = _target }).Dispose(); }
                    catch (System.ComponentModel.Win32Exception) { }
                Close();
            });
        }

        void Failed()
        {
            Header("problem", T.S("Setup didn't finish", "Cài đặt chưa xong"), _target, true);
            var text = Para(_error ?? "", S(163), Theme.Text);
            if (_logHelps)
            {
                var log = new LinkLabel { Text = T.S("Open the setup log", "Mở nhật ký cài đặt"), AutoSize = true, LinkBehavior = LinkBehavior.HoverUnderline, Location = new Point(S(58), text.Bottom + S(14)) };
                log.LinkColor = log.VisitedLinkColor = Theme.Accent;
                log.ActiveLinkColor = Theme.AccentHover;
                log.LinkClicked += delegate
                {
                    try { Process.Start(new ProcessStartInfo("notepad.exe", "\"" + Ops.VelopackLog + "\"")).Dispose(); }
                    catch (System.ComponentModel.Win32Exception) { }
                };
                Add(log);
                Para(Ops.VelopackLog, log.Bottom + S(6), Theme.Muted);
            }
            CancelButton = Button(T.S("Close", "Đóng"), false, delegate { Close(); });
            Button(T.S("Try again", "Thử lại"), true, delegate { _error = null; _logHelps = true; ShowPage("choose"); });
        }

        void OnWindow(MethodInvoker action)
        {
            try { BeginInvoke(action); }
            catch (InvalidOperationException) { } // already closed by the person
        }

        /// <summary>Runs <paramref name="job"/> off the window's thread, then <paramref name="done"/> on it.</summary>
        void Work(Func<int> job, Action<int> done)
        {
            var worker = new Thread(delegate ()
            {
                int code;
                try { code = job(); }
                catch (OperationCanceledException)
                {
                    // The web installer's download, stopped by closing the window: close it now.
                    OnWindow(delegate { _page = null; Close(); });
                    return;
                }
                catch (Exception ex)
                {
                    OnWindow(delegate { _error = ex.Message; _logHelps = false; ShowPage("failed"); });
                    return;
                }
                OnWindow(delegate { done(code); });
            });
            worker.IsBackground = true;
            worker.Start();
        }

        /// <summary>Saves a page as a PNG (checking the layout, and the README's pictures).</summary>
        public int SaveShot(string path, string page)
        {
            _shooting = true;
            if (page == "installing")
            {
                _target = @"D:\Bloxkeep";
                ShowPage(page);
                Progress(62);
            }
            else if (page == "downloading")
            {
                _target = @"D:\Bloxkeep";
                ShowPage("installing");
                Downloaded(23 * 1048576L + 400000, 60243968);
            }
            else if (page == "picked")
            {
                _target = Ops.ProgramFolderIn(@"D:\");
                ShowPage("choose");
            }
            else if (page != null)
            {
                _target = @"D:\Bloxkeep";
                _error = page == "failed" ? string.Format(T.S("The installer stopped with code {0}. The setup log below says why. If Bloxkeep was open, close it and try again.",
                    "Trình cài dừng lại với mã {0}. Nhật ký cài đặt bên dưới ghi lý do. Nếu Bloxkeep đang mở, hãy đóng nó rồi thử lại."), 1) : null;
                ShowPage(page);
            }
            StartPosition = FormStartPosition.Manual;
            Location = new Point(-20000, -20000);
            ShowInTaskbar = false;
            Show();
            for (int i = 0; i < 6; i++)
            {
                Application.DoEvents();
                Thread.Sleep(50);
            }
            Refresh(); // every control drawn before the picture
            Application.DoEvents();
            // As Windows draws it (its own title bar and buttons, dark), cut to the visible frame: DrawToBitmap
            // would paint an old-style frame of its own.
            RECT whole, visible;
            GetWindowRect(Handle, out whole);
            if (DwmGetWindowAttribute(Handle, 9, out visible, Marshal.SizeOf(typeof(RECT))) != 0) // DWMWA_EXTENDED_FRAME_BOUNDS
                visible = whole;
            using (var full = new Bitmap(whole.Right - whole.Left, whole.Bottom - whole.Top))
            {
                using (Graphics g = Graphics.FromImage(full))
                {
                    IntPtr hdc = g.GetHdc();
                    try { PrintWindow(Handle, hdc, 2); } // PW_RENDERFULLCONTENT
                    finally { g.ReleaseHdc(hdc); }
                }
                var crop = new Rectangle(visible.Left - whole.Left, visible.Top - whole.Top, visible.Right - visible.Left, visible.Bottom - visible.Top);
                using (Bitmap cut = full.Clone(crop, full.PixelFormat))
                    cut.Save(path, System.Drawing.Imaging.ImageFormat.Png);
            }
            _page = null;
            Close();
            return 0;
        }
    }

    /// <summary>A notice or question in the installer's own style (Windows' message box looked out of place).</summary>
    sealed class Prompt : Form
    {
        bool _yes;
        readonly float _k;

        Prompt(string text, string yes, string no, bool owned)
        {
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero))
                _k = g.DpiX / 96f;
            Text = "Bloxkeep";
            Font = new Font("Segoe UI", 9.75f);
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MinimizeBox = MaximizeBox = false;
            ShowIcon = false;
            ShowInTaskbar = !owned;
            StartPosition = owned ? FormStartPosition.CenterParent : FormStartPosition.CenterScreen;
            BackColor = Theme.Bg;
            ForeColor = Theme.Text;
            KeyPreview = true;
            int width = S(440), pad = S(24);
            var label = new Label { Text = text, ForeColor = Theme.Text, AutoSize = true, MaximumSize = new Size(width - 2 * pad, 0), Location = new Point(pad, pad) };
            Controls.Add(label);
            int y = label.Bottom + S(22), right = width - pad;
            Btn cancel = null;
            if (no != null)
            {
                cancel = MakeButton(no, false, right, y, delegate { _yes = false; Close(); });
                right = cancel.Left - S(10);
            }
            Btn ok = MakeButton(yes, true, right, y, delegate { _yes = true; Close(); });
            AcceptButton = ok;
            CancelButton = cancel ?? ok;
            ClientSize = new Size(width, y + S(36) + pad);
            Shown += delegate { ok.Focus(); };
        }

        int S(float px) { return (int)Math.Round(px * _k); }

        Btn MakeButton(string text, bool primary, int right, int y, EventHandler click)
        {
            var b = primary ? new Btn(Theme.Accent, Theme.AccentHover, Theme.Ink) : new Btn(Theme.Field, Theme.FieldHover, Theme.Text);
            b.Text = text;
            b.Font = new Font("Segoe UI Semibold", 9.75f);
            int w = Math.Max(S(96), TextRenderer.MeasureText(text, b.Font).Width + S(32));
            b.Bounds = new Rectangle(right - w, y, w, S(36));
            b.Click += click;
            Controls.Add(b);
            return b;
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            int on = Theme.Day ? 0 : 1;
            if (DwmSetWindowAttribute(Handle, 20, ref on, 4) != 0)
                DwmSetWindowAttribute(Handle, 19, ref on, 4);
        }

        [DllImport("dwmapi.dll")]
        static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

        /// <summary>True for the main button; false for the other one, Esc or the X.</summary>
        public static bool Ask(IWin32Window owner, string text, string yes, string no)
        {
            using (var prompt = new Prompt(text, yes, no, owner != null))
            {
                prompt.ShowDialog(owner);
                return prompt._yes;
            }
        }
    }

    /// <summary>Windows' own folder picker (the modern one), with the old tree dialog as a fallback.</summary>
    static class FolderPicker
    {
        public static string Pick(IWin32Window owner, string title, string start)
        {
            try
            {
                var dialog = (IFileOpenDialog)new FileOpenDialogRCW();
                try
                {
                    uint options;
                    dialog.GetOptions(out options);
                    dialog.SetOptions(options | 0x20 | 0x40 | 0x800); // FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST
                    dialog.SetTitle(title);
                    if (!string.IsNullOrEmpty(start))
                    {
                        IShellItem folder;
                        if (SHCreateItemFromParsingName(start, IntPtr.Zero, typeof(IShellItem).GUID, out folder) == 0)
                            dialog.SetFolder(folder);
                    }
                    if (dialog.Show(owner.Handle) != 0)
                        return null; // Cancelled.
                    IShellItem result;
                    dialog.GetResult(out result);
                    string path;
                    result.GetDisplayName(0x80058000, out path); // SIGDN_FILESYSPATH
                    return path;
                }
                finally
                {
                    Marshal.ReleaseComObject(dialog);
                }
            }
            catch (COMException)
            {
                using (var old = new FolderBrowserDialog())
                {
                    old.Description = title;
                    old.SelectedPath = start ?? "";
                    return old.ShowDialog(owner) == DialogResult.OK ? old.SelectedPath : null;
                }
            }
        }

        [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
        static extern int SHCreateItemFromParsingName(string path, IntPtr pbc, [MarshalAs(UnmanagedType.LPStruct)] Guid riid, out IShellItem item);

        [ComImport, Guid("DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7")]
        class FileOpenDialogRCW { }

        // Only the methods up to GetResult are declared; their order must match the COM vtable.
        [ComImport, Guid("d57c7288-d4ad-4768-be02-9d969532d960"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        interface IFileOpenDialog
        {
            [PreserveSig] int Show(IntPtr parent);
            void SetFileTypes(uint count, IntPtr specs);
            void SetFileTypeIndex(uint index);
            void GetFileTypeIndex(out uint index);
            void Advise(IntPtr events, out uint cookie);
            void Unadvise(uint cookie);
            void SetOptions(uint options);
            void GetOptions(out uint options);
            void SetDefaultFolder(IShellItem item);
            void SetFolder(IShellItem item);
            void GetFolder(out IShellItem item);
            void GetCurrentSelection(out IShellItem item);
            void SetFileName([MarshalAs(UnmanagedType.LPWStr)] string name);
            void GetFileName([MarshalAs(UnmanagedType.LPWStr)] out string name);
            void SetTitle([MarshalAs(UnmanagedType.LPWStr)] string title);
            void SetOkButtonLabel([MarshalAs(UnmanagedType.LPWStr)] string text);
            void SetFileNameLabel([MarshalAs(UnmanagedType.LPWStr)] string text);
            void GetResult(out IShellItem item);
        }

        [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        interface IShellItem
        {
            void BindToHandler(IntPtr pbc, ref Guid bhid, ref Guid riid, out IntPtr ppv);
            void GetParent(out IShellItem parent);
            void GetDisplayName(uint sigdn, [MarshalAs(UnmanagedType.LPWStr)] out string name);
            void GetAttributes(uint mask, out uint attributes);
            void Compare(IShellItem other, uint hint, out int order);
        }
    }
}
