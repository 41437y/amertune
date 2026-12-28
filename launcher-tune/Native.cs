// Amertune Launcher - le mode natif : un second programme, fait pour les cartes NVIDIA RTX, à préparer une fois
// sur le PC du joueur. Tout ce que le lanceur lui demande passe par la classe Native ; le reste du lanceur ne
// connaît ni ses commandes, ni ses codes de sortie. Le classique reste le mode de départ, et celui qui sert
// chaque fois que le natif ne peut pas.
//
// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

namespace Amertune
{
    /// Où en est la préparation du natif, tel que son programme le dit.
    enum NativeState { Unknown, None, Partial, Ready, Stale, Refused }

    sealed class NativeStatus
    {
        public NativeState State = NativeState.Unknown;
        /// Le mot du programme : pipelines, no_list, resizable_bar, card…
        public string Reason = "";
        public string Detail = "";
        public bool Playable, Running;
        /// La place que le pilote NVIDIA réserve aux shaders du jeu natif, en Mo ; 0 : pas dite.
        public int HeapMb;

        /// On peut jouer en natif maintenant. (Sans liste de pipelines, tout ce qui pouvait être préparé l'est.)
        public bool Ready { get { return State == NativeState.Ready || (State == NativeState.Partial && Reason == "no_list" && Playable); } }

        /// Les shaders du jeu sont faits, son programme est d'une version d'avant : l'état qui suit une mise à jour d'amertune, à ne pas
        /// annoncer comme la première préparation. Une seule préparation fait tout le reste, les pipelines qui manquent compris.
        public bool Updated { get { return State == NativeState.Stale && Reason == "program"; } }

        /// Ce que la carte du lanceur dit d'une préparation à refaire ou à finir.
        public void Words(out string line, out string hint, out string button)
        {
            line = "";
            if (Updated)
            {
                line = L.T("Le mode natif a été mis à jour", "Native mode was updated");
                hint = L.T("Une courte préparation est nécessaire, les shaders sont conservés. Si la première préparation n'était pas terminée, elle reprend où elle s'était arrêtée.", "A short preparation is needed; shaders are kept. If the first preparation was not finished, it resumes where it stopped.");
                button = L.T("Mettre à jour", "Update");
            }
            else if (State == NativeState.Stale)
            {
                hint = L.T("Préparation à refaire après la mise à jour. En attendant, le jeu se lance en classique.", "Needs preparing again after the update. Until then, the game starts in classic mode.");
                button = L.T("Préparer à nouveau", "Prepare again");
            }
            else
            {
                line = L.T("Préparation du natif commencée", "Native mode partly prepared");
                hint = L.T("Elle reprendra où elle s'est arrêtée.", "It goes on from where it stopped.");
                button = L.T("Reprendre", "Resume");
            }
        }

        /// Pourquoi un départ en natif passe au classique.
        public string NotNow()
        {
            if (State == NativeState.Refused) return Why();
            if (Updated) return L.T("Le mode natif a été mis à jour : une courte préparation est nécessaire. Ouvre le lanceur et clique sur « Mettre à jour ».", "Native mode was updated: a short preparation is needed. Open the launcher and click \"Update\".");
            return State == NativeState.Stale ? L.T("Le natif est à préparer de nouveau depuis le lanceur.", "Native mode has to be prepared again from the launcher.")
                : L.T("La préparation du natif n'est pas finie. Elle se continue depuis le lanceur.", "Native mode is not fully prepared. Go on with it from the launcher.");
        }

        public static NativeStatus Refuse(string reason, string detail) { return new NativeStatus { State = NativeState.Refused, Reason = reason, Detail = detail ?? "" }; }

        /// La ligne de `native-status --json`, null si elle n'y est pas.
        public static NativeStatus Parse(string output)
        {
            string line = output.Replace("\r", "").Split('\n').LastOrDefault(l => l.StartsWith("{") && l.Contains("\"state\""));
            if (line == null) return null;
            NativeStatus s = new NativeStatus { Reason = Json.Text(line, "reason"), Detail = Json.Text(line, "detail"), Playable = Json.Yes(line, "playable"), Running = Json.Yes(line, "running"), HeapMb = Json.Number(line, "shader_heap_mb") };
            switch (Json.Text(line, "state"))
            {
                case "ready": s.State = NativeState.Ready; break;
                case "partial": s.State = NativeState.Partial; break;
                case "stale": s.State = NativeState.Stale; break;
                case "none": s.State = NativeState.None; break;
                case "refused": s.State = NativeState.Refused; break;
                default: return null;
            }
            return s;
        }

        /// Pourquoi le natif est refusé, en clair.
        public string Why()
        {
            switch (Reason)
            {
                case "not_rtx": return L.T("Réservé aux cartes NVIDIA RTX.", "For NVIDIA RTX cards only.");
                case "card_memory": return L.T("Le mode natif demande une carte de 8 Go ou plus. Joue en mode classique, il a son verrou 6 Go.", "Native mode needs a graphics card with 8 GB or more. Play in classic mode, which has its 6 GB lock.");
                case "resizable_bar": return L.T("Le mode natif a besoin de Resizable BAR. Il s'active dans le BIOS de la carte mère. Le mode classique marche sans.", "Native mode needs Resizable BAR, which is turned on in the motherboard's BIOS. Classic mode works without it.");
                case "card":
                    int at = Detail.IndexOf(" lacks ", StringComparison.Ordinal);
                    string lacks = at < 0 ? "" : " (" + Detail.Substring(at + 7).Split(';')[0].Trim() + ")";
                    return string.Format(L.T("Ta carte graphique ne sait pas faire tout ce que le mode natif demande{0}. Joue en mode classique.", "Your graphics card lacks something native mode needs{0}. Play in classic mode."), lacks);
                case "no_answer": return L.T("La carte graphique n'a pas répondu. Mets son pilote à jour, puis réessaie.", "The graphics card did not answer. Update its driver, then try again.");
                case "game_version": return L.T("Le mode natif ne connaît pas cette version du jeu. Joue en mode classique.", "Native mode does not know this version of the game. Play in classic mode.");
                case "no_game": return L.T("Choisis d'abord le dossier du jeu.", "Pick the game folder first.");
                case "disk": return Detail;
                default: return L.T("Le mode natif n'a pas répondu. Joue en mode classique.", "Native mode did not answer. Play in classic mode.");
            }
        }
    }

    /// Le peu de JSON qu'écrit le programme natif : des paires à plat, sur une ligne.
    static class Json
    {
        public static string Text(string json, string key)
        {
            Match m = Regex.Match(json, "\"" + key + "\"\\s*:\\s*\"((?:[^\"\\\\]|\\\\.)*)\"");
            if (!m.Success) return "";
            return Regex.Replace(m.Groups[1].Value, @"\\(u[0-9a-fA-F]{4}|.)", x =>
            {
                string c = x.Groups[1].Value;
                if (c.Length == 5) return ((char)int.Parse(c.Substring(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture)).ToString();
                return c == "n" ? "\n" : c == "t" ? "\t" : c == "r" ? "\r" : c;
            });
        }

        public static bool Yes(string json, string key) { return Regex.IsMatch(json, "\"" + key + "\"\\s*:\\s*true"); }

        public static int Number(string json, string key)
        {
            Match m = Regex.Match(json, "\"" + key + "\"\\s*:\\s*(\\d{1,9})");
            return m.Success ? int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture) : 0;
        }
    }

    /// Le programme natif : ses noms, ses commandes, ses codes de sortie. Rien d'autre dans le lanceur ne l'appelle.
    static class Native
    {
        /// Le programme livré (il prépare et il lance), un par famille de processeur comme en classique, et le jeu qu'il fabrique sur le PC du joueur.
        public const string ProgramName = "amertune-native", GameName = "amertune-native-game";
        /// Le dossier du programme livré, sous celui d'amertune.
        public const string Folder = "bin";
        /// Les parties et profils du classique, lus et écrits aussi par le natif. Demande un classique qui prend le verrou
        /// commun (saves.rs, à partir de la version qui apporte le natif). Faux : le natif a son propre dossier.
        public static readonly bool SharedSaves = true;
        public const double DiskGb = 10.5;

        // Codes de sortie de `run` : 3, le natif n'a pas démarré (ou s'est arrêté dans ses 10 premières secondes), ou le
        // joueur a demandé le classique ; 4, le jeu a abandonné en pleine partie ; 1, une partie est déjà ouverte (ou une
        // erreur) ; le reste vient du jeu. Seul 3 mène au classique.
        public const int Classic = 3, GaveUp = 4, Held = 1;

        /// La famille choisie dans « Version de l'exe » ; vide : celle du processeur.
        public static string Family = "";

        /// L'exe de la famille, sinon celui qui marche sur tous les processeurs.
        public static string Program(string root)
        {
            string exe = Path.Combine(root, Folder, ProgramName + "-" + (Family.Length > 0 ? Family : Cpu.Recommended()) + ".exe");
            return File.Exists(exe) ? exe : Path.Combine(root, Folder, ProgramName + "-x86-64-v2.exe");
        }

        public static bool Present(string root) { return File.Exists(Program(root)); }
        /// Le jeu natif, fabriqué par la préparation.
        public static string GameProgram(string root) { return Path.Combine(root, Folder, "native", GameName + ".exe"); }
        public static string GameExe(string game) { return Path.Combine(game, "game_scarlett_master.exe"); }

        public static NativeStatus Card()
        {
            if (Gpu.IsNvidia && Gpu.Name.IndexOf("RTX", StringComparison.OrdinalIgnoreCase) >= 0) return null;
            return NativeStatus.Refuse("not_rtx", Gpu.Name);
        }

        /// « Essayer quand même », coché par le joueur : la carte de 6 Go n'est plus un refus.
        public static bool TrySmall;

        /// Une carte de 6 Go, le même seuil que son verrou : le natif demande plus de mémoire qu'elle n'en a.
        public static bool SmallCard { get { return Lock() == "6"; } }
        internal static Func<string> Lock = Gpu.RecommendedVramLock;

        /// Où en est la préparation. Quelques secondes, 30 au plus pour la carte : jamais sur le fil de la fenêtre.
        public static NativeStatus Status(string root, string game)
        {
            NativeStatus s = Card();
            if (s != null) return s;
            if (SmallCard && !TrySmall) return NativeStatus.Refuse("card_memory", "");
            if (game.Length == 0 || !File.Exists(GameExe(game))) return NativeStatus.Refuse("no_game", "");
            string output;
            int code = Ask(root, "native-status " + Quote(GameExe(game)) + " --json", game, AnswerMs, out output);
            s = code == 0 ? NativeStatus.Parse(output) : null;
            if (s == null) return NativeStatus.Refuse("failed", LastLine(output));
            // Le programme ne regarde pas le disque avant de commencer.
            if (s.State == NativeState.None)
            {
                string drive = Path.GetPathRoot(Path.GetFullPath(root));
                double free = FreeGb(drive);
                if (free < DiskGb)
                    return NativeStatus.Refuse("disk", string.Format(CultureInfo.CurrentCulture, L.T("Il faut {0:0.0} Go libres sur le disque {1}, il y en a {2:0.0}.", "{0:0.0} GB must be free on drive {1}; there are {2:0.0}."), DiskGb, drive.TrimEnd('\\'), free));
            }
            return s;
        }

        internal static int AnswerMs = 45000;

        /// En Go comme les compte le programme (milliards d'octets). Un disque muet ne bloque rien.
        internal static Func<string, double> FreeGb = drive =>
        {
            try { return new DriveInfo(drive).AvailableFreeSpace / 1e9; }
            catch (Exception) { return double.MaxValue; }
        };

        /// Efface ce qui a été fabriqué, rien d'autre. Vrai : `said` dit la place rendue ; faux : la raison.
        public static bool Clean(string root, string game, out string said)
        {
            string output;
            int code = Ask(root, "native-clean", game, 600000, out output);
            Match m = Regex.Match(output, @"(\d+) bytes freed");
            if (code == 0) said = m.Success ? string.Format(CultureInfo.CurrentCulture, L.T("{0:0.0} Go libérés.", "{0:0.0} GB freed."), double.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture) / 1e9) : "";
            else said = LastLine(output);
            return code == 0;
        }

        // ---------------- Environnement ----------------

        public static string DataDir(string root) { return Path.Combine(root, SharedSaves ? "data" : "data-native"); }
        private static string Logs(string root) { return Path.Combine(root, "logs"); }
        public static string RunLog(string root) { return PlayLogs.Last(root, PlayLogs.NativeRun); }
        public static string SetupLog(string root) { return Path.Combine(Logs(root), "natif-preparation.log"); }

        /// Ce qui change son convertisseur de shaders, même posé à sa valeur habituelle (il faut l'ôter, pas le mettre à 0) : avec une
        /// seule de ces variables, le natif refait toute sa préparation. LARP_HOST_FLOAT est un réglage du classique ; les autres ne
        /// peuvent venir que d'amertune-env.ini.
        internal static readonly string[] Converter = (
            "ABI_WIDE_LOADS ADA_FEEDBACK AMD_FAST_FP BINDLESS_WIDE BITCODE_PASSES BOUNDED_LOOPS BOUNDED_ROOT_BYTES BUNDLE_TABLE_SRVS BVH_FENCES CLASSIFIER_UINT " +
            "COHERENT_VIEWS COMPACT_TABLES CS_CANON_ROOT CS_S23_SINGLE_BANK CS_SINGLE_ROOT CUBE_ARRAYS D2_OPT DEAD_CHAN_NARROW DECAL_FINITE_MATH DEDUP_QUAD_LANES " +
            "E3_DEMAND_SINK E3_FMAD_CONTRACT E3_LOAD_VEC_WIDE E3_MESH_FOLD_DYN E3_NATIVE_F16_EXT E3_UNIFORM_VIEWID EARLY_DEPTH_RECOVER EXACT_VIEW_ID " +
            "EXCHANGE_GATHER EXEC_CLEANUP EXEC_EDGES F16_EXPAND F16_NATIVE F16_SSA F1_FAST_SCAN FINITE_BLOOM FIXED_LDS_STORES FLAT_TABLE_ULDC FLM3 " +
            "FORWARD_RAW_LANES GFX10_IDIOMS GFX_FLOW GFX_REG_OPT GFX_STATIC_SAMPLER_ROOT GFX_ULDC_S3 GUARDED_FACTS GUARD_EXITS HAIR_SHADOWS HALF_INDEX HALF_LANES " +
            "HEAP_FIRST_LANE HEAP_NONUNIFORM HOST_FLOAT INPUT_CASTS INTERP_HIGH_HALF JOINED_TABLES JOIN_EDGES KILLS_GO_ON LDS_PRELOAD LDS_SCAN LEGACY_MUL_FAST " +
            "LICM_CBUF LIGHTING_GATES LMB_TUNE_PROFILES LOAD_VEC_ALIGN LOAD_VEC_CLAMP LOAD_VEC_MIXED LOAD_VEC_STALE LOCAL_INPUTS LOCAL_LANE_READS LOCAL_WAVE_BODY " +
            "LOOP_EXIT LOOP_LIGHTING_GATES LOOP_REPORT LOOP_SHAPE LOOP_SHAPE_DEMOTE LOOP_SHAPE_OFF MATERIAL_READS MESH_EDGE_FLAGS MESH_EXACT MESH_FOLD " +
            "MESH_GUARD_MERGE MESH_THREAD_BOUNDS NATIVE_F16 NEXTGEN_CODEGEN NO_LIVE_QUADS NV_UNIFORM_SIZE_VIEW OPT_BISECT PACKED_SHIFTS PAIRED_SHADOWS " +
            "PASS_METADATA PERM_SHORT PINGPONG_EXCHANGE PIXEL_WAVE_SKIP PLAIN_INTS PROMOTED_CBV_SHIFT PROMOTE_BINDINGS PROMOTE_CBVS PROMOTE_SAMPLERS PROMOTE_SRVS " +
            "PROMOTE_TABLE_SRVS PROMOTE_TABLE_UAVS PROMO_CBV_ULDC PS_UNIFORM_SKIP REMATERIALIZE RENODX REUSE_OPT ROOT_BUDGET_GUARD RR_RT_BLEND RT_OPAQUE " +
            "SCHED_LOADS SHADER_LOOP_LIMIT SHADER_OPT SHADER_PROFILES SHADER_SINK_LCA SHADER_TUNE_JSON SHADOW_CS_RELIEF SITES_DERIVE SITES_LOCAL SITES_LOCAL_ONLY " +
            "SOUND_LEGACY_MULS STAGE_WEIGHTS SUN_TILE_PACK T253_BYPASS TILED_SHADOWS TILED_SHADOWS_OPEN TILE_BALANCE_CLAMP UBER_CONSTS_SPEC UNIFIED_ABI_PLANNER " +
            "UNIFORM_ANALYSIS UNIFORM_FIRST_LANE UNREAD_QUERY_STATE_DROP VS_ROOT_PACK W11C_DXIL_OPT W32_CBV_REMAT W32_PRESSURE_HOIST W32_PRESSURE_V2 W4_BYTE_LOOP " +
            "W4_CLIFF W4_EARLY_COUNTS W4_TABLE_SPAN WATER_TAPS WAVE32_INTRINSICS WAVE_FAST_SKIP WAVE_SCALAR_TESTS WAVE_UNIFORM_OPT WIDEN_32_GROUPS")
            .Split(' ').Select(k => "LARP_" + k).ToArray();

        /// Les réglages du lanceur, avec ce qui change pour le natif. Une variable qu'il ne connaît pas ne lui fait rien.
        private static Dictionary<string, string> Settings(string root, string game, Dictionary<string, string> settings)
        {
            Dictionary<string, string> env = new Dictionary<string, string>(settings, StringComparer.OrdinalIgnoreCase);
            // Des shaders du classique, et deux réglages que le natif ne lit pas.
            foreach (string k in new[] { "LARP_SHADER_REPLACE", "LARP_TIER_A_TUNE", "LARP_FG_BACKEND" }) env.Remove(k);
            foreach (string k in Converter) env.Remove(k);
            // Le classique dit « 1 », le natif veut le fichier.
            string mfg;
            if (env.TryGetValue("LARP_MFG_UNLOCKER", out mfg) && mfg == "1")
            {
                string dll = new[] { "MFGUnlocker.dll", "winmm.dll" }.Select(f => Path.Combine(root, @"bin\mfg\" + f)).FirstOrDefault(File.Exists);
                if (dll != null) env["LARP_MFG_UNLOCKER"] = dll; else env.Remove("LARP_MFG_UNLOCKER");
            }
            env["LARP_GAME_DIR"] = game;
            env["LARP_CACHE_DIR"] = Path.Combine(root, "cache");
            env["LARP_DATA_DIR"] = DataDir(root);
            env["LARP_LOG_FILE"] = Path.Combine(Logs(root), "natif-jeu.log");
            return env;
        }

        /// Les variables du natif, les mêmes pour la question, la préparation et la partie : certaines changent les shaders
        /// convertis, et une seule de différence ferait tout préparer de nouveau. `args` : ceux de la partie.
        internal static Dictionary<string, string> Block(string root, string game, out List<string> args)
        {
            Config cfg = Config.Load(Path.Combine(root, "amertune-launcher.ini"));
            cfg.Fill();
            if (SmallCard) cfg.VramLock = "6"; // le seul réglage prévu pour ces cartes en natif
            Dictionary<string, string> env;
            LauncherForm.BuildCommand(root, cfg, GameProgram(root), game, LauncherForm.Generator(cfg), out env, out args);
            string[] left = env.Keys.Where(k => Converter.Contains(k, StringComparer.OrdinalIgnoreCase) && !k.Equals("LARP_HOST_FLOAT", StringComparison.OrdinalIgnoreCase)).ToArray();
            string note = Path.Combine(Logs(root), "natif-lanceur.log");
            try
            {
                if (left.Length > 0) File.WriteAllText(note, "amertune-env.ini : " + string.Join(", ", left) + " non transmis au mode natif, qui referait toute sa préparation. / not passed to native mode, which would prepare everything again.\r\n", Encoding.UTF8);
                else File.Delete(note);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return Settings(root, game, env);
        }

        /// Un passage du benchmark en natif, avec les réglages `cfg` : comme une partie.
        internal static void Measured(string root, string game, Config cfg, out Dictionary<string, string> env, out List<string> args)
        {
            Config mine = cfg.Copy();
            if (SmallCard) mine.VramLock = "6"; // le seul réglage prévu pour ces cartes en natif
            LauncherForm.BuildCommand(root, mine, GameProgram(root), game, LauncherForm.Generator(mine), out env, out args);
            env = Settings(root, game, env);
        }

        internal static Dictionary<string, string> Block(string root, string game)
        {
            List<string> args;
            return Block(root, game, out args);
        }

        internal static ProcessStartInfo Command(string root, string file, string args, Dictionary<string, string> env)
        {
            foreach (string sub in new[] { "cache", "logs" }) Directory.CreateDirectory(Path.Combine(root, sub));
            ProcessStartInfo psi = new ProcessStartInfo(file, args) { WorkingDirectory = root, UseShellExecute = false, CreateNoWindow = true };
            List<string> stale = new List<string>();
            foreach (string k in psi.EnvironmentVariables.Keys)
                if (k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase) || k.StartsWith("TEQUILA_", StringComparison.OrdinalIgnoreCase) || k.Equals("MIMALLOC_PURGE_DELAY", StringComparison.OrdinalIgnoreCase)) stale.Add(k);
            foreach (string k in stale) psi.EnvironmentVariables.Remove(k);
            foreach (var kv in env) psi.EnvironmentVariables[kv.Key] = kv.Value;
            return psi;
        }

        internal static string Quote(string s) { return "\"" + s + "\""; }

        /// Une question courte : le code de sortie et ce qui a été écrit. -1 : pas de réponse à temps, ou pas démarré.
        private static int Ask(string root, string args, string game, int timeout, out string output)
        {
            StringBuilder said = new StringBuilder();
            output = "";
            try
            {
                ProcessStartInfo psi = Command(root, Program(root), args, Block(root, game));
                psi.RedirectStandardOutput = psi.RedirectStandardError = true;
                psi.StandardOutputEncoding = psi.StandardErrorEncoding = Encoding.UTF8;
                using (Process p = new Process { StartInfo = psi })
                {
                    DataReceivedEventHandler take = (s, e) => { if (e.Data != null) lock (said) said.AppendLine(e.Data); };
                    p.OutputDataReceived += take;
                    p.ErrorDataReceived += take;
                    lock (Asking)
                    {
                        p.Start();
                        Asking.Add(p.Id);
                    }
                    int id = p.Id;
                    try
                    {
                        p.BeginOutputReadLine();
                        p.BeginErrorReadLine();
                        if (!p.WaitForExit(timeout))
                        {
                            try { p.Kill(); p.WaitForExit(2000); } catch (InvalidOperationException) { } catch (System.ComponentModel.Win32Exception) { }
                            return -1;
                        }
                        p.WaitForExit(); // la fin des deux sorties
                        lock (said) output = said.ToString();
                        return p.ExitCode;
                    }
                    finally { lock (Asking) Asking.Remove(id); }
                }
            }
            catch (System.ComponentModel.Win32Exception ex) { output = ex.Message; return -1; }
            catch (IOException ex) { output = ex.Message; return -1; }
            catch (UnauthorizedAccessException ex) { output = ex.Message; return -1; }
        }

        internal static string LastLine(string text)
        {
            return text.Replace("\r", "").Split('\n').Select(l => l.Trim()).LastOrDefault(l => l.Length > 0) ?? "";
        }

        /// La raison qu'il donne quand il ne démarre pas.
        internal static string NotUsed(string log)
        {
            Match m = Regex.Matches(log, @"native: not used: ([^\r\n]+)").Cast<Match>().LastOrDefault();
            return m == null ? "" : m.Groups[1].Value.Trim();
        }

        internal static string ReadLog(string path)
        {
            try
            {
                using (FileStream f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                using (StreamReader r = new StreamReader(f, Encoding.UTF8)) return r.ReadToEnd();
            }
            catch (IOException) { return ""; }
            catch (UnauthorizedAccessException) { return ""; }
        }

        // ---------------- Processus ----------------

        // Les questions courtes de ce lanceur : elles ne sont pas une partie.
        private static readonly HashSet<int> Asking = new HashSet<int>();

        /// Ce processus est-il une partie native ? Une préparation et une question du lanceur n'en sont pas, alors que
        /// la préparation fait tourner les deux programmes.
        public static bool IsGame(Process p, bool preparing)
        {
            string n = p.ProcessName;
            if (!n.Equals(ProgramName, StringComparison.OrdinalIgnoreCase) && !n.StartsWith(ProgramName + "-", StringComparison.OrdinalIgnoreCase)) return false;
            if (preparing) return false;
            lock (Asking) return !Asking.Contains(p.Id);
        }

        /// Une fenêtre du jeu natif est affichée ; `alive` : son programme tourne.
        public static bool Shown(out bool alive)
        {
            bool shown = false;
            alive = false;
            foreach (Process p in Process.GetProcessesByName(GameName))
            {
                try { alive = true; p.Refresh(); if (p.MainWindowHandle != IntPtr.Zero) shown = true; }
                catch (InvalidOperationException) { }
                finally { p.Dispose(); }
            }
            return shown;
        }

        // ---------------- Place réservée aux shaders (pilote NVIDIA) ----------------

        public const int HeapEnough = 1024;
        public static bool HeapLow(NativeStatus s) { return s != null && s.HeapMb > 0 && s.HeapMb < HeapEnough; }
        public static int HeapWanted() { return Gpu.VramBytes > 9200UL << 20 ? 2048 : 1024; }

        /// Demande la place au pilote : Windows demande l'accord administrateur (refusé : Win32Exception 1223).
        public static bool FixHeap(string root)
        {
            string exe = GameProgram(root);
            ProcessStartInfo psi = new ProcessStartInfo(exe, "nv-profile --mb " + HeapWanted().ToString(CultureInfo.InvariantCulture)) { UseShellExecute = true, Verb = "runas", WorkingDirectory = Path.GetDirectoryName(exe), WindowStyle = ProcessWindowStyle.Hidden };
            using (Process p = Process.Start(psi)) return p != null && p.WaitForExit(30000) && p.ExitCode == 0;
        }

        /// Lance le jeu et attend sa fin.
        public static int Run(string root, Dictionary<string, string> env, List<string> args)
        {
            string log = RunLog(root);
            PlayLogs.Rotate(root, PlayLogs.NativeRun, PlayLogs.NativeGame); // le jeu écrase le sien à chaque départ
            Directory.CreateDirectory(env["LARP_DATA_DIR"]);
            using (Process p = Process.Start(Command(root, "cmd.exe", "/d /s /c \"" + Quote(Program(root)) + " " + string.Join(" ", args) + " > " + Quote(log) + " 2>&1\"", env)))
            {
                p.WaitForExit();
                return p.ExitCode;
            }
        }
    }

    /// Une préparation : `native-setup`, qui écrit où il en est dans un dossier et y lit « quit ». Il écrit son journal
    /// lui-même (par cmd) : le lanceur peut disparaître sans la casser, et le suivant la retrouve.
    sealed class NativeSetup
    {
        private readonly string _root, _dir;
        private Process _shell;
        private bool _mine;

        public int Percent, Step, Steps;
        public bool Unknown = true, Stopping;

        public static string Dir(string root) { return Path.Combine(root, @"cache\natif-preparation"); }
        private static string Marker(string root) { return Path.Combine(Dir(root), "en-cours.txt"); }

        private NativeSetup(string root, Process shell, bool mine) { _root = root; _dir = Dir(root); _shell = shell; _mine = mine; }

        public static NativeSetup Start(string root, string game)
        {
            string dir = Dir(root);
            Directory.CreateDirectory(dir);
            foreach (string f in new[] { "state.json", "action.txt" }) File.Delete(Path.Combine(dir, f));
            Dictionary<string, string> env = Native.Block(root, game);
            env["TEQUILA_NATIVE_EMBED_DIR"] = dir;
            Directory.CreateDirectory(env["LARP_DATA_DIR"]);
            Directory.CreateDirectory(Path.Combine(root, "logs"));
            Process p = Process.Start(Native.Command(root, "cmd.exe", "/d /s /c \"" + Native.Quote(Native.Program(root)) + " native-setup " + Native.Quote(Native.GameExe(game)) + " > " + Native.Quote(Native.SetupLog(root)) + " 2>&1\"", env));
            File.WriteAllText(Marker(root), p.Id.ToString(CultureInfo.InvariantCulture));
            return new NativeSetup(root, p, true);
        }

        /// Celle qu'un autre lanceur a commencée, si elle dure encore ; sinon null.
        public static NativeSetup Find(string root)
        {
            try
            {
                int id;
                if (!File.Exists(Marker(root)) || !int.TryParse(File.ReadAllText(Marker(root)).Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out id)) return null;
                Process p = Process.GetProcessById(id);
                // (Un numéro resservi à un autre cmd, plus jeune que la marque : pas la nôtre.)
                if (p.ProcessName.Equals("cmd", StringComparison.OrdinalIgnoreCase) && p.StartTime.ToUniversalTime() <= File.GetLastWriteTimeUtc(Marker(root)).AddSeconds(5)) return new NativeSetup(root, p, false);
                p.Dispose();
            }
            catch (ArgumentException) { }        // plus aucun processus de ce numéro
            catch (InvalidOperationException) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            catch (System.ComponentModel.Win32Exception) { }
            return null;
        }

        public static bool Going(string root)
        {
            NativeSetup s = Find(root);
            if (s != null) { s._shell.Dispose(); return true; }
            // Sans marque : ce qu'il écrit dix fois par seconde le dit aussi.
            string state = Path.Combine(Dir(root), "state.json");
            return File.Exists(state) && DateTime.UtcNow - File.GetLastWriteTimeUtc(state) < TimeSpan.FromSeconds(10);
        }

        /// Relit où il en est ; vrai quand c'est fini.
        public bool Poll()
        {
            if (_shell.HasExited)
            {
                try { File.Delete(Marker(_root)); } catch (IOException) { } catch (UnauthorizedAccessException) { }
                return true;
            }
            // Il ne lit l'ordre qu'une fois son travail commencé, et l'efface en commençant : redit jusqu'à la fin.
            if (Stopping) Quit();
            string state = Native.ReadLog(Path.Combine(_dir, "state.json"));
            if (!state.Contains("\"percent\"")) return false;
            Percent = Math.Min(100, Json.Number(state, "percent"));
            Unknown = Json.Yes(state, "indeterminate");
            Match m = Regex.Match(Json.Text(state, "stepLine"), @"^Step (\d+) of (\d+)");
            Step = m.Success ? int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture) : 0;
            Steps = m.Success ? int.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture) : 0;
            return false;
        }

        /// 0 : tout est prêt ; 4 : pas fini ; 3 : impossible ; -1 : pas connu (commencée par un autre lanceur).
        public int Code { get { return _mine ? _shell.ExitCode : -1; } }

        public void Stop() { Stopping = true; Quit(); }

        /// L'arrête et attend. Faux : elle dure encore.
        public bool StopAndWait(int ms)
        {
            Stopping = true;
            for (DateTime until = DateTime.UtcNow.AddMilliseconds(ms); ; Thread.Sleep(100))
            {
                if (Poll()) return true;
                if (DateTime.UtcNow > until) return false;
            }
        }

        private void Quit()
        {
            string to = Path.Combine(_dir, "action.txt");
            try { if (!File.Exists(to)) File.WriteAllText(to, "quit"); } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
    }

    // ------------------------------------------------------------------------
    // Le départ en natif : `AmertuneLauncher.exe --natif`, pour le raccourci comme pour le bouton Jouer.
    // Code 3 : au classique de jouer. Tout autre code : ne rien lancer de plus.
    // ------------------------------------------------------------------------
    static class NativeStart
    {
        public const string Option = "--natif";

        [DllImport("kernel32.dll")]
        private static extern bool SetProcessWorkingSetSize(IntPtr process, IntPtr min, IntPtr max);

        public static int Run(string root)
        {
            Config cfg = Config.Load(Path.Combine(root, "amertune-launcher.ini"));
            if (cfg.Mode != "native" || !Native.Present(root)) return Native.Classic;
            Cpu.Detect();
            Gpu.Detect();
            cfg.Fill();
            Native.Family = LauncherForm.Family(cfg);
            Native.TrySmall = cfg.NativeSmall;
            string game = LauncherForm.LoadGameDir(root);

            NativeSetup going = NativeSetup.Find(root);
            if (going != null)
            {
                going.StopAndWait(20000);
                Say(L.T("La préparation du natif est mise en pause. Elle reprendra depuis le lanceur.", "Preparing native mode is paused. Resume it from the launcher."));
                return Native.Classic;
            }

            // Une partie classique d'une ancienne version ne prend pas le verrou des sauvegardes : on la cherche nous-mêmes.
            if (Benchmark.GameRunning()) return AlreadyOpen();
            NativeStatus s = Native.Status(root, game);
            if (s.Running) return AlreadyOpen();
            if (!s.Ready)
            {
                Say(s.NotNow());
                return Native.Classic;
            }

            if (Native.SmallCard) cfg.VramLock = "6"; // le seul réglage prévu pour ces cartes en natif
            string generator = LauncherForm.Generator(cfg);
            // Un fichier manquant n'empêche pas de jouer : le natif s'en passe et le dit dans son journal.
            try { Downloader.Install(root, cfg.Upscaler == "dlss", generator == "dlss", cfg.Upscaler == "fsr" || generator == "fsr", generator == "dlss" && !Gpu.IsAdaOrNewer, (p, t) => { }); }
            catch (Exception) { }

            List<string> args;
            Dictionary<string, string> env = Native.Block(root, game, out args);
            GC.Collect();
            SetProcessWorkingSetSize(Process.GetCurrentProcess().Handle, new IntPtr(-1), new IntPtr(-1)); // rien à garder en mémoire pendant la partie
            int code;
            DateTime start = DateTime.UtcNow;
            try { code = Native.Run(root, env, args); }
            catch (Exception) { Say(Failed(root)); return Native.Classic; }

            if (code == 0) { Started(root, 0); return 0; }
            string log = Native.ReadLog(Native.RunLog(root));
            bool alive;
            Native.Shown(out alive);
            if (alive || log.Contains("already open with these saves") || log.Contains("the game is running already")) return AlreadyOpen();
            if (code == Native.Classic)
            {
                // Son choix à lui, pas un échec : ni compté, ni annoncé.
                if (!log.Contains("native: classic chosen by the player")) Say(Failed(root));
                return code;
            }
            Started(root, code);
            RunEnd end = RunEnd.Read(PlayLogs.Since(root, PlayLogs.NativeGame, start), RunEnd.CrashLogs(Native.DataDir(root)), code);
            if (code == Native.GaveUp && end.How != RunEnd.Kind.Crash)
            {
                end.How = RunEnd.Kind.Crash;
                end.Cause = L.T("Le jeu a rencontré une erreur interne", "The game ran into an internal error");
            }
            if (end.How == RunEnd.Kind.Crash)
            {
                if (cfg.AskReport) Application.Run(new CrashDialog(root, end));
                return code;
            }
            NeonMessage.Show(null, string.Format(L.T("Le mode natif s'est arrêté sur une erreur (code {0}).\n\nLe jeu n'a pas été relancé en classique. Si cela recommence, choisis Classique dans le lanceur.\n\nJournal : {1}",
                "Native mode stopped on an error (code {0}).\n\nThe game was not started again in classic mode. If this keeps happening, pick Classic in the launcher.\n\nLog: {1}"), code, Native.RunLog(root)),
                "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return code;
        }

        private static int AlreadyOpen()
        {
            NeonMessage.Show(null, L.T("Une partie est déjà ouverte avec ces sauvegardes, en mode classique ou natif. Il faut la fermer avant de relancer le jeu.",
                "A game is already open with these saves, in classic or native mode. Close it before starting the game again."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return Native.Held;
        }

        /// Deux départs ratés de suite, et le lanceur revient au classique.
        private const int Tries = 2;

        /// Compte un départ raté et rend le mot à dire. Le fichier est relu : le lanceur a pu y écrire entre-temps.
        private static string Failed(string root)
        {
            string path = Path.Combine(root, "amertune-launcher.ini");
            Config c = Config.Load(path);
            // « Essayer quand même » : le joueur a été prévenu, son choix reste le sien. Classique pour cette fois seulement.
            bool his = Native.SmallCard && c.NativeSmall;
            bool enough = !his && ++c.NativeFails >= Tries;
            if (enough) { c.Mode = "classic"; c.NativeFails = 0; c.NativeStopped = false; }
            if (!his) c.Save(path);
            return enough ? L.T("Le natif n'a pas pu démarrer deux fois de suite. Le lanceur revient au mode classique. Le natif peut être choisi de nouveau à tout moment.", "Native mode could not start twice in a row. The launcher goes back to classic mode. Native mode can be picked again at any time.")
                : L.T("Le natif n'a pas pu démarrer cette fois.", "Native mode could not start this time.");
        }

        /// Il a démarré : plus d'échecs de suite. Un abandon en pleine partie (4) sera dit à la prochaine ouverture du
        /// lanceur, jusqu'à une partie qui finit bien.
        private static void Started(string root, int code)
        {
            string path = Path.Combine(root, "amertune-launcher.ini");
            Config c = Config.Load(path);
            bool stopped = code == Native.GaveUp ? !(Native.SmallCard && c.NativeSmall) : code != 0 && c.NativeStopped;
            if (c.NativeFails == 0 && c.NativeStopped == stopped) return;
            c.NativeFails = 0;
            c.NativeStopped = stopped;
            c.Save(path);
        }

        private static void Say(string why)
        {
            using (NativeNotice n = new NativeNotice(why)) Application.Run(n);
        }
    }

    /// Un mot au passage (le jeu part en classique, et pourquoi). Se ferme seul.
    sealed class NativeNotice : NeonForm
    {
        public NativeNotice(string why) : this(L.T("Le jeu se lance en classique.", "The game is starting in classic mode."), why, 6) { }

        public NativeNotice(string title, string why, int seconds)
        {
            AsDialog("Amertune");
            StartPosition = FormStartPosition.CenterScreen;
            TopMost = true;
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 6) };
            Controls.Add(page);
            Card card = new Card(null, 1) { MinimumSize = new Size(Theme.S(380), 0) };
            Label head = Theme.Text(title, Color.White, 15);
            Label text = Theme.Text(why);
            text.MaximumSize = new Size(Theme.S(440), 0);
            card.Controls.Add(head);
            card.Controls.Add(text);
            page.Controls.Add(card);
            System.Windows.Forms.Timer t = new System.Windows.Forms.Timer { Interval = seconds * 1000 };
            t.Tick += (s, e) => { t.Stop(); Close(); };
            Shown += (s, e) => t.Start();
            FormClosed += (s, e) => t.Dispose();
        }
    }

    /// Une des deux boîtes du choix : un rond, un nom, une phrase. Grisée, elle ne se choisit pas.
    sealed class ModeBox : RadioButton
    {
        private bool _over;
        private string _note = "";

        public ModeBox(string name, int width)
        {
            SetStyle(ControlStyles.Opaque, false);
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Color.Transparent;
            AutoCheck = false;
            AutoSize = false;
            Text = name;
            Font = Theme.Bold(14.5);
            Width = Theme.S(width);
            Cursor = Cursors.Hand;
        }

        public string Note { get { return _note; } set { _note = value; AccessibleDescription = value; Invalidate(); } }

        private Font NoteFont() { return Theme.Body(12.5); }
        private int NoteWidth { get { return Width - Theme.S(24); } }

        public int Wanted()
        {
            using (Font f = NoteFont()) return Theme.S(12) + Theme.S(22) + Theme.S(5) + Theme.MeasureSay(_note, f, NoteWidth).Height + Theme.S(11);
        }

        protected override void OnMouseEnter(EventArgs e) { _over = true; base.OnMouseEnter(e); Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { _over = false; base.OnMouseLeave(e); Invalidate(); }
        protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
        protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }
        protected override void OnCheckedChanged(EventArgs e) { base.OnCheckedChanged(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            double faded = Enabled ? 1 : 0.45;
            RectangleF r = ClientRectangle;
            using (SolidBrush b = new SolidBrush(Checked && Enabled ? Theme.A(Theme.Pink, 0.18) : _over && Enabled ? Theme.A(Theme.Pink, 0.10) : Theme.A(Theme.Night, 0.55)))
                Theme.Box(g, r, 8, b, Checked && Enabled ? Theme.Pink : Theme.A(Theme.FieldEdge, 0.8 * faded), Checked && Enabled ? 2 : 1.2);
            RectangleF dot = new RectangleF(Theme.S(12), Theme.S(15), Theme.S(16), Theme.S(16));
            using (SolidBrush b = new SolidBrush(Theme.Field)) Theme.Box(g, dot, 8, b, Theme.A(Theme.Pink, faded), 2);
            if (Checked) using (SolidBrush b = new SolidBrush(Theme.A(Theme.Pink, faded))) g.FillEllipse(b, RectangleF.Inflate(dot, -Theme.S(4.5), -Theme.S(4.5)));
            Theme.Say(g, Text, Font, Enabled ? Color.White : Theme.A(Theme.Dim, 0.7), new RectangleF(Theme.S(36), Theme.S(11), Width - Theme.S(44), Theme.S(24)), false, true);
            using (Font f = NoteFont()) Theme.Say(g, _note, f, Enabled ? Theme.Dim : Theme.A(Theme.Dim, 0.6), new RectangleF(Theme.S(12), Theme.S(39), NoteWidth + 1, Height - Theme.S(39)), true, false);
            if (Focused && ShowFocusCues) Theme.Box(g, RectangleF.Inflate(r, -Theme.S(4), -Theme.S(4)), 6, null, Color.White, 1);
        }
    }
}
