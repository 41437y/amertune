// ============================================================================
// Report.cs - après la partie : le jeu s'est-il arrêté sur une erreur ? Si oui, un
// rapport à envoyer, que le joueur envoie lui-même. Rien ne part tout seul.
//
//  - PlayLogs : les journaux des 10 dernières parties de chaque mode, datés, sans dépasser une place donnée ;
//  - RunEnd : comment la dernière partie s'est finie, d'après son journal ;
//  - AfterGame : « AmertuneLauncher.exe --fin <code> », lancé par le .cmd à la fermeture du jeu ;
//  - Scrub : enlève le nom Windows, celui du PC et les dossiers personnels ;
//  - Report : le zip posé sur le Bureau, et le formulaire GitHub prérempli ;
//  - CrashDialog, ReportDialog : les deux fenêtres.
//
// Licence : GNU GPL v3 ou ultérieure.
// ============================================================================
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace Amertune
{
    /// Les journaux des parties, dans logs\. Celui de la dernière garde un nom fixe ; les précédents portent la date de leur fin.
    static class PlayLogs
    {
        /// Parties gardées de chaque sorte, la dernière comprise, et place que les précédentes peuvent prendre en tout.
        public const int Kept = 10;
        public const long Room = 100L << 20;
        /// Le .cmd ne sait pas dater : il numérote (play-1 à play-4), et le lanceur date ensuite.
        private const int Numbered = 5;

        public sealed class Kind
        {
            /// Le journal en cours, le début des noms datés, et ce qui attend une date sans être le journal en cours.
            public string Current, Dated;
            public Regex Waiting;
            public bool IsDated(string name) { return Regex.IsMatch(name, "^" + Dated + @"\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d(?:-\d+)?\.log$", RegexOptions.IgnoreCase); }
        }

        private static Kind Make(string current, string dated, string waiting) { return new Kind { Current = current, Dated = dated, Waiting = new Regex(waiting, RegexOptions.IgnoreCase) }; }

        public static readonly Kind Classic = Make("play.log", "play-", @"^play-\d\.log$");
        /// Ce que le programme natif dit au lanceur, et le journal de la partie. (Relancé depuis le jeu, il en ouvre un autre : « -again2 ».)
        public static readonly Kind NativeRun = Make("natif.log", "natif-", @"^natif-1\.log$");
        public static readonly Kind NativeGame = Make("natif-jeu-native.log", "natif-jeu-", @"^natif-jeu(?:-native-again\d+|-again\d+-native)\.log$");
        private static readonly Kind[] All = { Classic, NativeRun, NativeGame };

        private static string Dir(string root) { return System.IO.Path.Combine(root, "logs"); }
        public static string Last(string root, Kind kind) { return System.IO.Path.Combine(Dir(root), kind.Current); }

        private static IEnumerable<FileInfo> Files(string root, Func<string, bool> which)
        {
            DirectoryInfo dir = new DirectoryInfo(Dir(root));
            return dir.Exists ? dir.GetFiles("*.log").Where(f => which(f.Name)).OrderByDescending(f => f.LastWriteTimeUtc).ToList() : new List<FileInfo>();
        }

        private static bool IsOpen(Kind kind, string name) { return name.Equals(kind.Current, StringComparison.OrdinalIgnoreCase) || kind.Waiting.IsMatch(name); }

        /// Celui de la partie lancée à `start` ; null si elle n'en a pas écrit (jamais celui d'une partie d'avant).
        public static string Since(string root, Kind kind, DateTime start)
        {
            try { return Files(root, n => IsOpen(kind, n)).Where(f => f.LastWriteTimeUtc >= start.ToUniversalTime()).Select(f => f.FullName).FirstOrDefault(); }
            catch (IOException) { return null; }
            catch (UnauthorizedAccessException) { return null; }
        }

        /// Les `count` derniers journaux, le plus récent d'abord.
        public static List<string> Recent(string root, Kind kind, int count)
        {
            try { return Files(root, n => IsOpen(kind, n) || kind.IsDated(n)).Take(count).Select(f => f.FullName).ToList(); }
            catch (IOException) { return new List<string>(); }
            catch (UnauthorizedAccessException) { return new List<string>(); }
        }

        /// Avant un lancement : le journal de la partie précédente est mis de côté.
        public static void Rotate(string root, params Kind[] kinds)
        {
            foreach (Kind kind in kinds) Date(root, kind, n => IsOpen(kind, n));
            Tidy(root);
        }

        /// Date ce que le .cmd et les versions précédentes ont numéroté, puis enlève les plus vieux. Ne touche ni aux
        /// journaux en cours, ni à un fichier d'un autre nom.
        public static void Tidy(string root)
        {
            // (Pas ceux du natif relancé : une partie y écrit peut-être.)
            foreach (Kind kind in new[] { Classic, NativeRun }) Date(root, kind, n => kind.Waiting.IsMatch(n));
            try
            {
                List<FileInfo> kept = new List<FileInfo>(), newest = new List<FileInfo>();
                foreach (Kind kind in All)
                {
                    List<FileInfo> old = Files(root, kind.IsDated).ToList();
                    foreach (FileInfo f in old.Skip(Kept - 1)) Delete(f);
                    kept.AddRange(old.Take(Kept - 1));
                    newest.AddRange(old.Take(1));
                }
                // Trop de place : le plus vieux d'abord, mais jamais le dernier de sa sorte.
                long size = kept.Sum(f => f.Length);
                foreach (FileInfo f in kept.OrderBy(f => f.LastWriteTimeUtc))
                {
                    if (size <= Room) break;
                    if (!newest.Contains(f) && Delete(f)) size -= f.Length;
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        private static bool Delete(FileInfo f)
        {
            try { File.Delete(f.FullName); return true; }
            catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
        }

        private static void Date(string root, Kind kind, Func<string, bool> which)
        {
            try
            {
                foreach (FileInfo f in Files(root, which))
                {
                    string name = System.IO.Path.Combine(Dir(root), kind.Dated + f.LastWriteTime.ToString("yyyy-MM-dd_HH-mm-ss", CultureInfo.InvariantCulture)), to = name + ".log";
                    for (int n = 2; File.Exists(to); n++) to = name + "-" + n.ToString(CultureInfo.InvariantCulture) + ".log";
                    try { File.Move(f.FullName, to); }
                    catch (IOException) { } // encore ouvert : la prochaine fois
                    catch (UnauthorizedAccessException) { }
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        /// La mise de côté dans un .cmd. Sans bloc entre parenthèses : un dossier « (x86) » le couperait.
        public static IEnumerable<string> RotateLines()
        {
            for (int age = Numbered - 1; age > 0; age--)
            {
                string from = "%ROOT%logs\\play" + (age == 1 ? "" : "-" + (age - 1).ToString(CultureInfo.InvariantCulture)) + ".log";
                yield return "if exist \"" + from + "\" move /y \"" + from + "\" \"%ROOT%logs\\play-" + age.ToString(CultureInfo.InvariantCulture) + ".log\" >nul 2>&1";
            }
        }
    }

    // ------------------------------------------------------------------------
    // Comment la partie s'est finie. Le journal fait foi : le code de sortie seul ne
    // prouve rien (1 : fermeture lente ou Gestionnaire des tâches).
    // ------------------------------------------------------------------------
    sealed class RunEnd
    {
        public enum Kind { Fine, Crash, Unsupported }

        public Kind How = Kind.Fine;
        /// En clair, vide si elle n'est pas connue.
        public string Cause = "";
        /// La ligne du journal qui le dit.
        public string Line = "";
        public DateTime? Start, End;
        public int? Code;
        public bool Relaunched;

        private static readonly Regex Colors = new Regex("\x1b\\[[0-9;]*m", RegexOptions.Compiled);
        private static readonly Regex Stamp = new Regex(@"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.\d+)?Z", RegexOptions.Compiled);
        // Ce que le jeu écrit quand il ne peut pas continuer (crash.rs, d3d12x.rs, kernel.rs, larp-hle\lib.rs).
        private static readonly Regex Fatal = new Regex(@"larp: (?:host GPU failure|unhandled exception)|host abort \(the process exits|returned on thread .+ with no call of it pending|the game gave up, at", RegexOptions.Compiled);
        // Une panique d'un fil peut laisser le jeu continuer : elle ne compte qu'avec un code d'erreur.
        private static readonly Regex Panic = new Regex(@"larp: panic on thread|^thread '.*' (?:\(\d+\) )?panicked at|^memory allocation of \d+ bytes failed", RegexOptions.Compiled);
        private static readonly Regex Refused = new Regex("host device: unsupported GPU", RegexOptions.Compiled);

        /// Les codes que Windows donne à un programme tombé en erreur. Ni 1, ni la fenêtre noire
        /// fermée à la main (0xC000013A), ni un jeu gelé que Windows ferme (0xCFFFFFFF).
        private static readonly uint[] CrashCodes = { 0xC0000005, 0xC000001D, 0xC0000094, 0xC0000096, 0xC00000FD, 0xC0000374, 0xC0000409, 0x80000003, 0xE06D7363, 0x887A0005 };
        private const int UnsupportedCard = 78, RustPanic = 101, Abort = 3;

        private static bool IsCrash(int? code) { return code.HasValue && (Array.IndexOf(CrashCodes, unchecked((uint)code.Value)) >= 0 || code == RustPanic || code == Abort); }

        public TimeSpan? Length { get { return Start.HasValue && End.HasValue && End >= Start ? End - Start : null; } }

        public static RunEnd Read(string root, int? code)
        {
            return Read(PlayLogs.Last(root, PlayLogs.Classic), CrashLogs(System.IO.Path.Combine(root, "data")), code);
        }

        public static RunEnd Read(string log, IEnumerable<string> crashLogs, int? code)
        {
            RunEnd end = new RunEnd { Code = code };
            if (log == null || !File.Exists(log)) return end;
            string fatal = null, panic = null, refused = null;
            bool clean = false;
            using (FileStream fs = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (StreamReader r = new StreamReader(fs, Encoding.UTF8))
            {
                string raw;
                while ((raw = r.ReadLine()) != null)
                {
                    string line = raw.IndexOf('\x1b') < 0 ? raw : Colors.Replace(raw, "");
                    Match m = Stamp.Match(line);
                    if (m.Success)
                    {
                        DateTime at = DateTime.ParseExact(m.Groups[1].Value, "yyyy-MM-dd'T'HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal);
                        if (end.Start == null) end.Start = at;
                        end.End = at;
                    }
                    if (line.IndexOf("relaunch: started", StringComparison.Ordinal) >= 0)
                    {
                        // Le jeu s'est relancé lui-même : la suite du journal est celle du nouveau.
                        end.Relaunched = true;
                        fatal = panic = refused = null;
                        clean = false;
                    }
                    else if (line.IndexOf("title: ending (suspended)", StringComparison.Ordinal) >= 0
                        || line.IndexOf("the game ends: ", StringComparison.Ordinal) >= 0 || line.IndexOf("the game ends itself (0)", StringComparison.Ordinal) >= 0 // le natif
                        || (line.IndexOf("title: exits", StringComparison.Ordinal) >= 0 && Regex.IsMatch(line, @"\bcode=0\b"))) clean = true;
                    else if (Fatal.IsMatch(line)) { if (fatal == null) fatal = line.Trim(); clean = false; }
                    else if (Panic.IsMatch(line)) { if (panic == null) panic = line.Trim(); }
                    else if (Refused.IsMatch(line)) refused = line.Trim();
                }
            }
            // Le code est celui du premier processus : il ne dit rien de celui qui l'a remplacé.
            if (end.Relaunched) end.Code = code = null;
            if (clean) return end;

            if (refused != null && fatal == null && (code == null || code == UnsupportedCard))
            {
                end.How = Kind.Unsupported;
                end.Line = refused;
                end.Cause = L.T("Cette carte graphique n'est pas prise en charge", "This graphics card is not supported");
                return end;
            }
            if (fatal == null && panic != null && (code == null || IsCrash(code))) fatal = panic;
            if (fatal == null) fatal = FromCrashLogs(crashLogs, end.Start);
            if (fatal == null && IsCrash(code)) fatal = "code 0x" + unchecked((uint)code.Value).ToString("X8", CultureInfo.InvariantCulture);
            if (fatal == null) return end;
            end.How = Kind.Crash;
            end.Line = fatal;
            end.Cause = Explain(fatal, code);
            return end;
        }

        private static string Explain(string line, int? code)
        {
            if (line.IndexOf("host GPU failure", StringComparison.Ordinal) >= 0 || (code.HasValue && unchecked((uint)code.Value) == 0x887A0005))
            {
                if (Regex.IsMatch(line, "0x8007000E|OUTOFMEMORY|out of memory", RegexOptions.IgnoreCase)) return L.T("La carte graphique a manqué de mémoire", "The graphics card ran out of memory");
                if (Regex.IsMatch(line, "device removed|device hung|0x887A000[567]", RegexOptions.IgnoreCase) || line.StartsWith("code ")) return L.T("La carte graphique a cessé de répondre", "The graphics card stopped responding");
                return L.T("La carte graphique a signalé une erreur", "The graphics card reported an error");
            }
            return L.T("Le jeu a rencontré une erreur interne", "The game ran into an internal error");
        }

        /// « La carte graphique a cessé de répondre, après 12 minutes de jeu. »
        public string Sentence()
        {
            if (Cause.Length == 0) return "";
            if (How != Kind.Crash || Length == null) return Cause + ".";
            int minutes = (int)Length.Value.TotalMinutes;
            string after = minutes < 1 ? L.T("moins d'une minute après son lancement", "less than a minute after starting")
                : minutes < 60 ? string.Format(minutes == 1 ? L.T("après 1 minute de jeu", "after 1 minute of play") : L.T("après {0} minutes de jeu", "after {0} minutes of play"), minutes)
                : string.Format(CultureInfo.InvariantCulture, L.T("après {0} h {1:00} de jeu", "after {0} h {1:00} of play"), minutes / 60, minutes % 60);
            return Cause + ", " + after + ".";
        }

        /// data\<jeu>\crashes.log : le jeu y ajoute ses erreurs, sans jamais le vider.
        internal static IEnumerable<string> CrashLogs(string data)
        {
            if (!Directory.Exists(data)) return new string[0];
            try { return Directory.GetDirectories(data).Select(d => System.IO.Path.Combine(d, "crashes.log")).Where(File.Exists).ToList(); }
            catch (IOException) { return new string[0]; }
            catch (UnauthorizedAccessException) { return new string[0]; }
        }

        /// L'erreur écrite là depuis le début de cette partie, sinon null. Le fichier reçoit aussi des
        /// notes sans plantage (le son) : seules les vraies erreurs comptent.
        private static string FromCrashLogs(IEnumerable<string> files, DateTime? start)
        {
            if (start == null) return null;
            long from = (long)(start.Value - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
            foreach (string file in files)
            {
                bool ours = false;
                try
                {
                    foreach (string line in File.ReadLines(file))
                    {
                        Match m = Regex.Match(line, @"^unix time (\d+), process \d+");
                        long at;
                        if (m.Success) ours = long.TryParse(m.Groups[1].Value, out at) && at >= from;
                        else if (ours && Fatal.IsMatch(line)) return line.Trim();
                    }
                }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
            return null;
        }
    }

    // ------------------------------------------------------------------------
    // Lancé à la fermeture du jeu. Ne dit rien si tout va bien.
    // ------------------------------------------------------------------------
    static class AfterGame
    {
        public const string Option = "--fin";
        /// Tenu par le lanceur tant qu'il attend la fenêtre du jeu : c'est lui qui parle d'un arrêt au démarrage.
        public const string Starting = @"Local\amertune-demarrage";

        public static void Run(string root, string[] args)
        {
            PlayLogs.Tidy(root); // le .cmd vient de numéroter le journal d'avant
            int n;
            int? code = args.Length > 1 && int.TryParse(args[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out n) ? n : (int?)null;
            Mutex starting;
            if (Mutex.TryOpenExisting(Starting, out starting)) { starting.Dispose(); return; }
            Config cfg = Config.Load(System.IO.Path.Combine(root, "amertune-launcher.ini"));
            if (!cfg.AskReport) return;

            RunEnd end = RunEnd.Read(root, code);
            if (end.Relaunched)
            {
                // Le jeu qui a pris la suite écrit dans le même journal : on attend sa fin.
                Thread.Sleep(3000);
                while (Benchmark.GameRunning()) Thread.Sleep(2000);
                end = RunEnd.Read(root, null);
            }
            if (end.How == RunEnd.Kind.Fine) return;
            Cpu.Detect();
            Gpu.Detect();
            Application.Run(new CrashDialog(root, end));
        }
    }

    // ------------------------------------------------------------------------
    // Ce qui part est public : le nom Windows, celui du PC et les dossiers personnels
    // sont remplacés, sous toutes leurs écritures.
    // ------------------------------------------------------------------------
    sealed class Scrub
    {
        private readonly List<KeyValuePair<Regex, string>> _rules = new List<KeyValuePair<Regex, string>>();
        private readonly List<string> _never = new List<string>();

        public Scrub(string root, string game)
            : this(root, game, Environment.UserName, Environment.MachineName,
                   new[] { Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), Environment.GetEnvironmentVariable("USERPROFILE"), Environment.GetEnvironmentVariable("OneDrive") }) { }

        public Scrub(string root, string game, string user, string pc, IEnumerable<string> profiles)
        {
            List<string> homes = profiles.Where(p => !string.IsNullOrEmpty(p) && p.TrimEnd('\\').Length > 3).Select(p => p.TrimEnd('\\')).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
            List<string> names = new List<string>();
            if (!string.IsNullOrEmpty(user)) names.Add(user);
            foreach (string h in homes)
            {
                Match m = Regex.Match(h, @"^[A-Za-z]:\\Users\\([^\\]+)", RegexOptions.IgnoreCase);
                if (m.Success) names.Add(m.Groups[1].Value);
            }
            names = names.Distinct(StringComparer.OrdinalIgnoreCase).OrderByDescending(x => x.Length).ToList();

            // Du plus long au plus court : un dossier dans un autre passe avant lui.
            Dictionary<string, string> folders = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (string h in homes) folders[h] = L.T("<dossier personnel>", "<home folder>");
            if (!string.IsNullOrEmpty(game) && game.TrimEnd('\\').Length > 3) folders[game.TrimEnd('\\')] = L.T("<jeu>", "<game>");
            if (!string.IsNullOrEmpty(root) && root.TrimEnd('\\').Length > 3) folders[root.TrimEnd('\\')] = "<amertune>";
            foreach (var f in folders.OrderByDescending(f => f.Key.Length))
            {
                Rule(PathPattern(f.Key), f.Value);
            }
            // Un autre chemin vers un dossier de C:\Users, le nom court de Windows (PRENOM~1) compris.
            foreach (string name in names)
            {
                foreach (string form in Forms(name)) Rule(@"(?<=[\\/]+Users[\\/]+)" + Regex.Escape(form) + @"(?=[\\/""'\s<>|]|$)", L.T("<utilisateur>", "<user>"));
            }
            Rule(@"(?<=[\\/]+Users[\\/]+)[^\\/\s""']{1,6}~\d(?=[\\/""'\s]|$)", L.T("<utilisateur>", "<user>"));
            // Le nom seul, en mot entier ; trop court, il se confondrait avec le reste du texte.
            foreach (string name in names.Where(x => x.Length > 2)) Word(name, L.T("<utilisateur>", "<user>"));
            if (!string.IsNullOrEmpty(pc) && pc.Length > 2) Word(pc, "<pc>");
        }

        private static IEnumerable<string> Forms(string name)
        {
            return new[] { name, Uri.EscapeDataString(name), name.Replace(" ", "%20") }.Distinct(StringComparer.OrdinalIgnoreCase);
        }

        /// Le chemin avec \, \\ ou /, et ses espaces ou accents écrits en %XX.
        private static string PathPattern(string path)
        {
            string[] parts = path.Split(new[] { '\\', '/' }, StringSplitOptions.RemoveEmptyEntries);
            return string.Join(@"[\\/]+", parts.Select(p => "(?:" + string.Join("|", Forms(p).Select(Regex.Escape).ToArray()) + ")").ToArray()) + @"(?![\w-])";
        }

        private void Word(string word, string with)
        {
            foreach (string form in Forms(word))
            {
                Rule(@"(?<![\p{L}\p{N}])" + Regex.Escape(form) + @"(?![\p{L}\p{N}])", with);
            }
            _never.Add(word);
        }

        private void Rule(string pattern, string with)
        {
            _rules.Add(new KeyValuePair<Regex, string>(new Regex(pattern, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant), with.Replace("$", "$$")));
        }

        public string Clean(string text)
        {
            foreach (var r in _rules) text = r.Key.Replace(text, r.Value);
            return text;
        }

        /// Vrai si aucun nom ne reste en mot entier : sinon le fichier ne part pas.
        public bool IsClean(string text)
        {
            return !_never.Any(w => Regex.IsMatch(text, @"(?<![\p{L}\p{N}])" + Regex.Escape(w) + @"(?![\p{L}\p{N}])", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant));
        }
    }

    // ------------------------------------------------------------------------
    // Le zip et le formulaire
    // ------------------------------------------------------------------------
    static class Report
    {
        public const string Form = "https://github.com/41437y/amertune/issues/new?template=bug_report.yml";
        // Mot pour mot les choix du formulaire (.github\ISSUE_TEMPLATE\bug_report.yml), sinon GitHub les ignore.
        public const string TypeCrash = "Le jeu plante / The game crashes", TypeNoStart = "Le jeu ne se lance pas / The game does not start";
        private const int Runs = 3;
        // Un journal de plusieurs heures : son début et sa fin suffisent, et GitHub refuse les gros fichiers.
        private const int HeadBytes = 1 << 20, TailBytes = 6 << 20;

        public static string GameDir(string root)
        {
            try { return File.ReadAllLines(System.IO.Path.Combine(root, "game-dir.txt"), Encoding.UTF8).Select(l => l.Trim().Trim('"').TrimEnd('\\')).FirstOrDefault(l => l.Length > 0) ?? ""; }
            catch (IOException) { return ""; }
            catch (UnauthorizedAccessException) { return ""; }
        }

        public static string Driver()
        {
            string amd = Requirements.DriverValue("RadeonSoftwareVersion");
            if (amd.Length > 0) return amd;
            string v = Requirements.DriverValue("DriverVersion");
            // NVIDIA : 32.0.16.2147 est le pilote 621.47.
            string digits = v.Replace(".", "");
            if (Gpu.IsNvidia && digits.Length >= 5)
            {
                string five = digits.Substring(digits.Length - 5);
                return five.Substring(0, 3) + "." + five.Substring(3);
            }
            return v;
        }

        /// « NVIDIA GeForce RTX 3060 (8 Go), 621.47, 12th Gen Intel(R) Core(TM) i5-12400F »
        public static string Pc()
        {
            string driver = Driver();
            return string.Format(CultureInfo.InvariantCulture, "{0} ({1:0} {2}), {3}, {4}", Gpu.Name, Gpu.VramGb, L.T("Go", "GB"), driver.Length > 0 ? driver : "?", Cpu.Name);
        }

        private static string Windows()
        {
            try
            {
                using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion"))
                {
                    int build;
                    string b = k.GetValue("CurrentBuildNumber") as string ?? "?";
                    return "Windows " + (int.TryParse(b, out build) && build >= 22000 ? "11 " : "10 ") + (k.GetValue("DisplayVersion") as string ?? "") + " (" + b + ")";
                }
            }
            catch { return "Windows"; }
        }

        private static string Version(string root) { string v = Updater.InstalledVersion(root); return string.IsNullOrEmpty(v) ? "?" : v; }

        public static string Summary(string root, RunEnd end, string said)
        {
            StringBuilder b = new StringBuilder();
            b.AppendLine("amertune " + Version(root) + " - " + DateTime.Now.ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture));
            b.AppendLine();
            b.AppendLine(L.T("PROBLÈME", "PROBLEM"));
            if (end != null && end.How != RunEnd.Kind.Fine)
            {
                b.AppendLine(end.Sentence());
                b.AppendLine(end.Line);
                if (end.Code.HasValue) b.AppendLine(L.T("Code de sortie : ", "Exit code: ") + end.Code.Value.ToString(CultureInfo.InvariantCulture) + " (0x" + unchecked((uint)end.Code.Value).ToString("X8", CultureInfo.InvariantCulture) + ")");
                if (end.Relaunched) b.AppendLine(L.T("Le jeu s'était relancé lui-même.", "The game had relaunched itself."));
            }
            else b.AppendLine(L.T("Signalé par le joueur ; pas d'erreur trouvée dans le dernier journal.", "Reported by the player; no error found in the last log."));
            if (!string.IsNullOrWhiteSpace(said)) b.AppendLine(L.T("Le joueur : ", "The player: ") + said.Trim());
            b.AppendLine();
            b.AppendLine("PC");
            b.AppendLine(Pc());
            b.AppendLine(Windows() + ", " + Requirements.RamGb().ToString("0", CultureInfo.InvariantCulture) + L.T(" Go de RAM", " GB of RAM"));
            bool? hard = Disk.Ask(root);
            b.AppendLine(L.T("Disque d'amertune : ", "amertune's disk: ") + (hard == null ? "?" : hard.Value ? L.T("disque dur", "hard disk") : "SSD"));
            b.AppendLine();
            b.AppendLine(L.T("RÉGLAGES DU LANCEUR", "LAUNCHER SETTINGS"));
            string ini = Text(System.IO.Path.Combine(root, "amertune-launcher.ini"));
            b.AppendLine(ini.Length > 0 ? ini.Trim() : "-");
            return b.ToString();
        }

        /// Écrit le zip, sur le Bureau si possible ; rend son chemin.
        public static string Write(string root, RunEnd end, string said)
        {
            string name = "rapport-amertune-" + DateTime.Now.ToString("yyyy-MM-dd-HHmmss", CultureInfo.InvariantCulture) + ".zip";
            string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
            if (!string.IsNullOrEmpty(desktop) && Directory.Exists(desktop))
            {
                try { return WriteTo(System.IO.Path.Combine(desktop, name), root, end, said); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
            return WriteTo(System.IO.Path.Combine(root, name), root, end, said);
        }

        public static string WriteTo(string zip, string root, RunEnd end, string said)
        {
            return WriteTo(zip, root, end, said, new Scrub(root, GameDir(root)));
        }

        public static string WriteTo(string zip, string root, RunEnd end, string said, Scrub scrub)
        {
            // Une liste fermée : ni sauvegardes, ni musique, ni fichiers du jeu, ni copies de mémoire (.dmp).
            List<KeyValuePair<string, string>> files = new List<KeyValuePair<string, string>>();
            files.Add(new KeyValuePair<string, string>(L.T("resume.txt", "summary.txt"), Summary(root, end, said)));
            foreach (string f in PlayLogs.Recent(root, PlayLogs.Classic, Runs)) files.Add(new KeyValuePair<string, string>(System.IO.Path.GetFileName(f), Text(f)));
            if (Native.Present(root))
                foreach (string f in PlayLogs.Recent(root, PlayLogs.NativeGame, Runs).Concat(new[] { Native.RunLog(root), Native.SetupLog(root) })) files.Add(new KeyValuePair<string, string>(System.IO.Path.GetFileName(f), Text(f)));
            foreach (string f in new[] { "amertune-launcher.ini", "amertune-env.ini", "controls.ini", "amertune-launcher-erreur.txt" })
                files.Add(new KeyValuePair<string, string>(f, Text(System.IO.Path.Combine(root, f))));

            string tmp = zip + ".tmp";
            try
            {
                using (FileStream fs = new FileStream(tmp, FileMode.Create))
                using (ZipArchive z = new ZipArchive(fs, ZipArchiveMode.Create))
                {
                    foreach (var f in files)
                    {
                        if (f.Value.Length == 0) continue;
                        string text = scrub.Clean(f.Value);
                        if (!scrub.IsClean(text)) text = L.T("Laissé de côté : un nom personnel n'a pas pu être effacé.", "Left out: a personal name could not be removed.");
                        using (StreamWriter w = new StreamWriter(z.CreateEntry(f.Key, CompressionLevel.Optimal).Open(), new UTF8Encoding(false))) w.Write(text);
                    }
                }
                File.Delete(zip);
                File.Move(tmp, zip);
            }
            finally { try { File.Delete(tmp); } catch (IOException) { } }
            return zip;
        }

        /// Le texte d'un journal sans ses codes de couleur ; le milieu d'un très long est coupé.
        private static string Text(string file)
        {
            if (!File.Exists(file)) return "";
            try
            {
                using (FileStream fs = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                {
                    string text;
                    if (fs.Length <= HeadBytes + TailBytes) text = Part(fs, 0, (int)fs.Length);
                    else text = Part(fs, 0, HeadBytes) + "\r\n[...]\r\n" + Part(fs, fs.Length - TailBytes, TailBytes);
                    return Regex.Replace(text, "\x1b\\[[0-9;]*m", "");
                }
            }
            catch (IOException) { return ""; }
            catch (UnauthorizedAccessException) { return ""; }
        }

        private static string Part(FileStream fs, long at, int count)
        {
            byte[] buf = new byte[count];
            fs.Position = at;
            int got = 0, n;
            while (got < count && (n = fs.Read(buf, got, count - got)) > 0) got += n;
            return Encoding.UTF8.GetString(buf, 0, got).TrimStart('\uFEFF');
        }

        /// Le titre du ticket, que GitHub exige : « Crash 0x887A0006 - RTX 3060 - 1.4.3 ». Rien de ce que le joueur a écrit.
        public static string Title(string root, RunEnd end)
        {
            string what = L.T("Problème", "Problem");
            if (end != null && end.How == RunEnd.Kind.Unsupported) what = L.T("Carte non prise en charge", "Unsupported card");
            else if (end != null && end.How == RunEnd.Kind.Crash)
            {
                // Le code écrit par le jeu, plus précis que le code de sortie (le même pour toutes les pannes de la carte).
                Match m = Regex.Match(end.Line, @"\b0x[89CE][0-9A-F]{7}\b", RegexOptions.IgnoreCase);
                uint code = end.Code.HasValue ? unchecked((uint)end.Code.Value) : 0;
                what = "Crash " + (m.Success ? "0x" + m.Value.Substring(2).ToUpperInvariant() : code >= 0x80000000 ? "0x" + code.ToString("X8", CultureInfo.InvariantCulture) : L.T("du jeu", "of the game"));
            }
            string card = Regex.Replace(Gpu.Name, @"\((?:TM|R)\)|\b(?:NVIDIA|GeForce|AMD|Radeon|Intel|Graphics)\b", "", RegexOptions.IgnoreCase);
            card = Regex.Replace(card, @"\s+", " ").Trim();
            return what + " - " + (card.Length > 0 ? card : Gpu.Name) + " - " + Version(root);
        }

        /// Le formulaire GitHub prérempli : titre, version, PC, erreur et ce que le joueur a écrit, rien d'autre.
        public static string Url(string root, RunEnd end, string said, string type)
        {
            return Url(root, end, said, type, new Scrub(root, GameDir(root)));
        }

        public static string Url(string root, RunEnd end, string said, string type, Scrub scrub)
        {
            StringBuilder s = new StringBuilder();
            if (!string.IsNullOrWhiteSpace(said)) s.Append(Cut(said.Trim(), 1000)).Append("\n\n");
            if (end != null && end.How != RunEnd.Kind.Fine) s.Append(end.Sentence()).Append("\n").Append(Cut(end.Line, 300));
            string url = Form + "&title=" + Uri.EscapeDataString(scrub.Clean(Title(root, end)));
            if (type != null) url += "&problem=" + Uri.EscapeDataString(type);
            if (s.Length > 0) url += "&summary=" + Uri.EscapeDataString(scrub.Clean(s.ToString().Trim()));
            return url + "&version=" + Uri.EscapeDataString(Version(root)) + "&pc=" + Uri.EscapeDataString(scrub.Clean(Pc()));
        }

        private static string Cut(string s, int most)
        {
            if (s.Length <= most) return s;
            // Jamais au milieu d'un caractère écrit sur deux codes (émoji) : l'adresse serait refusée.
            return s.Substring(0, char.IsHighSurrogate(s[most - 1]) ? most - 1 : most) + "…";
        }
    }

    // ------------------------------------------------------------------------
    // Les fenêtres
    // ------------------------------------------------------------------------
    sealed class CrashDialog : NeonForm
    {
        private readonly TextBox _said;
        private readonly CheckBox _never;

        public CrashDialog(string root, RunEnd end)
        {
            AsDialog("Amertune");
            StartPosition = FormStartPosition.CenterScreen;
            ShowInTaskbar = true;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
            bool refused = end.How == RunEnd.Kind.Unsupported;
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(page);
            Card card = new Card(null, 1) { MinimumSize = new Size(Theme.S(480), 0) };
            page.Controls.Add(card);

            Label title = Theme.Text(refused ? L.T("Le jeu ne peut pas se lancer sur ce PC.", "The game cannot start on this PC.") : L.T("Le jeu s'est arrêté sur une erreur.", "The game stopped on an error."), Theme.Ink, 17);
            title.Font = Theme.Bold(17);
            title.MaximumSize = new Size(Theme.S(450), 0);
            card.Controls.Add(title);
            if (end.Sentence().Length > 0) card.Controls.Add(Wide(end.Sentence(), Theme.Warn, 13.5, 6));
            if (refused)
                card.Controls.Add(Wide(L.T("Il faut une carte avec le ray tracing : NVIDIA RTX 20 ou plus récente, AMD RX 6000 ou plus récente.", "It takes a card with ray tracing: NVIDIA RTX 20 or newer, AMD RX 6000 or newer."), Theme.Dim, 12.5, 6));
            else
            {
                card.Controls.Add(Wide(L.T("Un rapport aide à trouver la cause. Rien n'est envoyé sans ton accord.", "A report helps find the cause. Nothing is sent without your consent."), Theme.Dim, 12.5, 6));
                card.Controls.Add(Wide(L.T("Que faisais-tu ? (facultatif)", "What were you doing? (optional)"), Theme.Ink, 13.5, 14));
                _said = new TextBox { Multiline = true, MaxLength = 1000, BorderStyle = BorderStyle.FixedSingle, BackColor = Theme.Rgb(0x1F0D33), ForeColor = Theme.Ink, Font = Theme.Body(13.5), Size = new Size(Theme.S(450), Theme.S(58)), Margin = Theme.Pad(0, 6, 0, 8), AccessibleName = L.T("Que faisais-tu ?", "What were you doing?") };
                card.Controls.Add(_said);
            }
            _never = new NeonCheck(L.T("Ne plus me le demander", "Do not ask me again"));
            card.Controls.Add(_never);

            Row buttons = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill };
            Button close = new NeonButton(L.T("Fermer", "Close"), refused ? Look.Sun : Look.Outline) { DialogResult = DialogResult.Cancel };
            close.Click += (s, e) => Close();
            if (!refused)
            {
                Button go = new NeonButton(L.T("Préparer le rapport", "Prepare the report"), Look.Sun);
                go.Click += (s, e) => { string said = _said.Text; Hide(); ReportDialog.Open(null, root, end, said, Report.TypeCrash); Close(); };
                buttons.Controls.Add(go);
            }
            buttons.Controls.Add(close);
            page.Controls.Add(buttons);
            CancelButton = close;
            // Le jeu était en plein écran : la fenêtre passe devant une fois, sans y rester.
            TopMost = true;
            Shown += (s, e) => { Activate(); TopMost = false; };
            FormClosed += (s, e) =>
            {
                if (!_never.Checked) return;
                string ini = System.IO.Path.Combine(root, "amertune-launcher.ini");
                Config c = Config.Load(ini);
                c.AskReport = false;
                c.Save(ini);
            };
        }

        internal static Label Wide(string text, Color color, double px, double top)
        {
            Label l = Theme.Text(text, color, px);
            l.MaximumSize = new Size(Theme.S(450), 0);
            l.Margin = Theme.Pad(0, top, 0, 0);
            return l;
        }
    }

    sealed class ReportDialog : NeonForm
    {
        /// Prépare le zip et montre ce qu'il contient. `type` : le choix du formulaire, null pour le laisser au joueur.
        public static void Open(IWin32Window owner, string root, RunEnd end, string said, string type)
        {
            string zip;
            try { zip = Report.Write(root, end, said); }
            catch (Exception ex)
            {
                NeonMessage.Show(owner, L.T("Le rapport n'a pas pu être créé :\n", "The report could not be created:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }
            using (ReportDialog d = new ReportDialog(zip, Report.Url(root, end, said, type), owner == null)) d.ShowDialog(owner);
        }

        public ReportDialog(string zip, string url, bool alone)
        {
            AsDialog(L.T("Amertune - rapport", "Amertune - report"));
            if (alone)
            {
                StartPosition = FormStartPosition.CenterScreen;
                ShowInTaskbar = true;
                try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
            }
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(page);
            Card card = new Card(null, 1) { MinimumSize = new Size(Theme.S(480), 0) };
            page.Controls.Add(card);
            bool desktop = string.Equals(System.IO.Path.GetDirectoryName(zip), Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), StringComparison.OrdinalIgnoreCase);
            Label title = Theme.Text(desktop ? L.T("Le rapport est sur ton Bureau.", "The report is on your desktop.") : L.T("Le rapport est dans le dossier d'amertune.", "The report is in the amertune folder."), Theme.Ink, 17);
            title.Font = Theme.Bold(17);
            card.Controls.Add(title);
            card.Controls.Add(CrashDialog.Wide(System.IO.Path.GetFileName(zip), Theme.Rose, 13.5, 6));
            card.Controls.Add(CrashDialog.Wide(L.T("Ce qu'il contient :", "What it holds:"), Theme.Ink, 13.5, 14));
            foreach (string line in new[]
            {
                L.T("•  Résumé : version, PC, pilote, réglages, erreur", "•  Summary: version, PC, driver, settings, error"),
                L.T("•  Journaux des 3 dernières parties", "•  Logs of the last 3 sessions"),
                L.T("•  Réglages du lanceur, touches, et son journal d'erreur s'il existe", "•  Launcher settings, keys, and its error log if there is one")
            }) card.Controls.Add(CrashDialog.Wide(line, Theme.Ink, 13.5, 4));
            card.Controls.Add(CrashDialog.Wide(L.T("Pas de sauvegardes, pas de musique, pas de fichiers du jeu. Ton nom Windows et celui du PC sont effacés.", "No saves, no music, no game files. Your Windows name and the PC's are removed."), Theme.Dim, 12.5, 12));
            card.Controls.Add(CrashDialog.Wide(L.T("Sur GitHub, le rapport est public. Glisse le zip dans la page qui s'ouvre, puis valide.", "On GitHub, the report is public. Drop the zip into the page that opens, then submit."), Theme.Warn, 13.5, 12));

            Row buttons = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill };
            Button close = new NeonButton(L.T("Fermer", "Close"), Look.Outline) { DialogResult = DialogResult.Cancel };
            Button send = new NeonButton(L.T("Envoyer sur GitHub", "Send on GitHub"), Look.Sun);
            Button folder = new NeonButton(L.T("Ouvrir le dossier", "Open the folder"), Look.Outline);
            send.Click += (s, e) => Start(url, null);
            folder.Click += (s, e) => Start("explorer.exe", "/select,\"" + zip + "\"");
            buttons.Controls.Add(close);
            buttons.Controls.Add(send);
            buttons.Controls.Add(folder);
            page.Controls.Add(buttons);
            CancelButton = close;
            Shown += (s, e) => { ActiveControl = send; Activate(); };
        }

        private void Start(string what, string args)
        {
            try { Process.Start(new ProcessStartInfo(what, args ?? "") { UseShellExecute = true }); }
            catch (Exception ex) { NeonMessage.Show(this, L.T("Ouverture impossible :\n", "Could not open it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }
    }

    // ------------------------------------------------------------------------
    // Les raccourcis déjà créés : on y ajoute les mêmes lignes, sans toucher à leurs réglages.
    // ------------------------------------------------------------------------
    static class ShortcutUpgrade
    {
        public const string Mark = "rem ---- Rapport d'erreur, ajoute par Amertune Launcher ----";

        public static IEnumerable<string> Before()
        {
            yield return Mark;
            foreach (string l in PlayLogs.RotateLines()) yield return l;
        }

        /// `launcher` : le chemin du lanceur tel qu'écrit dans le .cmd. `start` rend la main tout de suite :
        /// la remise en état du PC n'attend pas.
        public static IEnumerable<string> After(string launcher)
        {
            yield return "set \"AMERTUNE_CODE=%errorlevel%\"";
            yield return "if exist \"" + launcher + "\" start \"\" \"" + launcher + "\" " + AfterGame.Option + " %AMERTUNE_CODE%";
        }

        public const string NativeMark = "rem ---- Mode natif, ajoute par Amertune Launcher ----", NativeAfter = ":fin-natif";
        private const string DirectMark = "rem ---- Lancement direct, reglages du lanceur au moment de la creation ----", EndMark = "echo   Jeu ferme. Remise en etat...";

        /// Le choix du lanceur est relu à chaque départ. Natif choisi : le lanceur s'en charge, et rend 3 quand c'est
        /// au classique de jouer. Une préparation en cours est mise en pause avant une partie classique.
        public static IEnumerable<string> NativeBefore(string launcher)
        {
            string dir = "%ROOT%" + NativeSetup.Dir("");
            yield return NativeMark;
            yield return "findstr /b /x /c:\"mode = native\" \"%ROOT%amertune-launcher.ini\" >nul 2>&1 || goto classique";
            yield return "if not exist \"" + launcher + "\" goto classique";
            yield return "if not exist \"%ROOT%" + Native.Folder + "\\" + Native.ProgramName + "*.exe\" goto classique";
            yield return "start \"\" /wait \"" + launcher + "\" " + NativeStart.Option;
            yield return "if %errorlevel% neq " + Native.Classic.ToString(CultureInfo.InvariantCulture) + " goto fin-natif";
            yield return ":classique";
            yield return "if exist \"" + dir + "\\en-cours.txt\" >\"" + dir + "\\action.txt\" echo quit";
        }

        public static string LauncherPath(string root)
        {
            string exe = Application.ExecutablePath, dir = root.TrimEnd('\\') + "\\";
            return (exe.StartsWith(dir, StringComparison.OrdinalIgnoreCase) ? "%ROOT%" + exe.Substring(dir.Length).Replace("%", "%%") : exe.Replace("%", "%%"));
        }

        private const string PsRun = @"powershell -NoProfile -ExecutionPolicy Bypass (?:-WindowStyle Hidden )?-File ""%ROOT%amertune-menage\.ps1"" -Mode \w+";
        private static readonly Regex Launch = new Regex(@"^"".+"" run "".+"" .*> ""%ROOT%logs\\play\.log"" 2>&1$");

        // Toutes les lignes que le lanceur a écrites depuis sa première version. Une seule autre : le
        // fichier a été modifié à la main, on n'y touche pas.
        private static readonly Regex[] Ours = new[]
        {
            @"@echo off", @"chcp 65001 >nul", @"title Amertune", @"rem Fait par Amertune Launcher le .*", @"rem Applis fermees : .*",
            @"set ""ROOT=%~dp0""", @"net session >nul 2>&1", @"if %errorlevel% neq 0 \(", @"    powershell -NoProfile -Command ""Start-Process -FilePath '%~f0' -Verb RunAs""",
            @"    exit /b", @"\)", @"cd /d ""%ROOT%""", @"echo\.", @"echo   AMERTUNE", @"del ""%ROOT%cache\\amertune-fin\.flag"" >nul 2>&1",
            PsRun, @"start """" /b " + PsRun, @"powercfg /setactive SCHEME_MIN >nul 2>&1", @"echo      (?:Plan d'alimentation|Discord|Defender|Bon jeu\. Journal) : .*",
            @"powershell -NoProfile -Command ""Set-MpPreference [^""]*"" >nul 2>&1", @"rem ---- Lancement direct, reglages du lanceur au moment de la creation ----",
            @"for /f ""delims=="" %%V in \('set LARP_ 2\^>nul'\) do set ""%%V=""", @"set ""(?:LARP_\w+|MIMALLOC_PURGE_DELAY)=.*""",
            @"rem ---- Rapport d'erreur, ajoute par Amertune Launcher ----", @"if exist ""%ROOT%logs\\play(?:-\d)?\.log"" move /y ""%ROOT%logs\\play(?:-\d)?\.log"" ""%ROOT%logs\\play-\d\.log"" >nul 2>&1",
            @"set ""AMERTUNE_CODE=%errorlevel%""", @"if exist ""[^""]+"" start """" ""[^""]+"" --fin %AMERTUNE_CODE%",
            @"echo   Jeu ferme\. Remise en etat\.\.\.", @"type nul > ""%ROOT%cache\\amertune-fin\.flag""", @"exit /b", @""
        }.Select(p => new Regex("^" + p + "$")).ToArray();

        /// Le nouveau texte, ou null s'il n'y a rien à faire ou que le fichier n'est pas le nôtre.
        public static string Upgrade(string text, string launcher)
        {
            string[] lines = text.Replace("\r\n", "\n").Split('\n');
            if (lines.Any(l => l == Mark || l.Contains("\" " + AfterGame.Option + " "))) return null;
            if (!lines.Any(l => l.StartsWith("rem Fait par Amertune Launcher le "))) return null;
            if (lines.Count(l => Launch.IsMatch(l)) != 1) return null;
            if (lines.Any(l => !Launch.IsMatch(l) && !Ours.Any(o => o.IsMatch(l)))) return null;
            List<string> made = new List<string>();
            foreach (string l in lines)
            {
                bool launch = Launch.IsMatch(l);
                if (launch) made.AddRange(Before());
                made.Add(l);
                if (launch) made.AddRange(After(launcher));
            }
            return string.Join("\r\n", made.ToArray());
        }

        /// Le même texte avec le choix du mode, ou null : déjà fait, ou pas le nôtre.
        public static string UpgradeNative(string text, string launcher)
        {
            List<string> lines = text.Replace("\r\n", "\n").Split('\n').ToList();
            if (lines.Contains(NativeMark) || !lines.Any(l => l.StartsWith("rem Fait par Amertune Launcher le "))) return null;
            if (lines.Count(l => l == DirectMark) != 1 || lines.Count(l => l == EndMark) != 1 || lines.Count(l => Launch.IsMatch(l)) != 1) return null;
            if (lines.Any(l => !Launch.IsMatch(l) && !Ours.Any(o => o.IsMatch(l)))) return null;
            int end = lines.IndexOf(EndMark);
            if (end < 1 || lines[end - 1] != "echo." || lines.IndexOf(DirectMark) > end) return null;
            lines.Insert(end - 1, NativeAfter);
            lines.InsertRange(lines.IndexOf(DirectMark), NativeBefore(launcher));
            return string.Join("\r\n", lines.ToArray());
        }

        private const string OldRunning = "{ $_.Name -like 'larp*' }";

        /// Le script de ménage attend aussi la fin d'une partie native.
        private static void ApplyMenage(string root)
        {
            string ps = System.IO.Path.Combine(root, "amertune-menage.ps1");
            if (!File.Exists(ps)) return;
            string text = File.ReadAllText(ps, new UTF8Encoding(false, true));
            if (!text.Contains("function Game-Running") || !text.Contains(OldRunning)) return;
            Swap(ps, text.Replace(OldRunning, "{ $_.Name -like 'larp*' -or $_.Name -eq '" + Native.GameName + "' }"), new UTF8Encoding(true), ".avant-natif");
        }

        private static void Swap(string file, string text, Encoding how, string suffix)
        {
            string tmp = file + ".tmp", backup = file + suffix;
            try
            {
                File.WriteAllText(tmp, text, how);
                if (File.Exists(backup)) backup += "-" + DateTime.Now.ToString("yyyyMMddHHmmss", CultureInfo.InvariantCulture);
                File.Replace(tmp, file, backup);
            }
            finally { try { File.Delete(tmp); } catch (IOException) { } catch (UnauthorizedAccessException) { } }
        }

        /// À l'ouverture du lanceur. Jamais pendant une partie : Windows relit un .cmd au fur et à mesure.
        public static bool Apply(string root)
        {
            string cmd = System.IO.Path.Combine(root, ShortcutMaker.CmdName), flag = System.IO.Path.Combine(root, @"cache\amertune-fin.flag");
            try
            {
                if (!File.Exists(cmd) || Benchmark.GameRunning()) return false;
                if (File.Exists(flag) && DateTime.UtcNow - File.GetLastWriteTimeUtc(flag) < TimeSpan.FromMinutes(1)) return false;
                string text = File.ReadAllText(cmd, new UTF8Encoding(false, true)), launcher = LauncherPath(root);
                string made = Upgrade(text, launcher), native = null;
                if (Native.Present(root))
                {
                    native = UpgradeNative(made ?? text, launcher);
                    ApplyMenage(root);
                }
                if (made == null && native == null) return false;
                Swap(cmd, native ?? made, new UTF8Encoding(false), native != null ? ".avant-natif" : ".avant-rapport");
                return true;
            }
            catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
            catch (ArgumentException) { return false; } // pas de l'UTF-8 : pas le nôtre
        }
    }
}
